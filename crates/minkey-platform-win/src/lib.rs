pub mod app_watcher;
pub mod clipboard;
pub mod hook;
pub mod hud_overlay;
pub mod icon_extractor;
pub mod injector;
pub mod inline_capture;
pub mod single_instance;
pub mod startup;
pub mod state;
pub mod tray;
pub mod vk_mapper;

use std::sync::Arc;

pub use app_watcher::{
    AppInputRule, AppWatcherRunner, ForegroundAppInfo, clamp_hud_to_monitor,
    clamp_hud_to_monitor_sized, get_monitor_dpi_at_point, query_caret_or_cursor_point,
    query_foreground_app,
};
pub use clipboard::{
    clear_clipboard, has_non_text_clipboard_content, read_clipboard_text, write_clipboard_text,
};
pub use hook::HookRunner;
pub use hud_overlay::{FloatingHudRunner, render_spatial_glass_hud};
pub use icon_extractor::get_app_icon_data_url;
pub use injector::{
    InjectionMode, MINKEY_EXTRA_INFO, inject_replacement, is_autocomplete_heavy_app,
};
pub use inline_capture::{
    CapturedSelection, capture_inline_selection, commit_inline_replacement, refocus_window,
};
pub use single_instance::{SingleInstanceGuard, signal_existing_instance_open_dashboard};
pub use startup::{
    AutoStartStatus, build_scheduled_task_xml, is_auto_start_enabled, is_running_as_admin,
    parse_run_registry_value, query_auto_start_status, request_relaunch_as_admin,
    request_relaunch_as_admin_with_args, set_auto_start_configured, set_auto_start_enabled,
};
pub use state::{PlatformEvent, PlatformSettings, SharedState};
pub use tray::{SystemTrayRunner, render_tray_badge_bgra};

/// All-in-one Windows IME background service combining `WH_KEYBOARD_LL`, `AppWatcherRunner`,
/// non-activating `FloatingHudRunner`, and optional native `SystemTrayRunner`.
pub struct PlatformService {
    state: Arc<SharedState>,
    hook: HookRunner,
    watcher: AppWatcherRunner,
    hud: FloatingHudRunner,
    tray: Option<SystemTrayRunner>,
}

impl PlatformService {
    pub fn start(state: Arc<SharedState>, enable_native_tray: bool) -> Self {
        let watcher = AppWatcherRunner::start(Arc::clone(&state));
        let hud = FloatingHudRunner::start(Arc::clone(&state));
        let hook = HookRunner::start(Arc::clone(&state));
        let tray = enable_native_tray.then(|| SystemTrayRunner::start(Arc::clone(&state)));

        Self {
            state,
            hook,
            watcher,
            hud,
            tray,
        }
    }

    pub fn state(&self) -> &Arc<SharedState> {
        &self.state
    }

    pub fn shutdown(&mut self) {
        if let Some(mut t) = self.tray.take() {
            t.stop();
        }
        self.hud.stop();
        self.watcher.stop();
        self.hook.stop();
    }
}
