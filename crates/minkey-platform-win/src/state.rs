use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;

use minkey_core::{
    Engine, EngineConfig, KeyAction, SnippetContext, SnippetEntry, SyllableBreakdown,
};
use serde::{Deserialize, Serialize};

use crate::app_watcher::{AppInputRule, ForegroundAppInfo};
use crate::injector::InjectionMode;

/// Events broadcast from the low-level platform layer to the System Tray & Tauri v2 UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PlatformEvent {
    /// Vietnamese / English mode toggled (`hud_point == (0, 0)` defers caret lookup off-hook).
    ModeChanged {
        vietnamese_enabled: bool,
        app_exe: String,
        hud_point: (i32, i32),
    },
    /// Engine or platform settings changed from the native System Tray menu (needs persistence & UI sync).
    TrayConfigUpdated {
        engine: EngineConfig,
        platform: PlatformSettings,
    },
    /// Active foreground window changed.
    ForegroundAppChanged(ForegroundAppInfo),
    /// Live engine word state changed (for Live Inspector / Analytics).
    EngineStateUpdated {
        word_surface: String,
        breakdown: Option<SyllableBreakdown>,
        latency_us: u64,
    },
    /// User pressed the global AI Inline Assistant shortcut (`Ctrl + Shift + Space`).
    AiAssistantHotkey,
    /// User clicked "Open Dashboard" in the native System Tray.
    RequestOpenDashboard,
    /// Notifies the native Windows System Tray to show a Balloon Toast and menu item for a new version.
    UpdateAvailableNotification {
        version: String,
        summary: String,
    },
    /// User clicked the Windows Tray Balloon notification or the Tray "Update MinKey" menu item.
    RequestOpenUpdateDialog,
    /// User clicked "Quit" in the native System Tray.
    RequestQuit,
    /// Diagnostic hook error.
    HookError(String),
}

/// Platform-specific settings complementing `EngineConfig`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PlatformSettings {
    pub injection_mode: InjectionMode,
    pub smart_per_app_enabled: bool,
    pub game_fullscreen_bypass: bool,
    pub ctrl_shift_toggle: bool,
    pub alt_z_toggle: bool,
    pub show_floating_hud: bool,
    pub per_app_rules: HashMap<String, AppInputRule>,
}

impl Default for PlatformSettings {
    fn default() -> Self {
        Self {
            injection_mode: InjectionMode::Auto,
            smart_per_app_enabled: true,
            game_fullscreen_bypass: true,
            ctrl_shift_toggle: true,
            alt_z_toggle: true,
            show_floating_hud: true,
            per_app_rules: HashMap::new(),
        }
    }
}

struct MutableCore {
    engine: Engine,
    platform_settings: PlatformSettings,
    current_app: ForegroundAppInfo,
    /// Remembers last chosen `VI`/`EN` mode per executable basename.
    remembered_app_modes: HashMap<String, bool>,
    /// Recently seen foreground apps (up to 30) for the Smart Per-App Settings UI.
    recent_apps: Vec<ForegroundAppInfo>,
    subscribers: Vec<Sender<PlatformEvent>>,
}

/// Thread-safe shared state bridging the real-time hook thread, app watcher, tray, and UI.
pub struct SharedState {
    inner: Mutex<MutableCore>,
    ctrl_shift_toggle: AtomicBool,
    alt_z_toggle: AtomicBool,
    ai_hotkey_enabled: AtomicBool,
    bypassed_now: AtomicBool,
    last_latency_us: AtomicU64,
}

impl Default for SharedState {
    fn default() -> Self {
        Self::new(EngineConfig::default(), PlatformSettings::default())
    }
}

