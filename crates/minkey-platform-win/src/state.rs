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
    /// Vietnamese / English mode toggled (`hud_point: None` defers caret lookup off-hook).
    ModeChanged {
        vietnamese_enabled: bool,
        app_exe: String,
        hud_point: Option<(i32, i32)>,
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
        silent: bool,
    },
    /// Clears any pending update menu item from the native Windows System Tray (e.g., when skipped).
    UpdateNotificationCleared,
    /// User clicked the Windows Tray Balloon notification or the Tray "Update MinKey" menu item.
    RequestOpenUpdateDialog,
    /// User clicked "Quit" in the native System Tray.
    RequestQuit,
    /// Diagnostic hook error (struct variant so internally-tagged `#[serde(tag = "type")]` serializes cleanly).
    HookError { message: String },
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
    browser_autocomplete_focused: AtomicBool,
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
            browser_autocomplete_focused: AtomicBool::new(false),
            last_latency_us: AtomicU64::new(0),
        }
    }

    fn lock_core(&self) -> std::sync::MutexGuard<'_, MutableCore> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn subscribe(&self, tx: Sender<PlatformEvent>) {
        self.lock_core().subscribers.push(tx);
    }

    pub fn emit(&self, event: PlatformEvent) {
        self.lock_core()
            .subscribers
            .retain(|tx| tx.send(event.clone()).is_ok());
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

    pub fn is_browser_autocomplete_focused(&self) -> bool {
        self.browser_autocomplete_focused.load(Ordering::Relaxed)
    }

    pub fn set_browser_autocomplete_focused(&self, focused: bool) {
        self.browser_autocomplete_focused
            .store(focused, Ordering::Relaxed);
    }

    pub fn record_latency_us(&self, us: u64) {
        self.last_latency_us.store(us, Ordering::Relaxed);
    }

    pub fn last_latency_us(&self) -> u64 {
        self.last_latency_us.load(Ordering::Relaxed)
    }

    pub fn engine_config(&self) -> EngineConfig {
        self.lock_core().engine.config().clone()
    }

    pub fn update_engine_config(&self, cfg: EngineConfig) {
        let mode_changed = {
            let mut guard = self.lock_core();
            let prev_vi = guard.engine.config().vietnamese_enabled;
            let vi = cfg.vietnamese_enabled;
            let exe = guard.current_app.exe_name.clone();
            if !exe.is_empty() {
                guard.remembered_app_modes.insert(exe.clone(), vi);
            }
            guard.engine.set_config(cfg);
            if prev_vi != vi { Some((vi, exe)) } else { None }
        };
        // Only flash the Floating Caret HUD when VI/EN mode actually changed!
        if let Some((vi_enabled, exe)) = mode_changed {
            self.emit(PlatformEvent::ModeChanged {
                vietnamese_enabled: vi_enabled,
                app_exe: exe,
                hud_point: None,
            });
        }
    }

    pub fn update_engine_config_from_tray(&self, cfg: EngineConfig) {
        let (vi_changed, vi_enabled, exe, engine_snap, platform_snap) = {
            let mut guard = self.lock_core();
            let prev_vi = guard.engine.config().vietnamese_enabled;
            let vi = cfg.vietnamese_enabled;
            let exe = guard.current_app.exe_name.clone();
            if !exe.is_empty() {
                guard.remembered_app_modes.insert(exe.clone(), vi);
            }
            guard.engine.set_config(cfg.clone());
            (prev_vi != vi, vi, exe, cfg, guard.platform_settings.clone())
        };
        if vi_changed {
            self.emit(PlatformEvent::ModeChanged {
                vietnamese_enabled: vi_enabled,
                app_exe: exe,
                hud_point: None,
            });
        }
        self.emit(PlatformEvent::TrayConfigUpdated {
            engine: engine_snap,
            platform: platform_snap,
        });
    }

    pub fn platform_settings(&self) -> PlatformSettings {
        self.lock_core().platform_settings.clone()
    }

    pub fn update_platform_settings(&self, mut settings: PlatformSettings) {
        normalize_per_app_rules(&mut settings.per_app_rules);
        self.ctrl_shift_toggle
            .store(settings.ctrl_shift_toggle, Ordering::Relaxed);
        self.alt_z_toggle
            .store(settings.alt_z_toggle, Ordering::Relaxed);
        let mut guard = self.lock_core();
        guard.platform_settings = settings;
        let bypass = compute_bypass(&guard.platform_settings, &guard.current_app);
        self.bypassed_now.store(bypass, Ordering::Relaxed);
    }

    pub fn update_platform_settings_from_tray(&self, mut settings: PlatformSettings) {
        normalize_per_app_rules(&mut settings.per_app_rules);
        self.ctrl_shift_toggle
            .store(settings.ctrl_shift_toggle, Ordering::Relaxed);
        self.alt_z_toggle
            .store(settings.alt_z_toggle, Ordering::Relaxed);
        let (engine, platform) = {
            let mut guard = self.lock_core();
            guard.platform_settings = settings.clone();
            let bypass = compute_bypass(&guard.platform_settings, &guard.current_app);
            self.bypassed_now.store(bypass, Ordering::Relaxed);
            (guard.engine.config().clone(), settings)
        };
        self.emit(PlatformEvent::TrayConfigUpdated { engine, platform });
    }

    pub fn snippets(&self) -> Vec<SnippetEntry> {
        self.lock_core().engine.snippets().entries().to_vec()
    }

    pub fn set_snippets(&self, entries: Vec<SnippetEntry>) {
        self.lock_core().engine.snippets_mut().set_entries(entries);
    }

    pub fn has_clipboard_snippet(&self) -> bool {
        let guard = self.lock_core();
        guard.engine.config().snippets_enabled
            && guard
                .engine
                .snippets()
                .entries()
                .iter()
                .any(|s| s.enabled && contains_clipboard_placeholder(&s.expansion))
    }

    pub fn recent_apps(&self) -> Vec<ForegroundAppInfo> {
        self.lock_core().recent_apps.clone()
    }

    pub fn toggle_vietnamese_mode(&self) -> bool {
        let (next_vi, exe) = {
            let mut guard = self.lock_core();
            let next = guard.engine.toggle_vietnamese();
            let exe = guard.current_app.exe_name.clone();
            if !exe.is_empty() {
                guard.remembered_app_modes.insert(exe.clone(), next);
            }
            (next, exe)
        };

        // Never invoke cross-process COM/MSAA inside `WH_KEYBOARD_LL`!
        // `hud_point: None` tells `FloatingHudRunner` to resolve caret coordinates on its own COM-initialized thread.
        self.emit(PlatformEvent::ModeChanged {
            vietnamese_enabled: next_vi,
            app_exe: exe,
            hud_point: None,
        });
        next_vi
    }

    pub fn set_vietnamese_mode(&self, enabled: bool) {
        let (changed, exe) = {
            let mut guard = self.lock_core();
            let prev = guard.engine.config().vietnamese_enabled;
            guard.engine.set_vietnamese_enabled(enabled);
            let exe = guard.current_app.exe_name.clone();
            if !exe.is_empty() {
                guard.remembered_app_modes.insert(exe.clone(), enabled);
            }
            (prev != enabled, exe)
        };

        if changed {
            self.emit(PlatformEvent::ModeChanged {
                vietnamese_enabled: enabled,
                app_exe: exe,
                hud_point: None,
            });
        }
    }

    pub fn reset_word_buffer(&self) {
        self.lock_core().engine.reset();
    }

    pub fn handle_foreground_app_change(&self, app: ForegroundAppInfo) {
        // Ignore MinKey's own windows so opening the Dashboard / AI Bar never overwrites
        // `current_app`, pollutes `recent_apps`, or triggers a spurious per-app VI/EN switch,
        // while clearing `bypassed_now` so typing works inside MinKey's Sandbox / Snippet Editor!
        if is_self_process_or_minkey_exe(app.pid, &app.exe_name) {
            self.bypassed_now.store(false, Ordering::Relaxed);
            self.browser_autocomplete_focused
                .store(false, Ordering::Relaxed);
            self.reset_word_buffer();
            return;
        }

        let mut mode_changed_to: Option<(bool, String)> = None;

        {
            let mut guard = self.lock_core();
            guard.engine.reset();

            if !app.exe_name.is_empty() {
                if let Some(pos) = guard
                    .recent_apps
                    .iter()
                    .position(|a| a.exe_name.eq_ignore_ascii_case(&app.exe_name))
                {
                    guard.recent_apps.remove(pos);
                }
                guard.recent_apps.insert(0, app.clone());
                if guard.recent_apps.len() > 30 {
                    guard.recent_apps.pop();
                }
            }

            let bypass = compute_bypass(&guard.platform_settings, &app);
            self.bypassed_now.store(bypass, Ordering::Relaxed);
            // Reset browser autocomplete focus until `EVENT_OBJECT_FOCUS` reports an address bar / combobox
            self.browser_autocomplete_focused
                .store(false, Ordering::Relaxed);

            if guard.platform_settings.smart_per_app_enabled && !app.exe_name.is_empty() {
                let exe_lower = app.exe_name.to_ascii_lowercase();
                let rule = find_rule_case_insensitive(&guard.platform_settings.per_app_rules, &exe_lower)
                    .unwrap_or(AppInputRule::RememberLast);

                let desired_vi = match rule {
                    AppInputRule::ForceVietnamese => Some(true),
                    AppInputRule::ForceEnglish => Some(false),
                    AppInputRule::BypassHook => None,
                    AppInputRule::RememberLast => {
                        guard.remembered_app_modes.get(&exe_lower).copied()
                    }
                };

                if let Some(target_vi) = desired_vi
                    && guard.engine.config().vietnamese_enabled != target_vi
                {
                    guard.engine.set_vietnamese_enabled(target_vi);
                    mode_changed_to = Some((target_vi, exe_lower));
                }
            }

            guard.current_app = app.clone();
        }

        self.emit(PlatformEvent::ForegroundAppChanged(app));

        if let Some((vi, exe)) = mode_changed_to {
            self.emit(PlatformEvent::ModeChanged {
                vietnamese_enabled: vi,
                app_exe: exe,
                hud_point: None,
            });
        }
    }

    pub(crate) fn process_backspace_locked(&self) -> (KeyAction, InjectionMode, String) {
        let mut guard = self.lock_core();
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
        let mut guard = self.lock_core();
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

fn is_self_process_or_minkey_exe(pid: u32, exe_name: &str) -> bool {
    if pid == std::process::id() {
        return true;
    }
    let lower = exe_name.to_ascii_lowercase();
    matches!(lower.as_str(), "minkey.exe" | "minkey-app.exe")
        || (lower.starts_with("minkey_") && lower.ends_with("_portable.exe"))
}

fn contains_clipboard_placeholder(expansion: &str) -> bool {
    let mut rest = expansion;
    while let Some(open) = rest.find("{{") {
        let after = &rest[open + 2..];
        if let Some(close) = after.find("}}") {
            if after[..close].trim().eq_ignore_ascii_case("clipboard") {
                return true;
            }
            rest = &after[close + 2..];
        } else {
            break;
        }
    }
    false
}

fn normalize_per_app_rules(rules: &mut HashMap<String, AppInputRule>) {
    let normalized: HashMap<String, AppInputRule> = rules
        .drain()
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v))
        .collect();
    *rules = normalized;
}

fn find_rule_case_insensitive(
    rules: &HashMap<String, AppInputRule>,
    exe_lower: &str,
) -> Option<AppInputRule> {
    rules.get(exe_lower).copied().or_else(|| {
        rules
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(exe_lower))
            .map(|(_, &v)| v)
    })
}

fn compute_bypass(settings: &PlatformSettings, app: &ForegroundAppInfo) -> bool {
    if settings.game_fullscreen_bypass && app.is_fullscreen {
        return true;
    }
    matches!(
        find_rule_case_insensitive(&settings.per_app_rules, &app.exe_name.to_ascii_lowercase()),
        Some(AppInputRule::BypassHook)
    )
}
