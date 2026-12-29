pub mod app_watcher;
pub mod clipboard;
pub mod dwm_window;
pub mod hook;
pub mod hud_overlay;
pub mod icon_extractor;
pub mod injector;
pub mod inline_capture;
pub mod single_instance;
pub mod startup;
pub mod state;
pub mod system_perf;
pub mod tray;
pub mod vk_mapper;

use std::sync::Arc;

pub use app_watcher::{
    AppInputRule, AppWatcherRunner, ForegroundAppInfo, clamp_hud_to_monitor,
    clamp_hud_to_monitor_sized, classify_browser_omnibox_name, get_monitor_dpi_at_point,
    is_focus_role_input_context_shift, is_non_game_productivity_app, query_caret_or_cursor_point,
    query_foreground_app, recheck_foreground_app,
};
pub use dwm_window::{
    BackdropStatus, apply_native_glass_backdrop, set_window_position_physical,
    style_native_frameless_window,
};
pub use clipboard::{
    ClipboardCacheRunner, clear_clipboard, clipboard_sequence_number,
    has_irreplaceable_clipboard_content, has_non_text_clipboard_content,
    is_clipboard_excluded_from_monitoring, read_cached_clipboard_text, read_clipboard_rtf,
    read_clipboard_text, request_clipboard_cache_refresh, write_clipboard_text,
    write_clipboard_text_and_rtf, write_clipboard_text_transient,
};
pub use hook::{
    HookRunner, MOD_LALT, MOD_LCTRL, MOD_LSHIFT, MOD_LWIN, MOD_RALT, MOD_RCTRL, MOD_RSHIFT,
    MOD_RWIN, STALE_MODIFIER_GRACE_MS, current_mouse_click_seq, reconcile_modifier_mask,
    reconcile_modifier_state_from_os,
};
pub use hud_overlay::{FloatingHudRunner, HudVisualStyle, render_hud_styled};
pub use icon_extractor::{get_app_icon_data_url, get_app_icon_rgba};
pub use injector::{
    InjectionMode, MINKEY_EXTRA_INFO, inject_replacement, inject_replacement_with_context,
    inject_unicode_text_direct, is_autocomplete_heavy_app, is_browser_app,
};
pub use inline_capture::{
    CapturedSelection, capture_inline_selection, commit_inline_replacement, refocus_window,
};
pub use single_instance::{SingleInstanceGuard, signal_existing_instance_open_dashboard};
pub use startup::{
    AutoStartStatus, build_scheduled_task_xml, can_use_elevated_auto_start,
    current_windows_user_sid, disable_windows_restart_manager, is_auto_start_enabled,
    is_exe_in_admin_protected_dir, is_over_the_shoulder_uac, is_running_as_admin,
    migrate_run_registry_if_pointing_to, open_url_unelevated, parse_run_registry_value,
    query_auto_start_status, query_explorer_user_profile_dir, query_explorer_user_sid,
    quote_windows_arg, reconcile_auto_start_silent,
    request_relaunch_as_admin, request_relaunch_as_admin_with_args, set_auto_start_configured,
    set_auto_start_enabled, set_startup_ui_is_vi, spawn_unelevated_command_captured,
    spawn_unelevated_command_captured_cancellable, spawn_unelevated_process, system32_binary,
    task_name_for_sid, try_handle_autostart_helper_cli, update_run_registry_minimized_only,
};
pub use state::{
    CustomHotkey, InputWindowContext, PerAppOverride, PlatformEvent, PlatformSettings,
    STALE_WORD_TIMEOUT, SharedState, TrayProfileSummary, TrayQuickAction,
};
pub use system_perf::{
    HardwareProfile, accent_name_to_id, compute_recommendation, detect_hardware_profile,
    has_hardware_dx12_adapter, query_windows_apps_use_light_theme,
    resolve_effective_performance_mode,
};
pub use tray::{SystemTrayRunner, render_tray_badge_bgra};
pub use vk_mapper::vk_to_label;

/// All-in-one Windows IME background service combining `WH_KEYBOARD_LL`, `AppWatcherRunner`,
/// non-blocking `ClipboardCacheRunner`, non-activating `FloatingHudRunner`, and optional native `SystemTrayRunner`.
pub struct PlatformService {
    state: Arc<SharedState>,
    hook: HookRunner,
    watcher: AppWatcherRunner,
    clipboard_cache: ClipboardCacheRunner,
    hud: FloatingHudRunner,
    tray: Option<SystemTrayRunner>,
}

impl PlatformService {
    pub fn start(state: Arc<SharedState>, enable_native_tray: bool) -> Self {
        let clipboard_cache = ClipboardCacheRunner::start(Arc::clone(&state));
        let watcher = AppWatcherRunner::start(Arc::clone(&state));
        let hud = FloatingHudRunner::start(Arc::clone(&state));
        let hook = HookRunner::start(Arc::clone(&state));
        let tray = enable_native_tray.then(|| SystemTrayRunner::start(Arc::clone(&state)));

        Self {
            state,
            hook,
            watcher,
            clipboard_cache,
            hud,
            tray,
        }
    }

    pub fn state(&self) -> &Arc<SharedState> {
        &self.state
    }

    pub fn reinstall_hook(&self) {
        self.hook.request_reinstall();
    }

    /// Re-claims the Raw Input Keyboard watchdog registration after `winit::EventLoop` initializes.
    pub fn reclaim_keyboard_watchdog(&self) {
        self.hook.reclaim_keyboard_watchdog();
    }

    pub fn shutdown(&mut self) {
        // Always unhook `WH_KEYBOARD_LL` FIRST so keyboard input is never held hostage if any UI thread takes time to exit!
        self.hook.stop();
        if let Some(mut t) = self.tray.take() {
            t.stop();
        }
        self.hud.stop();
        self.watcher.stop();
        self.clipboard_cache.stop();
    }
}