impl SharedState {
    pub fn new(engine_cfg: EngineConfig, platform_settings: PlatformSettings) -> Self {
        let cs = platform_settings.ctrl_shift_toggle;
        let az = platform_settings.alt_z_toggle;
        Self {
            inner: Mutex::new(MutableCore {
                engine: Engine::new(engine_cfg),
                platform_settings,
                current_app: ForegroundAppInfo::default(),
                remembered_app_modes: HashMap::new(),
                recent_apps: Vec::new(),
                subscribers: Vec::new(),
            }),
            ctrl_shift_toggle: AtomicBool::new(cs),
            alt_z_toggle: AtomicBool::new(az),
            ai_hotkey_enabled: AtomicBool::new(true),
            bypassed_now: AtomicBool::new(false),
            last_latency_us: AtomicU64::new(0),
        }
    }

    pub fn subscribe(&self, tx: Sender<PlatformEvent>) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.subscribers.push(tx);
        }
    }

    pub fn emit(&self, event: PlatformEvent) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.subscribers.retain(|tx| tx.send(event.clone()).is_ok());
        }
    }

    pub fn is_ctrl_shift_toggle_enabled(&self) -> bool {
        self.ctrl_shift_toggle.load(Ordering::Relaxed)
    }

    pub fn is_alt_z_toggle_enabled(&self) -> bool {
        self.alt_z_toggle.load(Ordering::Relaxed)
    }

    pub fn is_ai_hotkey_enabled(&self) -> bool {
        self.ai_hotkey_enabled.load(Ordering::Relaxed)
    }

    pub fn set_ai_hotkey_enabled(&self, enabled: bool) {
        self.ai_hotkey_enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn is_bypassed_for_current_app(&self) -> bool {
        self.bypassed_now.load(Ordering::Relaxed)
    }

    pub fn record_latency_us(&self, us: u64) {
        self.last_latency_us.store(us, Ordering::Relaxed);
    }

    pub fn last_latency_us(&self) -> u64 {
        self.last_latency_us.load(Ordering::Relaxed)
    }

    pub fn engine_config(&self) -> EngineConfig {
        self.inner
            .lock()
            .map(|g| g.engine.config().clone())
            .unwrap_or_default()
    }

    pub fn update_engine_config(&self, cfg: EngineConfig) {
        let (vi_enabled, exe) = if let Ok(mut guard) = self.inner.lock() {
            let vi = cfg.vietnamese_enabled;
            let exe = guard.current_app.exe_name.clone();
            if !exe.is_empty() {
                guard.remembered_app_modes.insert(exe.clone(), vi);
            }
            guard.engine.set_config(cfg);
            (vi, exe)
        } else {
            return;
        };
        // Defer COM/MSAA caret lookup off-hook to the HUD thread (`hud_point = (0, 0)`).
        self.emit(PlatformEvent::ModeChanged {
            vietnamese_enabled: vi_enabled,
            app_exe: exe,
            hud_point: (0, 0),
        });
    }

    pub fn update_engine_config_from_tray(&self, cfg: EngineConfig) {
        let (vi_enabled, exe, engine_snap, platform_snap) = if let Ok(mut guard) = self.inner.lock()
        {
            let vi = cfg.vietnamese_enabled;
            let exe = guard.current_app.exe_name.clone();
            if !exe.is_empty() {
                guard.remembered_app_modes.insert(exe.clone(), vi);
            }
            guard.engine.set_config(cfg.clone());
            (vi, exe, cfg, guard.platform_settings.clone())
        } else {
            return;
        };
        self.emit(PlatformEvent::ModeChanged {
            vietnamese_enabled: vi_enabled,
            app_exe: exe,
            hud_point: (0, 0),
        });
        self.emit(PlatformEvent::TrayConfigUpdated {
            engine: engine_snap,
            platform: platform_snap,
        });
    }

    pub fn platform_settings(&self) -> PlatformSettings {
        self.inner
            .lock()
            .map(|g| g.platform_settings.clone())
            .unwrap_or_default()
    }

    pub fn update_platform_settings(&self, settings: PlatformSettings) {
        self.ctrl_shift_toggle
            .store(settings.ctrl_shift_toggle, Ordering::Relaxed);
        self.alt_z_toggle
            .store(settings.alt_z_toggle, Ordering::Relaxed);
        if let Ok(mut guard) = self.inner.lock() {
            guard.platform_settings = settings;
            let bypass = compute_bypass(&guard.platform_settings, &guard.current_app);
            self.bypassed_now.store(bypass, Ordering::Relaxed);
        }
    }

    pub fn update_platform_settings_from_tray(&self, settings: PlatformSettings) {
        self.ctrl_shift_toggle
            .store(settings.ctrl_shift_toggle, Ordering::Relaxed);
        self.alt_z_toggle
            .store(settings.alt_z_toggle, Ordering::Relaxed);
        let snap = if let Ok(mut guard) = self.inner.lock() {
            guard.platform_settings = settings.clone();
            let bypass = compute_bypass(&guard.platform_settings, &guard.current_app);
            self.bypassed_now.store(bypass, Ordering::Relaxed);
            Some((guard.engine.config().clone(), settings))
        } else {
            None
        };
        if let Some((engine, platform)) = snap {
            self.emit(PlatformEvent::TrayConfigUpdated { engine, platform });
        }
    }

    pub fn snippets(&self) -> Vec<SnippetEntry> {
        self.inner
            .lock()
            .map(|g| g.engine.snippets().entries().to_vec())
            .unwrap_or_default()
    }

    pub fn set_snippets(&self, entries: Vec<SnippetEntry>) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.engine.snippets_mut().set_entries(entries);
        }
    }

    pub fn has_clipboard_snippet(&self) -> bool {
        self.inner
            .lock()
            .map(|g| {
                g.engine.config().snippets_enabled
                    && g.engine
                        .snippets()
                        .entries()
                        .iter()
                        .any(|s| s.enabled && s.expansion.contains("{{clipboard}}"))
            })
            .unwrap_or(false)
    }

    pub fn recent_apps(&self) -> Vec<ForegroundAppInfo> {
        self.inner
            .lock()
            .map(|g| g.recent_apps.clone())
            .unwrap_or_default()
    }

    pub fn toggle_vietnamese_mode(&self) -> bool {
        let (next_vi, exe) = if let Ok(mut guard) = self.inner.lock() {
            let next = guard.engine.toggle_vietnamese();
            let exe = guard.current_app.exe_name.clone();
            if !exe.is_empty() {
                guard.remembered_app_modes.insert(exe.clone(), next);
            }
            (next, exe)
        } else {
            return true;
        };

        // Never invoke cross-process COM/MSAA inside `WH_KEYBOARD_LL`!
        // `hud_point: (0, 0)` tells `FloatingHudRunner` to resolve caret coordinates on its own COM-initialized thread.
        self.emit(PlatformEvent::ModeChanged {
            vietnamese_enabled: next_vi,
            app_exe: exe,
            hud_point: (0, 0),
        });
        next_vi
    }

    pub fn set_vietnamese_mode(&self, enabled: bool) {
        let exe = if let Ok(mut guard) = self.inner.lock() {
            guard.engine.set_vietnamese_enabled(enabled);
            let exe = guard.current_app.exe_name.clone();
            if !exe.is_empty() {
                guard.remembered_app_modes.insert(exe.clone(), enabled);
            }
            exe
        } else {
            return;
        };

        self.emit(PlatformEvent::ModeChanged {
            vietnamese_enabled: enabled,
            app_exe: exe,
            hud_point: (0, 0),
        });
    }

    pub fn reset_word_buffer(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.engine.reset();
        }
    }

    pub fn handle_foreground_app_change(&self, app: ForegroundAppInfo) {
        // Ignore MinKey's own windows so opening the Dashboard / AI Bar never overwrites
        // `current_app`, pollutes `recent_apps`, or triggers a spurious per-app VI/EN switch.
        if app.pid == std::process::id()
            || matches!(app.exe_name.as_str(), "minkey.exe" | "minkey-app.exe")
        {
            self.reset_word_buffer();
            return;
        }

        let mut mode_changed_to: Option<(bool, String)> = None;

        if let Ok(mut guard) = self.inner.lock() {
            guard.engine.reset();

            if !app.exe_name.is_empty() {
                if let Some(existing) = guard
                    .recent_apps
                    .iter_mut()
                    .find(|a| a.exe_name == app.exe_name)
                {
                    *existing = app.clone();
                } else {
                    guard.recent_apps.insert(0, app.clone());
                    if guard.recent_apps.len() > 30 {
                        guard.recent_apps.pop();
                    }
                }
            }

            let bypass = compute_bypass(&guard.platform_settings, &app);
            self.bypassed_now.store(bypass, Ordering::Relaxed);

            if guard.platform_settings.smart_per_app_enabled && !app.exe_name.is_empty() {
                let rule = guard
                    .platform_settings
                    .per_app_rules
                    .get(&app.exe_name)
                    .copied()
                    .unwrap_or(AppInputRule::RememberLast);

                let desired_vi = match rule {
                    AppInputRule::ForceVietnamese => Some(true),
                    AppInputRule::ForceEnglish => Some(false),
                    AppInputRule::BypassHook => None,
                    AppInputRule::RememberLast => {
                        guard.remembered_app_modes.get(&app.exe_name).copied()
                    }
                };

                if let Some(target_vi) = desired_vi
                    && guard.engine.config().vietnamese_enabled != target_vi
                {
                    guard.engine.set_vietnamese_enabled(target_vi);
                    mode_changed_to = Some((target_vi, app.exe_name.clone()));
                }
            }

            guard.current_app = app.clone();
        }

        self.emit(PlatformEvent::ForegroundAppChanged(app));

        if let Some((vi, exe)) = mode_changed_to {
            self.emit(PlatformEvent::ModeChanged {
                vietnamese_enabled: vi,
                app_exe: exe,
                hud_point: (0, 0),
            });
        }
    }

    pub(crate) fn process_backspace_locked(&self) -> (KeyAction, InjectionMode, String) {
        let Ok(mut guard) = self.inner.lock() else {
            return (KeyAction::PassThrough, InjectionMode::Auto, String::new());
        };
        let res = guard.engine.process_backspace();
        let mode = guard.platform_settings.injection_mode;
        let exe = guard.current_app.exe_name.clone();
        let latency = self.last_latency_us.load(Ordering::Relaxed);
        if !guard.subscribers.is_empty() {
            let ev = PlatformEvent::EngineStateUpdated {
                word_surface: res.word_surface,
                breakdown: res.breakdown,
                latency_us: latency,
            };
            guard.subscribers.retain(|tx| tx.send(ev.clone()).is_ok());
        }
        (res.action, mode, exe)
    }

    pub(crate) fn process_char_locked(
        &self,
        ch: char,
        ctx: &SnippetContext,
    ) -> (KeyAction, InjectionMode, String) {
        let Ok(mut guard) = self.inner.lock() else {
            return (KeyAction::PassThrough, InjectionMode::Auto, String::new());
        };
        let res = guard.engine.process_char_with_context(ch, ctx);
        let mode = guard.platform_settings.injection_mode;
        let exe = guard.current_app.exe_name.clone();
        let latency = self.last_latency_us.load(Ordering::Relaxed);
        if !guard.subscribers.is_empty() {
            let ev = PlatformEvent::EngineStateUpdated {
                word_surface: res.word_surface,
                breakdown: res.breakdown,
                latency_us: latency,
            };
            guard.subscribers.retain(|tx| tx.send(ev.clone()).is_ok());
        }
        (res.action, mode, exe)
    }
}

fn compute_bypass(settings: &PlatformSettings, app: &ForegroundAppInfo) -> bool {
    if settings.game_fullscreen_bypass && app.is_fullscreen {
        return true;
    }
    matches!(
        settings.per_app_rules.get(&app.exe_name),
        Some(AppInputRule::BypassHook)
    )
}
