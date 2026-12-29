use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

/// If no keystroke arrives for this long, any leftover word/backup buffer is treated as abandoned
/// so an idle pause followed by typing in a new context can never leak trailing characters.
pub const STALE_WORD_TIMEOUT: Duration = Duration::from_secs(8);

/// Snapshot of live OS input context verified atomically under the `Engine` mutex before every keystroke.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InputWindowContext {
    pub fg_hwnd: isize,
    pub focus_hwnd: Option<isize>,
    pub caret_hwnd: Option<isize>,
    pub click_seq: Option<u64>,
}

use minkey_core::{
    Charset, Engine, EngineConfig, InputMethod, KeyAction, SnippetContext, SnippetEntry,
    SyllableBreakdown,
};
use serde::{Deserialize, Serialize};

use crate::app_watcher::{AppInputRule, ForegroundAppInfo};
use crate::injector::{InjectionMode, is_browser_app};
use crate::vk_mapper::{ModifierSnapshot, vk_to_label};

/// Configurable global keyboard shortcut (`FEAT-08`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomHotkey {
    pub enabled: bool,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub win: bool,
    /// Win32 Virtual-Key code (`0x20` = Space, `0x75` = F6, `0x5A` = Z, etc.).
    pub vk: u32,
}

impl Default for CustomHotkey {
    fn default() -> Self {
        Self {
            enabled: true,
            ctrl: true,
            shift: true,
            alt: false,
            win: false,
            vk: 0x20,
        }
    }
}

impl CustomHotkey {
    pub const fn disabled() -> Self {
        Self {
            enabled: false,
            ctrl: false,
            shift: false,
            alt: false,
            win: false,
            vk: 0,
        }
    }

    pub const fn is_enabled(&self) -> bool {
        self.enabled && self.vk != 0
    }

    pub fn default_ai_bar() -> Self {
        Self {
            enabled: true,
            ctrl: true,
            shift: true,
            alt: false,
            win: false,
            vk: 0x20, // Ctrl + Shift + Space
        }
    }

    pub fn default_quick_convert() -> Self {
        Self {
            enabled: true,
            ctrl: true,
            shift: true,
            alt: false,
            win: false,
            vk: 0x75, // Ctrl + Shift + F6
        }
    }

    pub fn default_vi_alt_z() -> Self {
        Self {
            enabled: true,
            ctrl: false,
            shift: false,
            alt: true,
            win: false,
            vk: 0x5A, // Alt + Z
        }
    }

    /// Returns `true` when this shortcut is enabled, has a valid trigger key, and matches `(vk, mods)` exactly.
    pub fn matches(&self, vk: u32, mods: ModifierSnapshot) -> bool {
        self.is_enabled()
            && vk == self.vk
            && mods.ctrl == self.ctrl
            && mods.shift == self.shift
            && mods.alt == self.alt
            && mods.win == self.win
    }

    /// Human-readable shortcut label (e.g. `"Ctrl+Shift+Space"` or `"Ctrl+Shift+F6"`).
    pub fn display_label(&self) -> String {
        self.display_label_localized(true)
    }

    /// Localized human-readable shortcut label (`true` = Vietnamese, `false` = English).
    pub fn display_label_localized(&self, is_vi: bool) -> String {
        if !self.is_enabled() {
            return if is_vi { "Đã tắt" } else { "Disabled" }.to_string();
        }
        let mut parts: Vec<String> = Vec::new();
        if self.ctrl {
            parts.push("Ctrl".to_string());
        }
        if self.shift {
            parts.push("Shift".to_string());
        }
        if self.alt {
            parts.push("Alt".to_string());
        }
        if self.win {
            parts.push("Win".to_string());
        }
        let key = vk_to_label(self.vk);
        if !key.is_empty() {
            parts.push(key);
        }
        parts.join("+")
    }
}

/// Optional per-application Engine overrides (`FEAT-12`: Charset, InputMethod, Snippets).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PerAppOverride {
    pub charset: Option<Charset>,
    pub input_method: Option<InputMethod>,
    pub snippets_enabled: Option<bool>,
}

impl PerAppOverride {
    pub const fn is_empty(&self) -> bool {
        self.charset.is_none()
            && self.input_method.is_none()
            && self.snippets_enabled.is_none()
    }
}

/// Lightweight profile summary mirrored to the native System Tray menu (`FEAT-06`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrayProfileSummary {
    pub id: String,
    pub name: String,
    pub active: bool,
}

/// Quick actions triggered from the expanded native System Tray context menu (`FEAT-06`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum TrayQuickAction {
    QuickConvertClipboard,
    SwitchProfile { profile_id: String },
    CheckForUpdates,
    RelaunchAsAdmin,
    SetCurrentAppRule { exe_name: String, rule: AppInputRule },
}

/// Events broadcast from the low-level platform layer to the System Tray & Native Rust UI.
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
    /// User pressed the global AI Inline Assistant shortcut (`Ctrl + Shift + Space` or custom).
    AiAssistantHotkey,
    /// User pressed the global Quick Clipboard Charset Conversion shortcut (`Ctrl + Shift + F6` or custom).
    QuickConvertClipboardRequested,
    /// Windows system light/dark theme changed (`WM_SETTINGCHANGE` `ImmersiveColorSet`).
    SystemThemeChanged { is_light: bool },
    /// UI language switched between Vietnamese (`true`) and English (`false`).
    UiLanguageChanged { is_vi: bool },
    /// Lightweight batched typing statistics update (emitted at word boundaries / snippet expansion).
    TypingStatsDelta {
        vietnamese_words: u64,
        english_restores: u64,
        snippet_expansions: u64,
        chars_saved: u64,
    },
    /// Quick action selected from the expanded native System Tray menu (`FEAT-06`).
    TrayQuickAction(TrayQuickAction),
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
    /// Active foreground app entered or left Game Fullscreen / Per-App Bypass state.
    BypassStateChanged {
        bypassed: bool,
        reason: Option<String>,
    },
    /// User requested manual keyboard hook refresh from System Tray or Dashboard.
    RequestReinstallHook,
    /// Hook Watchdog automatically recovered `WH_KEYBOARD_LL` (e.g. after timeout/unlock/sleep).
    HookRecovered {
        reason: String,
        reinstall_count: u64,
    },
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
    /// Alternative VI/EN toggle chord (`Alt + Shift` release, `FEAT-08`).
    pub alt_shift_toggle: bool,
    /// Press `Esc` while typing to instantly restore the current Vietnamese word to raw ASCII (`FEAT-01`).
    pub esc_restore_raw_word: bool,
    /// Play a subtle two-tone audio cue when switching between VI and EN (`FEAT-08`).
    pub sound_feedback_on_switch: bool,
    /// Optional user-recorded custom VI/EN toggle shortcut (`Interactive Hotkey Recorder`).
    #[serde(default)]
    pub vi_toggle_custom_hotkey: Option<CustomHotkey>,
    /// Configurable AI Inline Assistant global shortcut (`FEAT-08`).
    pub ai_hotkey: CustomHotkey,
    /// Configurable Quick Clipboard Charset Conversion global shortcut (`FEAT-03`, `FEAT-08`).
    pub quick_convert_hotkey: CustomHotkey,
    pub show_floating_hud: bool,
    pub per_app_rules: HashMap<String, AppInputRule>,
    /// Optional per-app overrides for Charset, InputMethod, and Snippets (`FEAT-12`).
    pub per_app_overrides: HashMap<String, PerAppOverride>,
}

impl Default for PlatformSettings {
    fn default() -> Self {
        Self {
            injection_mode: InjectionMode::Auto,
            smart_per_app_enabled: true,
            game_fullscreen_bypass: true,
            ctrl_shift_toggle: true,
            alt_z_toggle: true,
            alt_shift_toggle: false,
            esc_restore_raw_word: true,
            sound_feedback_on_switch: false,
            vi_toggle_custom_hotkey: None,
            ai_hotkey: CustomHotkey::default_ai_bar(),
            quick_convert_hotkey: CustomHotkey::default_quick_convert(),
            show_floating_hud: true,
            per_app_rules: HashMap::new(),
            per_app_overrides: HashMap::new(),
        }
    }
}

impl PlatformSettings {
    /// Combined human-readable label of active VI/EN switch shortcuts for Tray & Dashboard UI.
    pub fn vi_toggle_hotkey_summary(&self) -> String {
        self.vi_toggle_hotkey_summary_localized(true)
    }

    pub fn vi_toggle_hotkey_summary_localized(&self, is_vi: bool) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.ctrl_shift_toggle {
            parts.push("Ctrl+Shift".to_string());
        }
        if self.alt_z_toggle {
            parts.push("Alt+Z".to_string());
        }
        if self.alt_shift_toggle {
            parts.push("Alt+Shift".to_string());
        }
        if let Some(ref custom) = self.vi_toggle_custom_hotkey
            && custom.is_enabled()
        {
            parts.push(custom.display_label());
        }
        if parts.is_empty() {
            if is_vi { "Chưa bật" } else { "None" }.to_string()
        } else {
            parts.join(" / ")
        }
    }

    /// Detects any identical active global hotkeys across `alt_z`, `vi_custom`, `ai`, and `quick_convert`.
    pub fn find_hotkey_conflicts(&self) -> Vec<(&'static str, &'static str)> {
        let mut slots: Vec<(&'static str, CustomHotkey)> = Vec::with_capacity(4);
        if self.alt_z_toggle {
            slots.push(("alt_z", CustomHotkey::default_vi_alt_z()));
        }
        if let Some(ref c) = self.vi_toggle_custom_hotkey
            && c.is_enabled()
        {
            slots.push(("vi_custom", c.clone()));
        }
        if self.ai_hotkey.is_enabled() {
            slots.push(("ai", self.ai_hotkey.clone()));
        }
        if self.quick_convert_hotkey.is_enabled() {
            slots.push(("quick_convert", self.quick_convert_hotkey.clone()));
        }
        let mut conflicts = Vec::new();
        for i in 0..slots.len() {
            for j in (i + 1)..slots.len() {
                if slots[i].1 == slots[j].1 {
                    conflicts.push((slots[i].0, slots[j].0));
                }
            }
        }
        conflicts
    }
}

struct MutableCore {
    engine: Engine,
    /// Baseline global/profile engine config before per-app overrides are applied (`FEAT-12`).
    base_engine_config: EngineConfig,
    platform_settings: PlatformSettings,
    current_app: ForegroundAppInfo,
    /// Remembers last chosen `VI`/`EN` mode per lowercase executable basename.
    remembered_app_modes: HashMap<String, bool>,
    /// Recently seen foreground apps (up to 30) for the Smart Per-App Settings UI.
    recent_apps: Vec<ForegroundAppInfo>,
    /// Mirrored list of profiles for the native System Tray quick-switch menu (`FEAT-06`).
    tray_profiles: Vec<TrayProfileSummary>,
    /// Top-level foreground HWND for which `engine` currently holds a valid word buffer.
    active_input_hwnd: isize,
    /// Focused child HWND (`GUITHREADINFO.hwndFocus`) for which `engine` is valid (`0` = unknown).
    active_focus_hwnd: isize,
    /// Caret owner HWND (`GUITHREADINFO.hwndCaret`) for which `engine` is valid (`0` = unknown).
    active_caret_hwnd: isize,
    /// `true` after `active_input_hwnd` switched on the hook thread while `inspect_hwnd` is still catching up.
    fg_exe_pending: bool,
    /// Last lock-free mouse/touch click sequence observed when `engine` was synchronized.
    last_seen_click_seq: u64,
    /// Monotonic counter incremented on every keystroke processed by `engine` (guards async focus resets).
    input_key_seq: u64,
    /// Timestamp of the last keystroke processed by `engine` (for stale-word timeout expiry).
    last_key_at: Option<Instant>,
}

impl MutableCore {
    /// Atomically reconciles `engine` with the live `(fg_hwnd, focus_hwnd, caret_hwnd, click_seq, now)`
    /// inside the single `self.inner` critical section (eliminating all TOCTOU races between hook & watcher).
    fn sync_context_locked(
        &mut self,
        ctx: InputWindowContext,
        now: Option<Instant>,
        stale_timeout: Option<Duration>,
        browser_autocomplete_focused: &AtomicBool,
        current_fg_hwnd: &AtomicIsize,
        has_pending_buffer_mirror: &AtomicBool,
    ) -> bool {
        let fg_changed = self.active_input_hwnd != ctx.fg_hwnd;
        self.active_input_hwnd = ctx.fg_hwnd;

        let focus_changed = match ctx.focus_hwnd {
            Some(f) => {
                let prev_f = self.active_focus_hwnd;
                self.active_focus_hwnd = f;
                !fg_changed && prev_f != 0 && f != 0 && prev_f != f
            }
            None => {
                if fg_changed {
                    self.active_focus_hwnd = 0;
                }
                false
            }
        };

        let caret_changed = match ctx.caret_hwnd {
            Some(c) => {
                let prev_c = self.active_caret_hwnd;
                self.active_caret_hwnd = c;
                !fg_changed && prev_c != 0 && c != 0 && prev_c != c
            }
            None => {
                if fg_changed {
                    self.active_caret_hwnd = 0;
                }
                false
            }
        };

        let click_changed = match ctx.click_seq {
            Some(seq) => {
                let prev = self.last_seen_click_seq;
                self.last_seen_click_seq = seq;
                prev != seq
            }
            None => false,
        };

        let stale_expired = match (now, stale_timeout, self.last_key_at) {
            (Some(n), Some(limit), Some(prev)) => n.saturating_duration_since(prev) >= limit,
            _ => false,
        };

        if fg_changed {
            browser_autocomplete_focused.store(false, Ordering::Relaxed);
            self.fg_exe_pending = ctx.fg_hwnd != current_fg_hwnd.load(Ordering::Relaxed);
        }

        if fg_changed || focus_changed || caret_changed || click_changed || stale_expired {
            self.engine.reset();
            self.last_key_at = None;
            has_pending_buffer_mirror.store(false, Ordering::Relaxed);
            return true;
        }
        false
    }
}

/// Thread-safe shared state bridging the real-time hook thread, app watcher, tray, and UI.
pub struct SharedState {
    inner: Mutex<MutableCore>,
    /// Decoupled subscriber list so `emit()` never blocks or contends with the real-time `Engine` lock!
    subscribers: Mutex<Vec<Sender<PlatformEvent>>>,
    /// Optional synchronous flush callback invoked on `WM_ENDSESSION` so Windows shutdown never loses stats/config.
    sync_flush_handler: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    ctrl_shift_toggle: AtomicBool,
    alt_z_toggle: AtomicBool,
    alt_shift_toggle: AtomicBool,
    esc_restore_raw_word: AtomicBool,
    sound_feedback_on_switch: AtomicBool,
    ai_hotkey_enabled: AtomicBool,
    /// `true` while the Dashboard Hotkey Recorder is capturing a new shortcut (suspends global hotkey interception).
    hotkey_recording_active: AtomicBool,
    /// Packed `CustomHotkey` bitfields for lock-free hook matching (`enabled|ctrl|shift|alt|win|vk`).
    vi_toggle_custom_packed: AtomicU64,
    ai_hotkey_packed: AtomicU64,
    quick_convert_hotkey_packed: AtomicU64,
    /// UI language preference mirrored lock-free to Tray menu and Floating Caret HUD (`true` = VI, `false` = EN).
    ui_is_vi: AtomicBool,
    bypassed_now: AtomicBool,
    /// `true` while MinKey's own Dashboard / AI Bar window is focused (`BUG-16`).
    self_window_focused: AtomicBool,
    browser_autocomplete_focused: AtomicBool,
    has_clipboard_snippet: AtomicBool,
    /// Only broadcast per-keystroke `EngineStateUpdated` while the Dashboard UI is actually visible.
    telemetry_active: AtomicBool,
    current_fg_hwnd: AtomicIsize,
    /// Read-only atomic mirror of `MutableCore.input_key_seq` for lock-free snapshot by `EVENT_OBJECT_FOCUS`.
    input_key_seq_mirror: AtomicU64,
    /// Read-only atomic mirror of `engine.has_pending_buffer()` so `EVENT_OBJECT_FOCUS` skips idle probes.
    has_pending_buffer_mirror: AtomicBool,
    current_fg_is_browser: AtomicBool,
    last_latency_us: AtomicU64,
    hook_reinstall_count: AtomicU64,
    stuck_mod_recoveries: AtomicU64,
    /// Visual preferences mirrored lock-free to the native Floating Caret HUD.
    hud_lite_mode: AtomicBool,
    hud_light_theme: AtomicBool,
    hud_accent_id: AtomicU8,
}

fn pack_hotkey(hk: &CustomHotkey) -> u64 {
    let flags: u64 = (u64::from(hk.enabled))
        | (u64::from(hk.ctrl) << 1)
        | (u64::from(hk.shift) << 2)
        | (u64::from(hk.alt) << 3)
        | (u64::from(hk.win) << 4);
    (flags << 32) | u64::from(hk.vk)
}

fn unpack_hotkey(packed: u64) -> CustomHotkey {
    let flags = packed >> 32;
    CustomHotkey {
        enabled: (flags & 1) != 0,
        ctrl: (flags & (1 << 1)) != 0,
        shift: (flags & (1 << 2)) != 0,
        alt: (flags & (1 << 3)) != 0,
        win: (flags & (1 << 4)) != 0,
        vk: (packed & 0xFFFF_FFFF) as u32,
    }
}

impl Default for SharedState {
    fn default() -> Self {
        Self::new(EngineConfig::default(), PlatformSettings::default())
    }
}

impl SharedState {
    pub fn new(engine_cfg: EngineConfig, mut platform_settings: PlatformSettings) -> Self {
        normalize_per_app_rules(&mut platform_settings.per_app_rules);
        normalize_per_app_overrides(&mut platform_settings.per_app_overrides);
        let cs = platform_settings.ctrl_shift_toggle;
        let az = platform_settings.alt_z_toggle;
        let as_tog = platform_settings.alt_shift_toggle;
        let esc_res = platform_settings.esc_restore_raw_word;
        let sound_fb = platform_settings.sound_feedback_on_switch;
        let vi_custom_hk = pack_hotkey(
            platform_settings
                .vi_toggle_custom_hotkey
                .as_ref()
                .unwrap_or(&CustomHotkey::disabled()),
        );
        let ai_hk = pack_hotkey(&platform_settings.ai_hotkey);
        let qc_hk = pack_hotkey(&platform_settings.quick_convert_hotkey);
        let base_engine_config = engine_cfg.clone();
        let engine = Engine::new(engine_cfg);
        let has_clip = compute_has_clipboard_snippet(&engine);
        Self {
            inner: Mutex::new(MutableCore {
                engine,
                base_engine_config,
                platform_settings,
                current_app: ForegroundAppInfo::default(),
                remembered_app_modes: HashMap::new(),
                recent_apps: Vec::new(),
                tray_profiles: Vec::new(),
                active_input_hwnd: 0,
                active_focus_hwnd: 0,
                active_caret_hwnd: 0,
                fg_exe_pending: false,
                last_seen_click_seq: 0,
                input_key_seq: 0,
                last_key_at: None,
            }),
            subscribers: Mutex::new(Vec::new()),
            sync_flush_handler: Mutex::new(None),
            ctrl_shift_toggle: AtomicBool::new(cs),
            alt_z_toggle: AtomicBool::new(az),
            alt_shift_toggle: AtomicBool::new(as_tog),
            esc_restore_raw_word: AtomicBool::new(esc_res),
            sound_feedback_on_switch: AtomicBool::new(sound_fb),
            ai_hotkey_enabled: AtomicBool::new(true),
            hotkey_recording_active: AtomicBool::new(false),
            vi_toggle_custom_packed: AtomicU64::new(vi_custom_hk),
            ai_hotkey_packed: AtomicU64::new(ai_hk),
            quick_convert_hotkey_packed: AtomicU64::new(qc_hk),
            ui_is_vi: AtomicBool::new(true),
            bypassed_now: AtomicBool::new(false),
            self_window_focused: AtomicBool::new(false),
            browser_autocomplete_focused: AtomicBool::new(false),
            has_clipboard_snippet: AtomicBool::new(has_clip),
            telemetry_active: AtomicBool::new(false),
            current_fg_hwnd: AtomicIsize::new(0),
            input_key_seq_mirror: AtomicU64::new(0),
            has_pending_buffer_mirror: AtomicBool::new(false),
            current_fg_is_browser: AtomicBool::new(false),
            last_latency_us: AtomicU64::new(0),
            hook_reinstall_count: AtomicU64::new(0),
            stuck_mod_recoveries: AtomicU64::new(0),
            hud_lite_mode: AtomicBool::new(false),
            hud_light_theme: AtomicBool::new(false),
            hud_accent_id: AtomicU8::new(0),
        }
    }

    fn lock_core(&self) -> std::sync::MutexGuard<'_, MutableCore> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn lock_subscribers(&self) -> std::sync::MutexGuard<'_, Vec<Sender<PlatformEvent>>> {
        self.subscribers.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn subscribe(&self, tx: Sender<PlatformEvent>) {
        self.lock_subscribers().push(tx);
    }

    pub fn emit(&self, event: PlatformEvent) {
        self.lock_subscribers()
            .retain(|tx| tx.send(event.clone()).is_ok());
    }

    /// Registers a fast synchronous persistence callback invoked during `WM_ENDSESSION`.
    pub fn set_sync_flush_handler<F>(&self, handler: F)
    where
        F: Fn() + Send + Sync + 'static,
    {
        if let Ok(mut guard) = self.sync_flush_handler.lock() {
            *guard = Some(Arc::new(handler));
        }
    }

    /// Runs the registered synchronous flush callback (if any), e.g. on Windows logoff/shutdown.
    pub fn invoke_sync_flush(&self) {
        let cb = self
            .sync_flush_handler
            .lock()
            .ok()
            .and_then(|g| g.clone());
        if let Some(f) = cb {
            f();
        }
    }

    fn update_has_clipboard_snippet_atomic(&self, has_clip: bool) {
        let prev = self.has_clipboard_snippet.swap(has_clip, Ordering::Relaxed);
        if !prev && has_clip {
            crate::clipboard::request_clipboard_cache_refresh();
        }
    }

    pub fn set_hotkey_recording_active(&self, active: bool) {
        self.hotkey_recording_active.store(active, Ordering::Relaxed);
    }

    pub fn is_hotkey_recording_active(&self) -> bool {
        self.hotkey_recording_active.load(Ordering::Relaxed)
    }

    pub fn is_ctrl_shift_toggle_enabled(&self) -> bool {
        self.ctrl_shift_toggle.load(Ordering::Relaxed)
    }

    pub fn is_alt_z_toggle_enabled(&self) -> bool {
        self.alt_z_toggle.load(Ordering::Relaxed)
    }

    pub fn is_alt_shift_toggle_enabled(&self) -> bool {
        self.alt_shift_toggle.load(Ordering::Relaxed)
    }

    pub fn is_esc_restore_enabled(&self) -> bool {
        self.esc_restore_raw_word.load(Ordering::Relaxed)
    }

    pub fn is_sound_feedback_enabled(&self) -> bool {
        self.sound_feedback_on_switch.load(Ordering::Relaxed)
    }

    pub fn vi_toggle_custom_hotkey(&self) -> CustomHotkey {
        unpack_hotkey(self.vi_toggle_custom_packed.load(Ordering::Relaxed))
    }

    pub fn ai_hotkey(&self) -> CustomHotkey {
        let mut hk = unpack_hotkey(self.ai_hotkey_packed.load(Ordering::Relaxed));
        if !self.ai_hotkey_enabled.load(Ordering::Relaxed) {
            hk.enabled = false;
        }
        hk
    }

    pub fn quick_convert_hotkey(&self) -> CustomHotkey {
        unpack_hotkey(self.quick_convert_hotkey_packed.load(Ordering::Relaxed))
    }

    pub fn is_ui_vi(&self) -> bool {
        self.ui_is_vi.load(Ordering::Relaxed)
    }

    pub fn set_ui_is_vi(&self, is_vi: bool) {
        let prev = self.ui_is_vi.swap(is_vi, Ordering::Relaxed);
        if prev != is_vi {
            self.emit(PlatformEvent::UiLanguageChanged { is_vi });
        }
    }

    pub fn is_ai_hotkey_enabled(&self) -> bool {
        self.ai_hotkey_enabled.load(Ordering::Relaxed)
            && unpack_hotkey(self.ai_hotkey_packed.load(Ordering::Relaxed)).enabled
    }

    pub fn set_ai_hotkey_enabled(&self, enabled: bool) {
        self.ai_hotkey_enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn is_self_window_focused(&self) -> bool {
        self.self_window_focused.load(Ordering::Relaxed)
    }

    pub fn set_tray_profiles(&self, profiles: Vec<TrayProfileSummary>) {
        self.lock_core().tray_profiles = profiles;
    }

    pub fn tray_profiles(&self) -> Vec<TrayProfileSummary> {
        self.lock_core().tray_profiles.clone()
    }

    pub fn current_external_app(&self) -> ForegroundAppInfo {
        self.lock_core().current_app.clone()
    }

    pub fn is_bypassed_for_current_app(&self) -> bool {
        self.bypassed_now.load(Ordering::Relaxed)
    }

    pub fn set_telemetry_active(&self, active: bool) {
        self.telemetry_active.store(active, Ordering::Relaxed);
    }

    pub fn is_telemetry_active(&self) -> bool {
        self.telemetry_active.load(Ordering::Relaxed)
    }

    pub fn set_hud_visual_prefs(&self, lite_mode: bool, light_theme: bool, accent_id: u8) {
        self.hud_lite_mode.store(lite_mode, Ordering::Relaxed);
        self.hud_light_theme.store(light_theme, Ordering::Relaxed);
        self.hud_accent_id.store(accent_id, Ordering::Relaxed);
    }

    pub fn hud_visual_prefs(&self) -> (bool, bool, u8) {
        (
            self.hud_lite_mode.load(Ordering::Relaxed),
            self.hud_light_theme.load(Ordering::Relaxed),
            self.hud_accent_id.load(Ordering::Relaxed),
        )
    }

    pub fn current_fg_hwnd(&self) -> isize {
        self.current_fg_hwnd.load(Ordering::Relaxed)
    }

    pub fn is_current_app_browser(&self) -> bool {
        self.current_fg_is_browser.load(Ordering::Relaxed)
    }

    pub fn record_hook_reinstall(&self, reason: &str) -> u64 {
        let count = self.hook_reinstall_count.fetch_add(1, Ordering::Relaxed) + 1;
        self.emit(PlatformEvent::HookRecovered {
            reason: reason.to_string(),
            reinstall_count: count,
        });
        count
    }

    pub fn hook_reinstall_count(&self) -> u64 {
        self.hook_reinstall_count.load(Ordering::Relaxed)
    }

    pub fn record_stuck_mod_recovery(&self) {
        self.stuck_mod_recoveries.fetch_add(1, Ordering::Relaxed);
    }

    pub fn stuck_mod_recoveries(&self) -> u64 {
        self.stuck_mod_recoveries.load(Ordering::Relaxed)
    }

    pub fn bypass_reason(&self) -> Option<String> {
        if !self.is_bypassed_for_current_app() {
            return None;
        }
        let guard = self.lock_core();
        compute_bypass_reason(&guard.platform_settings, &guard.current_app, self.is_ui_vi())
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

    /// Returns the un-overridden profile base `EngineConfig` (excluding active `PerAppOverride`).
    pub fn base_engine_config(&self) -> EngineConfig {
        self.lock_core().base_engine_config.clone()
    }

    /// Atomically mutates the profile's `base_engine_config` from a System Tray action without
    /// ever leaking the foreground app's `PerAppOverride` into the persisted global profile (`P0-03`).
    /// If the user explicitly changed a field currently overridden for the foreground app
    /// (`charset`, `input_method`, or `snippets_enabled`), that specific per-app field override is
    /// cleared so the user's explicit tray selection takes immediate effect.
    pub fn update_base_engine_config_from_tray<F>(&self, mutate: F)
    where
        F: FnOnce(&mut EngineConfig),
    {
        let (vi_changed, vi_enabled, exe, engine_snap, platform_snap) = {
            let mut guard = self.lock_core();
            let prev_effective_vi = guard.engine.config().vietnamese_enabled;
            let before_base = guard.base_engine_config.clone();
            let mut next_base = before_base.clone();
            mutate(&mut next_base);

            let exe = guard.current_app.exe_name.to_ascii_lowercase();
            let vi = next_base.vietnamese_enabled;
            if !exe.is_empty() {
                if next_base.vietnamese_enabled != before_base.vietnamese_enabled {
                    guard.remembered_app_modes.insert(exe.clone(), vi);
                }
                if let Some(ov) = guard.platform_settings.per_app_overrides.get_mut(&exe) {
                    if next_base.charset != before_base.charset {
                        ov.charset = None;
                    }
                    if next_base.input_method != before_base.input_method {
                        ov.input_method = None;
                    }
                    if next_base.snippets_enabled != before_base.snippets_enabled {
                        ov.snippets_enabled = None;
                    }
                    if ov.is_empty() {
                        guard.platform_settings.per_app_overrides.remove(&exe);
                    }
                }
            }

            guard.base_engine_config = next_base.clone();
            let effective = if self.self_window_focused.load(Ordering::Relaxed) {
                next_base.clone()
            } else {
                apply_per_app_override(&next_base, &guard.platform_settings.per_app_overrides, &exe)
            };
            guard.engine.set_config(effective);
            let has_clip = compute_has_clipboard_snippet(&guard.engine);
            self.update_has_clipboard_snippet_atomic(has_clip);
            (
                prev_effective_vi != vi,
                vi,
                exe,
                next_base,
                guard.platform_settings.clone(),
            )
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

    pub fn update_engine_config(&self, cfg: EngineConfig) {
        let mode_changed = {
            let mut guard = self.lock_core();
            let prev_vi = guard.engine.config().vietnamese_enabled;
            let vi = cfg.vietnamese_enabled;
            let exe = guard.current_app.exe_name.to_ascii_lowercase();
            if !exe.is_empty() {
                guard.remembered_app_modes.insert(exe.clone(), vi);
            }
            guard.base_engine_config = cfg.clone();
            let effective = if self.self_window_focused.load(Ordering::Relaxed) {
                cfg
            } else {
                apply_per_app_override(&cfg, &guard.platform_settings.per_app_overrides, &exe)
            };
            guard.engine.set_config(effective);
            let has_clip = compute_has_clipboard_snippet(&guard.engine);
            self.update_has_clipboard_snippet_atomic(has_clip);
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
            let exe = guard.current_app.exe_name.to_ascii_lowercase();
            if !exe.is_empty() {
                guard.remembered_app_modes.insert(exe.clone(), vi);
            }
            guard.base_engine_config = cfg.clone();
            let effective = if self.self_window_focused.load(Ordering::Relaxed) {
                cfg.clone()
            } else {
                apply_per_app_override(&cfg, &guard.platform_settings.per_app_overrides, &exe)
            };
            guard.engine.set_config(effective);
            let has_clip = compute_has_clipboard_snippet(&guard.engine);
            self.update_has_clipboard_snippet_atomic(has_clip);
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
        normalize_per_app_overrides(&mut settings.per_app_overrides);
        self.sync_platform_atomics(&settings);
        let bypass_change = {
            let mut guard = self.lock_core();
            guard.platform_settings = settings;
            // Re-apply per-app overrides for current external app (never over MinKey itself!)
            if !self.self_window_focused.load(Ordering::Relaxed) {
                let exe = guard.current_app.exe_name.to_ascii_lowercase();
                let mut effective = apply_per_app_override(
                    &guard.base_engine_config,
                    &guard.platform_settings.per_app_overrides,
                    &exe,
                );
                effective.vietnamese_enabled = guard.engine.config().vietnamese_enabled;
                guard.engine.set_config(effective);
                let has_clip = compute_has_clipboard_snippet(&guard.engine);
                self.update_has_clipboard_snippet_atomic(has_clip);
            }
            let reason = if self.self_window_focused.load(Ordering::Relaxed) {
                None
            } else {
                compute_bypass_reason(&guard.platform_settings, &guard.current_app, self.is_ui_vi())
            };
            let bypass = reason.is_some();
            let prev = self.bypassed_now.swap(bypass, Ordering::Relaxed);
            if prev != bypass {
                Some((bypass, reason))
            } else {
                None
            }
        };
        if let Some((bypassed, reason)) = bypass_change {
            self.emit(PlatformEvent::BypassStateChanged { bypassed, reason });
        }
    }

    pub fn update_platform_settings_from_tray(&self, mut settings: PlatformSettings) {
        normalize_per_app_rules(&mut settings.per_app_rules);
        normalize_per_app_overrides(&mut settings.per_app_overrides);
        self.sync_platform_atomics(&settings);
        let (engine, platform, bypass_change) = {
            let mut guard = self.lock_core();
            guard.platform_settings = settings.clone();
            let reason = if self.self_window_focused.load(Ordering::Relaxed) {
                None
            } else {
                compute_bypass_reason(&guard.platform_settings, &guard.current_app, self.is_ui_vi())
            };
            let bypass = reason.is_some();
            let prev = self.bypassed_now.swap(bypass, Ordering::Relaxed);
            let ch = if prev != bypass {
                Some((bypass, reason))
            } else {
                None
            };
            (guard.base_engine_config.clone(), settings, ch)
        };
        if let Some((bypassed, reason)) = bypass_change {
            self.emit(PlatformEvent::BypassStateChanged { bypassed, reason });
        }
        self.emit(PlatformEvent::TrayConfigUpdated { engine, platform });
    }

    fn sync_platform_atomics(&self, settings: &PlatformSettings) {
        self.ctrl_shift_toggle
            .store(settings.ctrl_shift_toggle, Ordering::Relaxed);
        self.alt_z_toggle
            .store(settings.alt_z_toggle, Ordering::Relaxed);
        self.alt_shift_toggle
            .store(settings.alt_shift_toggle, Ordering::Relaxed);
        self.esc_restore_raw_word
            .store(settings.esc_restore_raw_word, Ordering::Relaxed);
        self.sound_feedback_on_switch
            .store(settings.sound_feedback_on_switch, Ordering::Relaxed);
        self.vi_toggle_custom_packed.store(
            pack_hotkey(
                settings
                    .vi_toggle_custom_hotkey
                    .as_ref()
                    .unwrap_or(&CustomHotkey::disabled()),
            ),
            Ordering::Relaxed,
        );
        self.ai_hotkey_packed
            .store(pack_hotkey(&settings.ai_hotkey), Ordering::Relaxed);
        self.quick_convert_hotkey_packed
            .store(pack_hotkey(&settings.quick_convert_hotkey), Ordering::Relaxed);
    }

    pub fn snippets(&self) -> Vec<SnippetEntry> {
        self.lock_core().engine.snippets().entries().to_vec()
    }

    pub fn set_snippets(&self, entries: Vec<SnippetEntry>) {
        let mut guard = self.lock_core();
        guard.engine.snippets_mut().set_entries(entries);
        let has_clip = compute_has_clipboard_snippet(&guard.engine);
        self.update_has_clipboard_snippet_atomic(has_clip);
    }

    /// Lock-free O(1) check whether any enabled snippet references `{{clipboard}}`.
    pub fn has_clipboard_snippet(&self) -> bool {
        self.has_clipboard_snippet.load(Ordering::Relaxed)
    }

    pub fn recent_apps(&self) -> Vec<ForegroundAppInfo> {
        self.lock_core().recent_apps.clone()
    }

    pub fn toggle_vietnamese_mode(&self) -> bool {
        let (next_vi, exe) = {
            let mut guard = self.lock_core();
            let next = guard.engine.toggle_vietnamese();
            guard.last_key_at = None;
            self.has_pending_buffer_mirror
                .store(false, Ordering::Relaxed);
            guard.base_engine_config.vietnamese_enabled = next;
            let exe = guard.current_app.exe_name.to_ascii_lowercase();
            if !exe.is_empty() && !self.self_window_focused.load(Ordering::Relaxed) {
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
            guard.base_engine_config.vietnamese_enabled = enabled;
            let exe = guard.current_app.exe_name.to_ascii_lowercase();
            if !exe.is_empty() && !self.self_window_focused.load(Ordering::Relaxed) {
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

    pub fn current_input_key_seq(&self) -> u64 {
        self.input_key_seq_mirror.load(Ordering::Acquire)
    }

    pub fn has_pending_buffer(&self) -> bool {
        self.has_pending_buffer_mirror.load(Ordering::Relaxed)
    }

    pub fn reset_word_buffer(&self) {
        let mut guard = self.lock_core();
        guard.engine.reset();
        guard.last_key_at = None;
        self.has_pending_buffer_mirror
            .store(false, Ordering::Relaxed);
    }

    /// Synchronizes input context and resets the word buffer atomically in a single lock (used on
    /// navigation keys, command chords, and `Esc` when Esc-restore is disabled).
    pub fn reset_word_buffer_with_context(&self, ctx: InputWindowContext) {
        let mut guard = self.lock_core();
        let _ = guard.sync_context_locked(
            ctx,
            None,
            None,
            &self.browser_autocomplete_focused,
            &self.current_fg_hwnd,
            &self.has_pending_buffer_mirror,
        );
        guard.engine.reset();
        guard.last_key_at = None;
        self.has_pending_buffer_mirror
            .store(false, Ordering::Relaxed);
    }

    /// Resets the word buffer ONLY if no new keystroke has been processed since `expected_key_seq`.
    /// Used by off-thread same-HWND `EVENT_OBJECT_FOCUS` probes so switching tabs/inputs in Chromium
    /// or Electron clears stale words without EVER wiping a character the user just typed in the new field!
    pub fn reset_word_buffer_if_key_seq_unchanged(&self, expected_key_seq: u64) -> bool {
        let mut guard = self.lock_core();
        if guard.input_key_seq == expected_key_seq {
            guard.engine.reset();
            guard.last_key_at = None;
            self.has_pending_buffer_mirror
                .store(false, Ordering::Relaxed);
            return true;
        }
        false
    }

    /// Atomically synchronizes the Engine word buffer with the live `(fg_hwnd, focus_hwnd, caret_hwnd, click_seq)`
    /// under the single `self.inner` mutex. Returns `true` if a context change triggered a buffer reset.
    pub fn sync_input_context(&self, ctx: InputWindowContext) -> bool {
        let mut guard = self.lock_core();
        guard.sync_context_locked(
            ctx,
            None,
            None,
            &self.browser_autocomplete_focused,
            &self.current_fg_hwnd,
            &self.has_pending_buffer_mirror,
        )
    }

    /// Convenience wrapper synchronizing `(fg_hwnd, focus_hwnd)` atomically under the `Engine` mutex.
    pub fn sync_input_window_context(&self, fg_hwnd: isize, focus_hwnd: Option<isize>) -> bool {
        self.sync_input_context(InputWindowContext {
            fg_hwnd,
            focus_hwnd,
            caret_hwnd: None,
            click_seq: None,
        })
    }

    pub fn handle_foreground_app_change(&self, app: ForegroundAppInfo) {
        // Ignore MinKey's own windows so opening the Dashboard / AI Bar never overwrites
        // `current_app`, pollutes `recent_apps`, or triggers a spurious per-app VI/EN switch,
        // while clearing `bypassed_now` and marking `self_window_focused` so Sandbox NEVER
        // inherits `excel.exe` `AutocompleteSafe`, `BypassHook`, or per-app overrides (`BUG-16`)!
        if is_self_process_or_minkey_exe(app.pid, &app.exe_name) {
            self.self_window_focused.store(true, Ordering::Relaxed);
            let prev_bypass = self.bypassed_now.swap(false, Ordering::Relaxed);
            self.current_fg_hwnd.store(app.hwnd, Ordering::Relaxed);
            self.current_fg_is_browser.store(false, Ordering::Relaxed);
            self.browser_autocomplete_focused
                .store(false, Ordering::Relaxed);
            {
                let mut guard = self.lock_core();
                if guard.active_input_hwnd != app.hwnd {
                    guard.active_input_hwnd = app.hwnd;
                    guard.active_focus_hwnd = 0;
                    guard.active_caret_hwnd = 0;
                    guard.engine.reset();
                    guard.last_key_at = None;
                }
                guard.fg_exe_pending = false;
                let mut restored = guard.base_engine_config.clone();
                restored.vietnamese_enabled = guard.engine.config().vietnamese_enabled;
                if *guard.engine.config() != restored {
                    guard.engine.set_config(restored);
                    guard.last_key_at = None;
                }
                self.has_pending_buffer_mirror
                    .store(guard.engine.has_pending_buffer(), Ordering::Relaxed);
                let has_clip = compute_has_clipboard_snippet(&guard.engine);
                self.update_has_clipboard_snippet_atomic(has_clip);
            }
            if prev_bypass {
                self.emit(PlatformEvent::BypassStateChanged {
                    bypassed: false,
                    reason: None,
                });
            }
            return;
        }

        self.self_window_focused.store(false, Ordering::Relaxed);
        let mut mode_changed_to: Option<(bool, String)> = None;
        let mut bypass_change: Option<(bool, Option<String>)> = None;

        {
            let mut guard = self.lock_core();
            // Atomic check+update+reset inside `self.inner` mutex: zero TOCTOU race with `WH_KEYBOARD_LL`,
            // and never wipes characters the user already started typing if `inspect_hwnd` finished late!
            if guard.active_input_hwnd != app.hwnd {
                guard.active_input_hwnd = app.hwnd;
                guard.active_focus_hwnd = 0;
                guard.active_caret_hwnd = 0;
                guard.engine.reset();
                guard.last_key_at = None;
            }
            guard.fg_exe_pending = false;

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

            let reason = compute_bypass_reason(&guard.platform_settings, &app, self.is_ui_vi());
            let bypass = reason.is_some();
            let prev_bypass = self.bypassed_now.swap(bypass, Ordering::Relaxed);
            if prev_bypass != bypass {
                bypass_change = Some((bypass, reason));
            }
            self.current_fg_hwnd.store(app.hwnd, Ordering::Relaxed);
            self.current_fg_is_browser
                .store(is_browser_app(&app.exe_name), Ordering::Relaxed);
            // Reset browser autocomplete focus until `EVENT_OBJECT_FOCUS` reports an address bar / toolbar edit
            self.browser_autocomplete_focused
                .store(false, Ordering::Relaxed);

            let exe_lower = app.exe_name.to_ascii_lowercase();
            // Apply optional per-app overrides (Charset / InputMethod / Snippets) on top of base config (`FEAT-12`)
            let mut effective_cfg = apply_per_app_override(
                &guard.base_engine_config,
                &guard.platform_settings.per_app_overrides,
                &exe_lower,
            );
            effective_cfg.vietnamese_enabled = guard.engine.config().vietnamese_enabled;

            if guard.platform_settings.smart_per_app_enabled && !exe_lower.is_empty() {
                let rule =
                    find_rule_case_insensitive(&guard.platform_settings.per_app_rules, &exe_lower)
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
                    && effective_cfg.vietnamese_enabled != target_vi
                {
                    effective_cfg.vietnamese_enabled = target_vi;
                    mode_changed_to = Some((target_vi, exe_lower));
                }
            }

            // Only invoke `set_config` (which resets the engine buffer) when config actually changed!
            if *guard.engine.config() != effective_cfg {
                guard.engine.set_config(effective_cfg);
                guard.last_key_at = None;
            }
            self.has_pending_buffer_mirror
                .store(guard.engine.has_pending_buffer(), Ordering::Relaxed);
            let has_clip = compute_has_clipboard_snippet(&guard.engine);
            self.update_has_clipboard_snippet_atomic(has_clip);
            guard.current_app = app.clone();
        }

        self.emit(PlatformEvent::ForegroundAppChanged(app));

        if let Some((bypassed, reason)) = bypass_change {
            self.emit(PlatformEvent::BypassStateChanged { bypassed, reason });
        }

        if let Some((vi, exe)) = mode_changed_to {
            self.emit(PlatformEvent::ModeChanged {
                vietnamese_enabled: vi,
                app_exe: exe,
                hud_point: None,
            });
        }
    }

    pub(crate) fn process_backspace_in_context(
        &self,
        input_ctx: InputWindowContext,
        start_ts: Instant,
    ) -> (KeyAction, InjectionMode, String) {
        self.process_backspace_inner(Some(input_ctx), start_ts)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn process_backspace_locked(
        &self,
        start_ts: Instant,
    ) -> (KeyAction, InjectionMode, String) {
        self.process_backspace_inner(None, start_ts)
    }

    fn process_backspace_inner(
        &self,
        input_ctx: Option<InputWindowContext>,
        start_ts: Instant,
    ) -> (KeyAction, InjectionMode, String) {
        let telemetry = self.telemetry_active.load(Ordering::Relaxed);
        let self_focused = self.self_window_focused.load(Ordering::Relaxed);
        let (action, mode, exe, telemetry_ev) = {
            let mut guard = self.lock_core();
            if let Some(ic) = input_ctx {
                let _ = guard.sync_context_locked(
                    ic,
                    Some(start_ts),
                    Some(STALE_WORD_TIMEOUT),
                    &self.browser_autocomplete_focused,
                    &self.current_fg_hwnd,
                    &self.has_pending_buffer_mirror,
                );
            }
            let res = guard.engine.process_backspace();
            guard.input_key_seq = guard.input_key_seq.wrapping_add(1);
            self.input_key_seq_mirror
                .store(guard.input_key_seq, Ordering::Release);
            let pending = guard.engine.has_pending_buffer();
            self.has_pending_buffer_mirror
                .store(pending, Ordering::Relaxed);
            guard.last_key_at = if pending { Some(start_ts) } else { None };
            let elapsed_us = start_ts.elapsed().as_micros() as u64;
            self.record_latency_us(elapsed_us);
            let (mode, exe) = if self_focused || guard.fg_exe_pending {
                (InjectionMode::FastAtomic, String::new())
            } else {
                (
                    guard.platform_settings.injection_mode,
                    guard.current_app.exe_name.to_ascii_lowercase(),
                )
            };
            let ev = if telemetry {
                Some(PlatformEvent::EngineStateUpdated {
                    word_surface: res.word_surface,
                    breakdown: res.breakdown,
                    latency_us: elapsed_us,
                })
            } else {
                None
            };
            (res.action, mode, exe, ev)
        };
        if let Some(ev) = telemetry_ev {
            self.emit(ev);
        }
        (action, mode, exe)
    }

    pub(crate) fn restore_raw_word_in_context(
        &self,
        input_ctx: InputWindowContext,
        start_ts: Instant,
    ) -> (KeyAction, InjectionMode, String) {
        let telemetry = self.telemetry_active.load(Ordering::Relaxed);
        let self_focused = self.self_window_focused.load(Ordering::Relaxed);
        let (action, mode, exe, telemetry_ev, stats_ev) = {
            let mut guard = self.lock_core();
            let _ = guard.sync_context_locked(
                input_ctx,
                Some(start_ts),
                Some(STALE_WORD_TIMEOUT),
                &self.browser_autocomplete_focused,
                &self.current_fg_hwnd,
                &self.has_pending_buffer_mirror,
            );
            let res = guard.engine.restore_raw_word();
            guard.input_key_seq = guard.input_key_seq.wrapping_add(1);
            self.input_key_seq_mirror
                .store(guard.input_key_seq, Ordering::Release);
            let pending = guard.engine.has_pending_buffer();
            self.has_pending_buffer_mirror
                .store(pending, Ordering::Relaxed);
            guard.last_key_at = if pending { Some(start_ts) } else { None };
            let elapsed_us = start_ts.elapsed().as_micros() as u64;
            self.record_latency_us(elapsed_us);
            let (mode, exe) = if self_focused || guard.fg_exe_pending {
                (InjectionMode::FastAtomic, String::new())
            } else {
                (
                    guard.platform_settings.injection_mode,
                    guard.current_app.exe_name.to_ascii_lowercase(),
                )
            };
            let ev = if telemetry && !matches!(res.action, KeyAction::PassThrough) {
                Some(PlatformEvent::EngineStateUpdated {
                    word_surface: res.word_surface,
                    breakdown: res.breakdown,
                    latency_us: elapsed_us,
                })
            } else {
                None
            };
            let stats_ev = if res.restored_to_english {
                Some(PlatformEvent::TypingStatsDelta {
                    vietnamese_words: 0,
                    english_restores: 1,
                    snippet_expansions: 0,
                    chars_saved: 0,
                })
            } else {
                None
            };
            (res.action, mode, exe, ev, stats_ev)
        };
        if let Some(ev) = telemetry_ev {
            self.emit(ev);
        }
        if let Some(sev) = stats_ev {
            self.emit(sev);
        }
        (action, mode, exe)
    }

    pub(crate) fn process_char_in_context(
        &self,
        ch: char,
        ctx: &SnippetContext,
        input_ctx: InputWindowContext,
        start_ts: Instant,
    ) -> (KeyAction, InjectionMode, String) {
        self.process_char_inner(ch, ctx, Some(input_ctx), start_ts)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn process_char_locked(
        &self,
        ch: char,
        ctx: &SnippetContext,
        start_ts: Instant,
    ) -> (KeyAction, InjectionMode, String) {
        self.process_char_inner(ch, ctx, None, start_ts)
    }

    fn process_char_inner(
        &self,
        ch: char,
        ctx: &SnippetContext,
        input_ctx: Option<InputWindowContext>,
        start_ts: Instant,
    ) -> (KeyAction, InjectionMode, String) {
        let telemetry = self.telemetry_active.load(Ordering::Relaxed);
        let self_focused = self.self_window_focused.load(Ordering::Relaxed);
        let (action, mode, exe, telemetry_ev, stats_ev) = {
            let mut guard = self.lock_core();
            if let Some(ic) = input_ctx {
                let _ = guard.sync_context_locked(
                    ic,
                    Some(start_ts),
                    Some(STALE_WORD_TIMEOUT),
                    &self.browser_autocomplete_focused,
                    &self.current_fg_hwnd,
                    &self.has_pending_buffer_mirror,
                );
            }
            let prev_surface = guard.engine.current_word_utf8();
            let prev_has_vn = !prev_surface.is_ascii();
            let prev_chars = prev_surface.chars().count();
            let res = guard.engine.process_char_with_context(ch, ctx);
            guard.input_key_seq = guard.input_key_seq.wrapping_add(1);
            self.input_key_seq_mirror
                .store(guard.input_key_seq, Ordering::Release);
            let pending = guard.engine.has_pending_buffer();
            self.has_pending_buffer_mirror
                .store(pending, Ordering::Relaxed);
            guard.last_key_at = if pending { Some(start_ts) } else { None };
            let elapsed_us = start_ts.elapsed().as_micros() as u64;
            self.record_latency_us(elapsed_us);

            // Accurate productivity stats driven directly by `Engine::ProcessResult` flags (`P1-09`):
            // captures mid-word Smart English restores (`window`, `document`, `shift`), Esc restores,
            // and short dynamic snippets (`k` -> `ko`) accurately without fragile length heuristics!
            let stats = if let Some(exp) = res.expanded_snippet.as_ref() {
                let saved = exp
                    .chars()
                    .count()
                    .saturating_sub(prev_chars) as u64;
                Some(PlatformEvent::TypingStatsDelta {
                    vietnamese_words: 0,
                    english_restores: 0,
                    snippet_expansions: 1,
                    chars_saved: saved,
                })
            } else if res.restored_to_english {
                Some(PlatformEvent::TypingStatsDelta {
                    vietnamese_words: 0,
                    english_restores: 1,
                    snippet_expansions: 0,
                    chars_saved: 0,
                })
            } else if !ch.is_alphanumeric() && prev_chars > 0 && prev_has_vn {
                Some(PlatformEvent::TypingStatsDelta {
                    vietnamese_words: 1,
                    english_restores: 0,
                    snippet_expansions: 0,
                    chars_saved: 0,
                })
            } else {
                None
            };

            let (mode, exe) = if self_focused || guard.fg_exe_pending {
                (InjectionMode::FastAtomic, String::new())
            } else {
                (
                    guard.platform_settings.injection_mode,
                    guard.current_app.exe_name.to_ascii_lowercase(),
                )
            };
            let ev = if telemetry {
                Some(PlatformEvent::EngineStateUpdated {
                    word_surface: res.word_surface,
                    breakdown: res.breakdown,
                    latency_us: elapsed_us,
                })
            } else {
                None
            };
            (res.action, mode, exe, ev, stats)
        };
        if let Some(ev) = telemetry_ev {
            self.emit(ev);
        }
        if let Some(st) = stats_ev {
            self.emit(st);
        }
        (action, mode, exe)
    }
}

fn compute_has_clipboard_snippet(engine: &Engine) -> bool {
    engine.config().snippets_enabled
        && engine
            .snippets()
            .entries()
            .iter()
            .any(|s| s.enabled && contains_clipboard_placeholder(&s.expansion))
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

fn normalize_per_app_overrides(overrides: &mut HashMap<String, PerAppOverride>) {
    let normalized: HashMap<String, PerAppOverride> = overrides
        .drain()
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v))
        .collect();
    *overrides = normalized;
}

fn apply_per_app_override(
    base: &EngineConfig,
    overrides: &HashMap<String, PerAppOverride>,
    exe_lower: &str,
) -> EngineConfig {
    let mut cfg = base.clone();
    if exe_lower.is_empty() {
        return cfg;
    }
    if let Some(ov) = overrides.get(exe_lower).or_else(|| {
        overrides
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(exe_lower))
            .map(|(_, v)| v)
    }) {
        if let Some(cs) = ov.charset {
            cfg.charset = cs;
        }
        if let Some(m) = ov.input_method {
            cfg.input_method = m;
        }
        if let Some(sn) = ov.snippets_enabled {
            cfg.snippets_enabled = sn;
        }
    }
    cfg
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

fn compute_bypass_reason(
    settings: &PlatformSettings,
    app: &ForegroundAppInfo,
    is_vi: bool,
) -> Option<String> {
    if settings.game_fullscreen_bypass && app.is_fullscreen {
        let label = if app.exe_name.is_empty() {
            if is_vi {
                "Ứng dụng toàn màn hình".to_string()
            } else {
                "Fullscreen application".to_string()
            }
        } else {
            app.exe_name.clone()
        };
        return Some(format!("Game Fullscreen ({label})"));
    }
    if matches!(
        find_rule_case_insensitive(&settings.per_app_rules, &app.exe_name.to_ascii_lowercase()),
        Some(AppInputRule::BypassHook)
    ) {
        return Some(format!("Per-App Bypass ({})", app.exe_name));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn test_telemetry_gating_suppresses_events_when_dashboard_hidden() {
        let state = SharedState::default();
        assert!(!state.is_telemetry_active());

        let (tx, rx) = mpsc::channel();
        state.subscribe(tx);

        let ctx = SnippetContext {
            timestamp: chrono::Local::now(),
            clipboard_text: String::new(),
        };

        // When Dashboard is hidden (`telemetry_active == false`), keystrokes must emit ZERO events!
        let _ = state.process_char_locked('a', &ctx, Instant::now());
        let _ = state.process_backspace_locked(Instant::now());
        assert!(
            rx.try_recv().is_err(),
            "EngineStateUpdated must NOT be broadcast while Dashboard is hidden"
        );

        // Once Dashboard is visible (`telemetry_active == true`), live AST telemetry flows normally!
        state.set_telemetry_active(true);
        let _ = state.process_char_locked('a', &ctx, Instant::now());
        assert!(matches!(
            rx.try_recv(),
            Ok(PlatformEvent::EngineStateUpdated { .. })
        ));
    }

    #[test]
    fn test_v061_cross_app_switch_never_leaks_trailing_chars_and_preserves_new_word() {
        let mut plat = PlatformSettings::default();
        plat.per_app_rules
            .insert("code.exe".to_string(), AppInputRule::ForceEnglish);
        let state = SharedState::new(EngineConfig::default(), plat);
        let ctx = SnippetContext {
            timestamp: chrono::Local::now(),
            clipboard_text: String::new(),
        };

        // 1. User types "viết" (raw "vieets") inside App A (excel.exe, hwnd 1001, focus 1002) without trailing space.
        state.handle_foreground_app_change(ForegroundAppInfo {
            hwnd: 1001,
            pid: 5001,
            exe_name: "excel.exe".to_string(),
            ..Default::default()
        });
        state.set_browser_autocomplete_focused(true);
        assert!(!state.sync_input_window_context(1001, Some(1002)));
        for ch in "vieets".chars() {
            let _ = state.process_char_locked(ch, &ctx, Instant::now());
        }

        // 2. User switches fast to App B (hwnd 2001, focus 2002) and types 'C' BEFORE `handle_foreground_app_change` arrives!
        // Synchronous hook barrier must reset buffer immediately & clear stale `excel.exe` autocomplete context.
        assert!(state.sync_input_window_context(2001, Some(2002)));
        assert!(!state.is_browser_autocomplete_focused());
        let (act_c, mode_c, exe_c) = state.process_char_locked('C', &ctx, Instant::now());
        assert_eq!(
            act_c,
            KeyAction::PassThrough,
            "First char in new app must NEVER trigger minimal_replace injecting trailing chars ('eetsC') from App A"
        );
        assert_eq!(mode_c, InjectionMode::FastAtomic);
        assert_eq!(exe_c, "");

        // 3. Late `handle_foreground_app_change(2001, notepad.exe)` arrives AFTER 'C' was already typed.
        // Because config is unchanged (VI/Telex/Unicode), 'C' MUST survive so "Chào" completes intact!
        state.handle_foreground_app_change(ForegroundAppInfo {
            hwnd: 2001,
            pid: 5002,
            exe_name: "notepad.exe".to_string(),
            ..Default::default()
        });
        for ch in "haof".chars() {
            let _ = state.process_char_locked(ch, &ctx, Instant::now());
        }
        assert_eq!(state.lock_core().engine.current_word_utf8(), "Chào");

        // 4. Switching child control `hwndFocus` (2002 -> 2003) inside the SAME window resets both active word & boundary_backup!
        let _ = state.process_char_locked('.', &ctx, Instant::now()); // leaves boundary_backup for "Chào"
        assert!(state.sync_input_window_context(2001, Some(2003)));
        let (act_bs, _, _) = state.process_backspace_locked(Instant::now());
        assert_eq!(act_bs, KeyAction::PassThrough);
        let (act_s, _, _) = state.process_char_locked('s', &ctx, Instant::now());
        assert_eq!(
            act_s,
            KeyAction::PassThrough,
            "Child focus change must clear boundary_backup so Backspace+s never mutates previous control's word"
        );

        // 5. Switching to App C (`code.exe`, ForceEnglish) applies new config cleanly once watcher arrives.
        assert!(state.sync_input_window_context(3001, Some(3002)));
        state.handle_foreground_app_change(ForegroundAppInfo {
            hwnd: 3001,
            pid: 5003,
            exe_name: "code.exe".to_string(),
            ..Default::default()
        });
        assert!(!state.engine_config().vietnamese_enabled);
    }

    #[test]
    fn test_v062_vni_nfd_same_hwnd_click_caret_keyseq_and_idle_expiry() {
        let cfg = EngineConfig {
            input_method: InputMethod::Vni,
            charset: Charset::UnicodeComposite,
            ..Default::default()
        };
        let state = SharedState::new(cfg, PlatformSettings::default());
        let snippet_ctx = SnippetContext {
            timestamp: chrono::Local::now(),
            clipboard_text: String::new(),
        };

        // 1. User types "trước" (`t-r-u-o-c-7-1` in VNI + Unicode Composite NFD) in Chrome Tab 1 (hwnd 5001, focus 5002).
        state.handle_foreground_app_change(ForegroundAppInfo {
            hwnd: 5001,
            pid: 8001,
            exe_name: "chrome.exe".to_string(),
            ..Default::default()
        });
        let t0 = Instant::now();
        let tab1_ctx = InputWindowContext {
            fg_hwnd: 5001,
            focus_hwnd: Some(5002),
            caret_hwnd: Some(5002),
            click_seq: Some(10),
        };
        for ch in "truoc71".chars() {
            let _ = state.process_char_in_context(ch, &snippet_ctx, tab1_ctx, t0);
        }
        assert!(state.has_pending_buffer());
        assert_eq!(state.lock_core().engine.current_word_utf8(), "trước");

        // 2. User clicks into Chrome Tab 2 (EXACT SAME `fg_hwnd` = 5001, `focus_hwnd` = 5002, `caret_hwnd` = 5002,
        //    ONLY `click_seq` incremented 10 -> 11 via lock-free `WH_MOUSE_LL`!) and types "hôm" (`h-o-m-6`).
        let tab2_ctx = InputWindowContext {
            fg_hwnd: 5001,
            focus_hwnd: Some(5002),
            caret_hwnd: Some(5002),
            click_seq: Some(11),
        };
        let (act_h, _, _) = state.process_char_in_context('h', &snippet_ctx, tab2_ctx, t0);
        assert_eq!(act_h, KeyAction::PassThrough);
        let (act_o, _, _) = state.process_char_in_context('o', &snippet_ctx, tab2_ctx, t0);
        assert_eq!(
            act_o,
            KeyAction::PassThrough,
            "Same-HWND click must reset VNI+NFD word buffer so typing 'ho' NEVER leaks trailing 'oc71ho' from 'trước'!"
        );
        for ch in "m6".chars() {
            let _ = state.process_char_in_context(ch, &snippet_ctx, tab2_ctx, t0);
        }
        assert_eq!(state.lock_core().engine.current_word_utf8(), "hôm");

        // 3. Switching `caret_hwnd` (5002 -> 5003) inside the same `fg_hwnd`/`focus_hwnd` resets buffer immediately!
        let caret_shift_ctx = InputWindowContext {
            fg_hwnd: 5001,
            focus_hwnd: Some(5002),
            caret_hwnd: Some(5003),
            click_seq: Some(11),
        };
        let (act_a, _, _) = state.process_char_in_context('a', &snippet_ctx, caret_shift_ctx, t0);
        assert_eq!(act_a, KeyAction::PassThrough);
        assert_eq!(state.lock_core().engine.current_word_utf8(), "a");

        // 4. Async same-HWND `EVENT_OBJECT_FOCUS` probe guarded by `input_key_seq`:
        //    - When no new key arrived since snapshot -> resets cleanly.
        //    - When user already typed a new key -> MUST NOT wipe the newly typed key!
        let snap = state.current_input_key_seq();
        assert!(state.reset_word_buffer_if_key_seq_unchanged(snap));
        assert!(!state.has_pending_buffer());

        let _ = state.process_char_in_context('x', &snippet_ctx, caret_shift_ctx, t0);
        let stale_snap = state.current_input_key_seq().wrapping_sub(1);
        assert!(!state.reset_word_buffer_if_key_seq_unchanged(stale_snap));
        assert_eq!(state.lock_core().engine.current_word_utf8(), "x");

        // 5. Stale word expiry (`>= STALE_WORD_TIMEOUT`): typing after an idle pause never drags old word!
        let t_later = t0 + STALE_WORD_TIMEOUT + Duration::from_secs(1);
        let (act_c, _, _) = state.process_char_in_context('c', &snippet_ctx, caret_shift_ctx, t_later);
        assert_eq!(act_c, KeyAction::PassThrough);
        assert_eq!(state.lock_core().engine.current_word_utf8(), "c");
    }

    #[test]
    fn test_tray_update_does_not_leak_per_app_override_into_base_config() {
        let base = EngineConfig {
            charset: Charset::Unicode,
            input_method: InputMethod::Telex,
            snippets_enabled: true,
            ..Default::default()
        };

        let mut plat = PlatformSettings::default();
        plat.per_app_overrides.insert(
            "acad.exe".to_string(),
            PerAppOverride {
                charset: Some(Charset::Tcvn3),
                input_method: None,
                snippets_enabled: Some(false),
            },
        );

        let state = SharedState::new(base, plat);
        let (tx, rx) = std::sync::mpsc::channel();
        state.subscribe(tx);

        // Switch foreground app to AutoCAD -> effective engine gets TCVN3 + snippets off
        state.handle_foreground_app_change(ForegroundAppInfo {
            exe_name: "acad.exe".to_string(),
            ..Default::default()
        });
        assert_eq!(state.engine_config().charset, Charset::Tcvn3);
        assert!(!state.engine_config().snippets_enabled);

        // 1. Toggle VI/EN from System Tray while AutoCAD is focused:
        //    MUST NOT leak TCVN3 or snippets=false into base_engine_config (`P0-03`)!
        state.update_base_engine_config_from_tray(|c| {
            c.vietnamese_enabled = !c.vietnamese_enabled;
        });
        assert_eq!(state.base_engine_config().charset, Charset::Unicode);
        assert!(state.base_engine_config().snippets_enabled);
        // AutoCAD's override remains intact when only VI/EN was toggled
        assert_eq!(state.engine_config().charset, Charset::Tcvn3);

        // Verify emitted `TrayConfigUpdated` carries the clean base config (Unicode, snippets=true)
        let mut saw_clean_tray_update = false;
        while let Ok(ev) = rx.try_recv() {
            if let PlatformEvent::TrayConfigUpdated { engine, .. } = ev {
                assert_eq!(engine.charset, Charset::Unicode);
                assert!(engine.snippets_enabled);
                saw_clean_tray_update = true;
            }
        }
        assert!(saw_clean_tray_update);

        // 2. Explicitly switching Charset from Tray to VniWindows clears the conflicting AutoCAD charset override
        state.update_base_engine_config_from_tray(|c| {
            c.charset = Charset::VniWindows;
        });
        assert_eq!(state.base_engine_config().charset, Charset::VniWindows);
        assert_eq!(state.engine_config().charset, Charset::VniWindows);
        // Unrelated snippets override for AutoCAD is preserved
        assert!(!state.engine_config().snippets_enabled);
    }

    #[test]
    fn test_sync_flush_handler_and_hotkey_recording_flag() {
        let state = SharedState::default();
        assert!(!state.is_hotkey_recording_active());
        state.set_hotkey_recording_active(true);
        assert!(state.is_hotkey_recording_active());
        state.set_hotkey_recording_active(false);
        assert!(!state.is_hotkey_recording_active());

        let flushed = Arc::new(AtomicBool::new(false));
        let flushed_clone = Arc::clone(&flushed);
        state.set_sync_flush_handler(move || {
            flushed_clone.store(true, Ordering::SeqCst);
        });
        state.invoke_sync_flush();
        assert!(flushed.load(Ordering::SeqCst));
    }

    #[test]
    fn test_accurate_typing_stats_mid_word_english_restore_esc_and_short_snippet() {
        let cfg = EngineConfig {
            input_method: InputMethod::Telex,
            smart_english_restore: true,
            snippets_enabled: true,
            ..Default::default()
        };
        let state = SharedState::new(cfg, PlatformSettings::default());
        state.set_snippets(vec![SnippetEntry {
            trigger: "k".to_string(),
            expansion: "ko".to_string(),
            category: String::new(),
            enabled: true,
            case_sensitive: false,
        }]);
        let (tx, rx) = mpsc::channel();
        state.subscribe(tx);

        let ctx = SnippetContext {
            timestamp: chrono::Local::now(),
            clipboard_text: String::new(),
        };
        let win_ctx = InputWindowContext {
            fg_hwnd: 7777,
            focus_hwnd: Some(7778),
            caret_hwnd: None,
            click_seq: Some(1),
        };
        let t0 = Instant::now();

        // 1. Mid-word Smart English auto-restore (`window` triggers mid-word before space!)
        for ch in "window ".chars() {
            let _ = state.process_char_in_context(ch, &ctx, win_ctx, t0);
        }

        // 2. Short snippet (`k` + space -> `ko`)
        for ch in "k ".chars() {
            let _ = state.process_char_in_context(ch, &ctx, win_ctx, t0);
        }

        // 3. Esc restore (`ma` + `s` -> `má`, then Esc -> restores `mas`)
        for ch in "mas".chars() {
            let _ = state.process_char_in_context(ch, &ctx, win_ctx, t0);
        }
        let _ = state.restore_raw_word_in_context(win_ctx, t0);

        let mut total_en_restores = 0u64;
        let mut total_snippets = 0u64;
        let mut total_saved = 0u64;
        while let Ok(ev) = rx.try_recv() {
            if let PlatformEvent::TypingStatsDelta {
                english_restores,
                snippet_expansions,
                chars_saved,
                ..
            } = ev
            {
                total_en_restores += english_restores;
                total_snippets += snippet_expansions;
                total_saved += chars_saved;
            }
        }
        assert!(
            total_en_restores >= 2,
            "Expected both mid-word 'window' and Esc 'mas' restores to be counted (got {total_en_restores})"
        );
        assert_eq!(total_snippets, 1, "Short snippet `k -> ko` must be counted");
        assert_eq!(total_saved, 1, "`k` (1 char) -> `ko` (2 chars) saves 1 char");
    }
}
