mod handlers_ai;
mod handlers_engine;
mod handlers_snippets;
mod handlers_system;
pub mod messages;
#[cfg(feature = "dev-preview")]
mod preview_capture;

use std::collections::{HashMap, HashSet};
#[cfg(feature = "dev-preview")]
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};

use iced::futures::SinkExt;
use iced::keyboard;
use iced::widget::{button, image as iced_image, operation, row, text_editor};
use iced::{Alignment, Element, Event, Size, Subscription, Task, Theme, mouse, time, window};
use minkey_ai::{AiQuickAction, CancelToken, CliLoginStatus, detect_cli_status};
use minkey_core::{Charset, EngineConfig, SyllableBreakdown, TextCaseTransform};
use minkey_platform_win::{
    AppInputRule, AutoStartStatus, CapturedSelection, ForegroundAppInfo, HardwareProfile,
    PlatformEvent, PlatformService, PlatformSettings, SharedState, SingleInstanceGuard,
    TrayProfileSummary, TrayQuickAction, accent_name_to_id, can_use_elevated_auto_start,
    capture_inline_selection, is_running_as_admin, query_caret_or_cursor_point,
    query_windows_apps_use_light_theme, resolve_effective_performance_mode,
    style_native_frameless_window,
};
use minstudio_ui::chrome::{TitlebarProps, spatial_header};
use minstudio_ui::theme::ghost_btn_style;
use minstudio_ui::{
    AppId, BackdropStatus, DockItem, FloatingDockState, GlassSettings, LayoutPreset,
    SpatialShellProps, StudioTheme, ThemeMode, apply_window_backdrop_for_id_with_options,
    bottom_action_dock, left_floating_dock, spatial_shell,
};

use crate::config_store::{
    PersistentStore, UserProfile, is_portable_local_config_active, resolve_is_dark_theme,
    resolve_theme_mode,
};
use crate::diagnostics;
use crate::i18n::tr;
use crate::theme::{AccentId, PaletteTokens, generate_liquid_glass_backdrop};
use crate::updater::{UpdateInfo, UpdateProgress, check_for_updates, is_portable_runtime};
use crate::views;
use crate::widgets::bento::{PillTone, status_pill};

pub use messages::*;

pub(super) const APP_ICON_PNG: &[u8] = include_bytes!("../../../../packaging/icons/32x32.png");

/// Decodes the embedded 32×32 PNG icon via `image` (`png` feature only) into an `iced::window::Icon`,
/// avoiding `iced`'s heavy `image` feature that pulls in JPEG/GIF/WebP/TIFF codecs.
pub(super) fn load_app_window_icon() -> Option<window::Icon> {
    let img = image::load_from_memory_with_format(APP_ICON_PNG, image::ImageFormat::Png).ok()?;
    let rgba = img.into_rgba8();
    let (w, h) = rgba.dimensions();
    window::icon::from_rgba(rgba.into_raw(), w, h).ok()
}

/// Runtime bridge passed from `main.rs` into the Iced daemon boot function.
pub struct DaemonBootBridge {
    pub shared: Arc<SharedState>,
    pub service: Arc<Mutex<Option<PlatformService>>>,
    pub single_instance: Arc<Mutex<Option<SingleInstanceGuard>>>,
    pub store: PersistentStore,
    pub hw_profile: HardwareProfile,
    pub launch_renderer_is_lite: bool,
    pub gpu_fallback_active: bool,
    pub start_minimized: bool,
    #[cfg(feature = "dev-preview")]
    pub capture_preview_dir: Option<PathBuf>,
}

static BOOT_BRIDGE: OnceLock<Mutex<Option<DaemonBootBridge>>> = OnceLock::new();
static PLATFORM_EVENT_RX: OnceLock<Mutex<Option<mpsc::Receiver<PlatformEvent>>>> = OnceLock::new();

pub fn install_runtime_bridge(bridge: DaemonBootBridge, event_rx: mpsc::Receiver<PlatformEvent>) {
    let _ = BOOT_BRIDGE.set(Mutex::new(Some(bridge)));
    let _ = PLATFORM_EVENT_RX.set(Mutex::new(Some(event_rx)));
}

/// Serialized background writer for `minkey_profiles.json` so rapid UI clicks never stall frames
/// on `File::sync_all()` while guaranteeing ordered writes and synchronous flush before exit.
type FlushSaveRequest = (Box<PersistentStore>, mpsc::Sender<Result<(), String>>);

enum SaveCommand {
    Async(Box<PersistentStore>),
    Flush(Box<PersistentStore>, mpsc::Sender<Result<(), String>>),
}

struct StoreSaveWorker {
    tx: mpsc::Sender<SaveCommand>,
}

impl StoreSaveWorker {
    fn start() -> Self {
        let (tx, rx) = mpsc::channel::<SaveCommand>();
        std::thread::Builder::new()
            .name("minkey-store-writer".to_string())
            .spawn(move || {
                while let Ok(cmd) = rx.recv() {
                    match cmd {
                        SaveCommand::Async(mut latest) => {
                            // Coalesce bursty back-to-back async saves into one atomic disk write
                            let mut pending_flush: Option<FlushSaveRequest> = None;
                            while let Ok(next) = rx.try_recv() {
                                match next {
                                    SaveCommand::Async(newer) => latest = newer,
                                    SaveCommand::Flush(s, done) => {
                                        pending_flush = Some((s, done));
                                        break;
                                    }
                                }
                            }
                            if let Some((s, done)) = pending_flush {
                                let res = s.save();
                                let _ = done.send(res);
                            } else if let Err(e) = latest.save() {
                                diagnostics::log_line(
                                    "ERROR",
                                    &format!("Failed to save config: {e}"),
                                );
                            }
                        }
                        SaveCommand::Flush(s, done) => {
                            let res = s.save();
                            let _ = done.send(res);
                        }
                    }
                }
            })
            .ok();
        Self { tx }
    }

    fn save_async(&self, store: PersistentStore) {
        let _ = self.tx.send(SaveCommand::Async(Box::new(store)));
    }

    fn save_sync(&self, store: PersistentStore) -> Result<(), String> {
        let (done_tx, done_rx) = mpsc::channel();
        if self
            .tx
            .send(SaveCommand::Flush(Box::new(store.clone()), done_tx))
            .is_err()
        {
            return store.save();
        }
        done_rx
            .recv_timeout(Duration::from_secs(3))
            .unwrap_or_else(|_| store.save())
    }
}

/* ============================================================================
Main Application State
============================================================================ */

pub struct MinKeyApp {
    // Platform & Persistence
    pub shared: Arc<SharedState>,
    pub service: Arc<Mutex<Option<PlatformService>>>,
    pub single_instance: Arc<Mutex<Option<SingleInstanceGuard>>>,
    pub store: PersistentStore,
    save_worker: StoreSaveWorker,
    pub hw_profile: HardwareProfile,
    pub launch_renderer_is_lite: bool,
    pub gpu_fallback_active: bool,
    pub wgpu_boot_verified: bool,
    pub is_admin: bool,
    pub is_portable: bool,
    pub can_use_elevated_auto_start: bool,
    pub log_file_path_str: String,
    pub portable_local_config: bool,
    pub windows_uses_light: bool,
    pub autostart: AutoStartStatus,
    pub autostart_busy: bool,
    pub cli_status: CliLoginStatus,

    // Separated live runtime VI/EN state (so Per-App rules never overwrite user's base profile default!)
    pub runtime_vietnamese_enabled: bool,

    // Multi-window daemon registry
    pub windows: HashMap<window::Id, WindowKind>,
    pub dashboard_id: Option<window::Id>,
    pub dashboard_maximized: bool,
    pub dashboard_minimized: bool,
    pub ai_bar_id: Option<window::Id>,

    // MinDesign v3.2 VisionOS Floating Dock & Live Glass state
    pub layout_preset: LayoutPreset,
    pub backdrop_status: BackdropStatus,
    pub glass: GlassSettings,
    pub glass_save_seq: u64,
    pub dock: FloatingDockState,
    pub shader_phase: f32,
    pub cursor_norm: [f32; 2],
    pub dashboard_size: Size,

    // Cached brand icon & atmospheric backdrop handles
    pub brand_icon_handle: iced_image::Handle,
    pub backdrop_handle: iced_image::Handle,

    // Navigation & overlays
    pub active_tab: NavTab,
    pub system_sub_tab: SystemSubTab,
    pub command_palette_open: bool,
    pub command_query: String,
    pub command_selected_idx: usize,
    pub update_modal_open: bool,
    pub recording_hotkey: Option<HotkeyRecordTarget>,

    // Live Engine & Foreground Telemetry
    pub current_app: ForegroundAppInfo,
    pub recent_apps: Vec<ForegroundAppInfo>,
    pub app_icons: HashMap<String, iced_image::Handle>,
    pub icon_loading: HashSet<String>,
    pub icon_failed_attempts: HashMap<String, u8>,
    pub bypass_reason: Option<String>,
    pub live_word: String,
    pub live_breakdown: Option<SyllableBreakdown>,
    pub last_latency_us: u64,
    pub sandbox_text: String,
    pub last_stats_save: Instant,

    // Engine custom dictionary inputs (`FEAT-04`)
    pub user_en_word_input: String,
    pub user_vn_word_input: String,

    // Apps tab inputs
    pub app_filter: String,
    pub new_app_exe: String,
    pub new_app_rule: AppInputRule,

    // Snippets tab inputs (multi-line `text_editor::Content`)
    pub snippet_search: String,
    pub snippet_category_filter: Option<String>,
    pub snippet_trigger: String,
    pub snippet_expansion_content: text_editor::Content,
    pub snippet_category: String,
    pub snippet_case_sensitive: bool,
    pub snippet_editing_trigger: Option<String>,
    pub snippet_editing_enabled: bool,
    pub snippet_paste_open: bool,
    pub snippet_paste_content: text_editor::Content,

    // AI settings & Floating AI Bar state
    pub provider_api_keys: HashMap<String, bool>,
    pub ai_api_key_input: String,
    pub ai_testing: bool,
    pub ai_test_feedback: Option<(bool, String)>,
    pub ai_save_seq: u64,
    pub ollama_models: Vec<String>,
    pub ollama_scanning: bool,
    pub ai_preset_name_input: String,
    pub ai_preset_instr_input: String,
    pub ai_bar_target_hwnd: isize,
    pub ai_bar_anchor: Option<(i32, i32)>,
    pub ai_bar_has_selection: bool,
    pub ai_bar_source_content: text_editor::Content,
    pub ai_bar_custom_prompt: String,
    pub ai_bar_busy: bool,
    pub ai_bar_request_seq: u64,
    pub ai_bar_cancel: Option<CancelToken>,
    pub ai_bar_last_action: Option<AiQuickAction>,
    pub ai_bar_result: Option<String>,
    pub ai_bar_result_content: text_editor::Content,
    pub ai_bar_elapsed_ms: Option<u64>,
    pub ai_bar_error: Option<String>,
    pub ai_bar_web_handoff: Option<String>,
    pub ai_bar_last_web_prompt: Option<String>,
    pub ai_bar_copied_feedback: bool,
    pub ai_bar_history: Vec<(String, String)>,

    // Charset Converter state
    pub conv_source: Charset,
    pub conv_target: Charset,
    pub conv_case: TextCaseTransform,
    pub conv_strip_diacritics: bool,
    pub conv_input_content: text_editor::Content,
    pub conv_output_content: text_editor::Content,
    pub conv_detected_hint: Option<String>,

    // Profiles & Diagnostics state
    pub new_profile_name: String,
    pub renaming_profile_id: Option<String>,
    pub rename_profile_input: String,
    pub profile_confirm_delete: Option<String>,
    pub diagnostics_log_text: String,

    // Updater state
    pub available_update: Option<UpdateInfo>,
    pub checking_update: bool,
    pub update_status_msg: Option<String>,
    pub update_installing: bool,
    pub update_cancel: Option<CancelToken>,
    pub update_progress: Option<UpdateProgress>,
    pub update_error: Option<String>,

    // Transient feedback toast (floating bottom pill with 4s auto-dismiss)
    pub toast: Option<(ToastTone, String)>,
    pub toast_seq: u64,

    // Optional automated screenshot preview capture pipeline (`--features dev-preview`)
    #[cfg(feature = "dev-preview")]
    pub capture_preview_dir: Option<PathBuf>,
    #[cfg(feature = "dev-preview")]
    pub capture_step: usize,
}

impl MinKeyApp {
    pub fn boot() -> (Self, Task<Message>) {
        let bridge = BOOT_BRIDGE
            .get()
            .and_then(|m| m.lock().ok())
            .and_then(|mut g| g.take())
            .expect("DaemonBootBridge must be installed before launching iced::daemon");

        if let Ok(guard) = bridge.service.lock()
            && let Some(svc) = guard.as_ref()
        {
            svc.reclaim_keyboard_watchdog();
        }

        let store = bridge.store;
        let is_vi = store.ui_lang_vi;
        let runtime_vietnamese_enabled = store.active_profile().engine.vietnamese_enabled;
        let is_admin = is_running_as_admin();
        let is_portable = is_portable_runtime();
        let can_use_elev = can_use_elevated_auto_start();
        let log_file_path_str = diagnostics::log_file_path().display().to_string();
        let portable_local_config = is_portable_local_config_active();
        let windows_uses_light = query_windows_apps_use_light_theme();
        let recent_apps = bridge.shared.recent_apps();
        let bypass_reason = bridge.shared.bypass_reason();
        let last_latency_us = bridge.shared.last_latency_us();
        let start_minimized = bridge.start_minimized;
        #[cfg(feature = "dev-preview")]
        let capture_dir = bridge.capture_preview_dir;
        #[cfg(feature = "dev-preview")]
        let is_preview = capture_dir.is_some();
        #[cfg(not(feature = "dev-preview"))]
        let is_preview = false;

        let initial_dark = resolve_is_dark_theme(&store.ui_theme, windows_uses_light);
        let initial_backdrop =
            generate_liquid_glass_backdrop(initial_dark, AccentId::from_str_name(&store.ui_accent));
        let initial_glass = store.glass.to_glass_settings();
        let layout_preset = LayoutPreset::default_for_app(AppId::MinKey);
        let initial_dock = if store.dock_pinned {
            FloatingDockState::pinned_expanded()
        } else {
            FloatingDockState::compact_minimal()
        };

        let mut app = Self {
            shared: bridge.shared,
            service: bridge.service,
            single_instance: bridge.single_instance,
            store,
            save_worker: StoreSaveWorker::start(),
            hw_profile: bridge.hw_profile,
            launch_renderer_is_lite: bridge.launch_renderer_is_lite,
            gpu_fallback_active: bridge.gpu_fallback_active,
            wgpu_boot_verified: bridge.launch_renderer_is_lite,
            is_admin,
            is_portable,
            can_use_elevated_auto_start: can_use_elev,
            log_file_path_str,
            portable_local_config,
            windows_uses_light,
            autostart: AutoStartStatus::default(),
            autostart_busy: false,
            cli_status: CliLoginStatus::default(),
            runtime_vietnamese_enabled,
            windows: HashMap::new(),
            dashboard_id: None,
            dashboard_maximized: false,
            dashboard_minimized: false,
            ai_bar_id: None,
            layout_preset,
            backdrop_status: BackdropStatus::Disabled,
            glass: initial_glass,
            glass_save_seq: 0,
            dock: initial_dock,
            shader_phase: 0.0,
            cursor_norm: [-1.0, -1.0],
            dashboard_size: Size::new(1040.0, 660.0),
            brand_icon_handle: iced_image::Handle::from_bytes(APP_ICON_PNG),
            backdrop_handle: initial_backdrop,
            active_tab: NavTab::Control,
            system_sub_tab: SystemSubTab::PerformanceTheme,
            command_palette_open: false,
            command_query: String::new(),
            command_selected_idx: 0,
            update_modal_open: false,
            recording_hotkey: None,
            current_app: ForegroundAppInfo::default(),
            recent_apps,
            app_icons: HashMap::new(),
            icon_loading: HashSet::new(),
            icon_failed_attempts: HashMap::new(),
            bypass_reason,
            live_word: String::new(),
            live_breakdown: None,
            last_latency_us,
            sandbox_text: String::new(),
            last_stats_save: Instant::now(),
            user_en_word_input: String::new(),
            user_vn_word_input: String::new(),
            app_filter: String::new(),
            new_app_exe: String::new(),
            new_app_rule: AppInputRule::ForceEnglish,
            snippet_search: String::new(),
            snippet_category_filter: None,
            snippet_trigger: String::new(),
            snippet_expansion_content: text_editor::Content::new(),
            snippet_category: String::new(),
            snippet_case_sensitive: false,
            snippet_editing_trigger: None,
            snippet_editing_enabled: true,
            snippet_paste_open: false,
            snippet_paste_content: text_editor::Content::new(),
            provider_api_keys: HashMap::new(),
            ai_api_key_input: String::new(),
            ai_testing: false,
            ai_test_feedback: None,
            ai_save_seq: 0,
            ollama_models: Vec::new(),
            ollama_scanning: false,
            ai_preset_name_input: String::new(),
            ai_preset_instr_input: String::new(),
            ai_bar_target_hwnd: 0,
            ai_bar_anchor: None,
            ai_bar_has_selection: false,
            ai_bar_source_content: text_editor::Content::new(),
            ai_bar_custom_prompt: String::new(),
            ai_bar_busy: false,
            ai_bar_request_seq: 0,
            ai_bar_cancel: None,
            ai_bar_last_action: None,
            ai_bar_result: None,
            ai_bar_result_content: text_editor::Content::new(),
            ai_bar_elapsed_ms: None,
            ai_bar_error: None,
            ai_bar_web_handoff: None,
            ai_bar_last_web_prompt: None,
            ai_bar_copied_feedback: false,
            ai_bar_history: Vec::new(),
            conv_source: Charset::Unicode,
            conv_target: Charset::VniWindows,
            conv_case: TextCaseTransform::Keep,
            conv_strip_diacritics: false,
            conv_input_content: text_editor::Content::new(),
            conv_output_content: text_editor::Content::new(),
            conv_detected_hint: None,
            new_profile_name: String::new(),
            renaming_profile_id: None,
            rename_profile_input: String::new(),
            profile_confirm_delete: None,
            diagnostics_log_text: String::new(),
            available_update: None,
            checking_update: false,
            update_status_msg: None,
            update_installing: false,
            update_cancel: None,
            update_progress: None,
            update_error: None,
            toast: None,
            toast_seq: 0,
            #[cfg(feature = "dev-preview")]
            capture_preview_dir: capture_dir,
            #[cfg(feature = "dev-preview")]
            capture_step: 0,
        };

        app.sync_tray_profiles();

        // Offload all blocking boot probes (CLI detection, Vault RPC, Auto-Start COM, Log I/O) off UI thread!
        let mut tasks: Vec<Task<Message>> = vec![
            Task::perform(
                async {
                    tokio::task::spawn_blocking(detect_cli_status)
                        .await
                        .unwrap_or_default()
                },
                Message::CliStatusLoaded,
            ),
            Self::refresh_vault_key_states_async(),
            Self::refresh_autostart_async(),
            Self::refresh_diagnostic_logs_async(40, is_vi),
        ];

        if !start_minimized || is_preview {
            tasks.push(app.spawn_dashboard_window());
        }

        if app.store.auto_check_updates && !is_preview {
            let skipped = app.store.skipped_update_version.clone();
            tasks.push(Task::perform(
                async move {
                    tokio::time::sleep(Duration::from_secs(8)).await;
                    check_for_updates(skipped, false).await
                },
                |result| Message::UpdateCheckFinished {
                    manual: false,
                    result,
                },
            ));
        }

        #[cfg(feature = "dev-preview")]
        if app.capture_preview_dir.is_some() {
            tasks.push(Task::perform(
                async {
                    tokio::time::sleep(Duration::from_millis(900)).await;
                },
                |()| Message::CapturePreviewTick,
            ));
        }

        (app, Task::batch(tasks))
    }

    pub fn is_preview_mode(&self) -> bool {
        #[cfg(feature = "dev-preview")]
        {
            self.capture_preview_dir.is_some()
        }
        #[cfg(not(feature = "dev-preview"))]
        {
            false
        }
    }

    pub fn effective_perf(&self) -> &'static str {
        resolve_effective_performance_mode(&self.store.performance_mode, &self.hw_profile)
    }

    pub fn is_lite(&self) -> bool {
        self.effective_perf() == "lite"
    }

    pub fn render_lite(&self) -> bool {
        should_render_lite(self.is_lite(), self.launch_renderer_is_lite)
    }

    pub fn is_dark(&self) -> bool {
        resolve_is_dark_theme(&self.store.ui_theme, self.windows_uses_light)
    }

    pub fn ui_is_vi(&self) -> bool {
        self.store.ui_lang_vi
    }

    pub fn effective_theme_mode(&self) -> ThemeMode {
        resolve_theme_mode(&self.store.ui_theme, self.windows_uses_light)
    }

    pub fn effective_studio_is_lite(&self) -> bool {
        self.render_lite() || self.effective_theme_mode().is_lite()
    }

    pub fn accent_id(&self) -> AccentId {
        AccentId::from_str_name(&self.store.ui_accent)
    }

    pub fn palette(&self) -> PaletteTokens {
        PaletteTokens::build_v3(
            self.effective_theme_mode(),
            self.accent_id(),
            self.render_lite(),
            self.backdrop_status,
            self.glass,
        )
    }

    pub fn studio_theme(&self) -> StudioTheme {
        self.palette().to_studio_theme()
    }

    pub fn renderer_restart_needed(&self) -> bool {
        self.is_lite() != self.launch_renderer_is_lite
    }

    pub fn effective_auto_elevate(&self) -> bool {
        self.store.auto_elevate_admin && self.can_use_elevated_auto_start
    }

    pub fn active_profile(&self) -> &UserProfile {
        self.store.active_profile()
    }

    pub fn engine(&self) -> &EngineConfig {
        &self.store.active_profile().engine
    }

    pub fn platform(&self) -> &PlatformSettings {
        &self.store.active_profile().platform
    }

    pub(super) fn refresh_backdrop(&mut self) {
        self.backdrop_handle = generate_liquid_glass_backdrop(self.is_dark(), self.accent_id());
    }

    pub(super) fn show_toast(&mut self, tone: ToastTone, msg: impl Into<String>) -> Task<Message> {
        self.toast_seq = self.toast_seq.wrapping_add(1);
        let seq = self.toast_seq;
        self.toast = Some((tone, msg.into()));
        Task::perform(
            async move {
                tokio::time::sleep(Duration::from_secs(4)).await;
                seq
            },
            Message::AutoDismissToast,
        )
    }

    pub(super) fn sync_hud_prefs(&self) {
        self.shared.set_hud_visual_prefs(
            self.render_lite(),
            !self.is_dark(),
            accent_name_to_id(self.accent_id().hud_accent_name()),
        );
    }

    pub(super) fn sync_tray_profiles(&self) {
        let summaries: Vec<TrayProfileSummary> = self
            .store
            .profiles
            .iter()
            .map(|p| TrayProfileSummary {
                id: p.id.clone(),
                name: p.name.clone(),
                active: p.id == self.store.active_profile_id,
            })
            .collect();
        self.shared.set_tray_profiles(summaries);
    }

    pub(super) fn sync_remembered_modes_to_store(&mut self) {
        self.store.remembered_app_modes = self.shared.remembered_app_modes_snapshot();
    }

    /// Non-blocking serialized save to disk via background `StoreSaveWorker`.
    pub(super) fn persist_store(&mut self) {
        if self.is_preview_mode() {
            return;
        }
        self.sync_remembered_modes_to_store();
        self.save_worker.save_async(self.store.clone());
    }

    /// Synchronous save flush before process exit, relaunch, or Portable update.
    pub(super) fn persist_store_sync(&mut self) {
        if self.is_preview_mode() {
            return;
        }
        self.sync_remembered_modes_to_store();
        if let Err(e) = self.save_worker.save_sync(self.store.clone()) {
            diagnostics::log_line("ERROR", &format!("Failed to flush config: {e}"));
            self.toast = Some((ToastTone::Err, e));
        }
    }

    pub(super) fn sync_engine_and_save(&mut self) {
        let eng = self.store.active_profile().engine.clone();
        self.shared.update_engine_config(eng);
        self.persist_store();
    }

    pub(super) fn sync_platform_and_save(&mut self) {
        let plat = self.store.active_profile().platform.clone();
        self.shared.update_platform_settings(plat);
        self.persist_store();
    }

    pub(super) fn sync_snippets_and_save(&mut self) {
        let snips = self.store.active_profile().snippets.clone();
        self.shared.set_snippets(snips);
        self.persist_store();
    }

    pub(super) fn sync_telemetry_flag(&self) {
        let active = self.dashboard_id.is_some()
            && !self.dashboard_minimized
            && self.active_tab == NavTab::Control;
        self.shared.set_telemetry_active(active);
    }

    pub(super) fn ensure_platform_service_running(&self) {
        if self.is_preview_mode() {
            return;
        }
        if let Ok(mut guard) = self.single_instance.lock()
            && guard.is_none()
        {
            *guard = SingleInstanceGuard::try_acquire_with_signal(false, false);
        }
        if let Ok(mut guard) = self.service.lock()
            && guard.is_none()
        {
            *guard = Some(PlatformService::start(Arc::clone(&self.shared), true));
            diagnostics::log_line(
                "INFO",
                "PlatformService restarted after aborted relaunch/update.",
            );
        }
    }

    pub(super) fn note_gpu_window_opening(&self) {
        if !self.launch_renderer_is_lite && !self.wgpu_boot_verified {
            diagnostics::mark_wgpu_boot_starting();
        }
    }

    pub(super) fn spawn_dashboard_window(&mut self) -> Task<Message> {
        if let Some(id) = self.dashboard_id {
            self.dashboard_minimized = false;
            self.sync_telemetry_flag();
            return Task::batch([window::minimize(id, false), window::gain_focus(id)]);
        }

        let icon = load_app_window_icon();
        let settings = window::Settings {
            size: Size::new(1040.0, 660.0),
            min_size: Some(Size::new(900.0, 580.0)),
            position: window::Position::Centered,
            resizable: true,
            decorations: false,
            transparent: !self.launch_renderer_is_lite,
            visible: true,
            level: window::Level::Normal,
            icon,
            exit_on_close_request: false,
            platform_specific: window::settings::PlatformSpecific {
                drag_and_drop: true,
                skip_taskbar: false,
                undecorated_shadow: true,
                corner_preference: window::settings::platform::CornerPreference::Round,
            },
            ..window::Settings::default()
        };

        self.note_gpu_window_opening();
        let (id, open_task) = window::open(settings);
        self.dashboard_size = Size::new(1040.0, 660.0);
        self.windows.insert(id, WindowKind::Dashboard);
        self.dashboard_id = Some(id);
        self.dashboard_maximized = false;
        self.dashboard_minimized = false;
        self.sync_telemetry_flag();
        open_task.map(Message::WindowOpened)
    }

    pub(super) fn apply_dwm_style(&self, id: window::Id) -> Task<Message> {
        let p = self.palette();
        window::run(id, move |w| {
            use iced::window::raw_window_handle::RawWindowHandle;
            if let Ok(handle) = w.window_handle()
                && let RawWindowHandle::Win32(win32) = handle.as_raw()
            {
                style_native_frameless_window(win32.hwnd.get(), p.is_dark, Some(p.dwm_border_rgb));
            }
        })
        .map(|()| Message::NoOp)
    }

    /// Targets the Dashboard `window::Id` directly via `minstudio_ui` (eliminating `dash_is_oldest` hacks!).
    pub(super) fn apply_dashboard_backdrop(&self) -> Task<Message> {
        let Some(dash_id) = self.dashboard_id else {
            return Task::none();
        };
        let mode = self.effective_theme_mode();
        if self.render_lite() {
            let status = if mode.is_translucent() {
                BackdropStatus::OpaqueFallback
            } else {
                BackdropStatus::Disabled
            };
            return Task::batch([
                self.apply_dwm_style(dash_id),
                Task::done(Message::BackdropUpdated(status)),
            ]);
        }
        apply_window_backdrop_for_id_with_options(
            dash_id,
            mode,
            self.glass.blur_mode,
            true,
            Message::BackdropUpdated,
        )
    }

    pub(super) fn apply_dwm_style_all(&self) -> Task<Message> {
        let mut tasks: Vec<Task<Message>> = Vec::new();
        if self.dashboard_id.is_some() {
            tasks.push(self.apply_dashboard_backdrop());
        }
        if let Some(ai_id) = self.ai_bar_id {
            tasks.push(self.apply_dwm_style(ai_id));
        }
        Task::batch(tasks)
    }

    pub(super) fn shutdown_platform_service(&self) {
        diagnostics::mark_wgpu_boot_succeeded();
        if let Ok(mut guard) = self.service.lock()
            && let Some(mut svc) = guard.take()
        {
            svc.shutdown();
        }
        if let Ok(mut guard) = self.single_instance.lock() {
            let _ = guard.take();
        }
    }

    fn close_dashboard_window(&mut self) -> Task<Message> {
        self.command_palette_open = false;
        self.update_modal_open = false;
        self.recording_hotkey = None;
        self.dashboard_maximized = false;
        self.dashboard_minimized = false;
        self.dock.set_hovered(false);
        self.cursor_norm = [-1.0, -1.0];
        if let Some(id) = self.dashboard_id.take() {
            self.windows.remove(&id);
            self.sync_telemetry_flag();
            return window::close(id);
        }
        Task::none()
    }

    /* ========================================================================
    Iced Program Hooks: title / theme / style / subscription / update / view
    ======================================================================== */

    pub fn title(&self, id: window::Id) -> String {
        match self.windows.get(&id) {
            Some(WindowKind::AiBar) => "MinKey AI Command Bar".to_string(),
            _ => format!("MinKey v{}", env!("CARGO_PKG_VERSION")),
        }
    }

    pub fn theme(&self, id: window::Id) -> Theme {
        match self.windows.get(&id).copied() {
            Some(WindowKind::AiBar) => self.palette().iced_theme_ai_bar(),
            _ => self.studio_theme().iced_theme(),
        }
    }

    /// Reads exact window clear color & ink directly from that window's `Theme` palette
    /// (zero fragile theme-name string matching!).
    pub fn style(&self, theme: &Theme) -> iced::theme::Style {
        let pal = theme.palette();
        iced::theme::Style {
            background_color: pal.background,
            text_color: pal.text,
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let platform_sub = Subscription::run(platform_event_stream);
        let close_req_sub = window::close_requests().map(Message::WindowCloseRequested);
        let close_done_sub = window::close_events().map(Message::WindowClosed);

        let dash_visible = self.dashboard_id.is_some() && !self.dashboard_minimized;
        let track_cursor = dash_visible && !self.effective_studio_is_lite();
        let recording = self.recording_hotkey.is_some();

        let event_sub = match (recording, track_cursor) {
            (true, true) => iced::event::listen_with(listen_events_recording_full),
            (true, false) => iced::event::listen_with(listen_events_recording_lite),
            (false, true) => iced::event::listen_with(listen_events_full),
            (false, false) => iced::event::listen_with(listen_events_lite),
        };

        // 0% CPU when hidden in tray OR minimized!
        let ui_timer = if dash_visible {
            if self.dock.is_animating() {
                time::every(Duration::from_millis(16)).map(|_| Message::UiTick(0.016))
            } else if !self.effective_studio_is_lite() {
                time::every(Duration::from_millis(33)).map(|_| Message::UiTick(0.033))
            } else {
                Subscription::none()
            }
        } else {
            Subscription::none()
        };

        let update_timer = if self.store.auto_check_updates && !self.is_preview_mode() {
            time::every(Duration::from_secs(12 * 3600)).map(|_| Message::CheckUpdatesNow(false))
        } else {
            Subscription::none()
        };

        Subscription::batch([
            platform_sub,
            close_req_sub,
            close_done_sub,
            event_sub,
            ui_timer,
            update_timer,
        ])
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        if let Some(task) = self.handle_engine_message(message.clone()) {
            return task;
        }
        if let Some(task) = self.handle_snippets_message(message.clone()) {
            return task;
        }
        if let Some(task) = self.handle_ai_message(message.clone()) {
            return task;
        }
        if let Some(task) = self.handle_system_message(message.clone()) {
            return task;
        }

        match message {
            Message::NoOp => Task::none(),

            /* ---------------- Window Lifecycle ---------------- */
            Message::WindowOpened(id) => {
                if !self.launch_renderer_is_lite && !self.wgpu_boot_verified {
                    self.wgpu_boot_verified = true;
                    diagnostics::mark_wgpu_boot_succeeded();
                }
                let mut tasks = Vec::new();
                match self.windows.get(&id) {
                    Some(WindowKind::AiBar) => {
                        tasks.push(self.apply_dwm_style(id));
                        if let Some(anchor) = self.ai_bar_anchor {
                            tasks.push(Self::position_ai_bar_near_caret(id, Some(anchor)));
                        }
                        tasks.push(window::gain_focus(id));
                    }
                    Some(WindowKind::Dashboard) => {
                        tasks.push(self.apply_dashboard_backdrop());
                        tasks.push(window::is_maximized(id).map(Message::WindowMaximizedQueried));
                    }
                    None => {}
                }
                Task::batch(tasks)
            }
            Message::WindowCloseRequested(id) => match self.windows.get(&id).copied() {
                Some(WindowKind::Dashboard) => self.close_dashboard_window(),
                Some(WindowKind::AiBar) => self.close_ai_bar_window_ex(true),
                None => window::close(id),
            },
            Message::WindowClosed(id) => {
                self.windows.remove(&id);
                if self.dashboard_id == Some(id) {
                    self.dashboard_id = None;
                    self.dashboard_maximized = false;
                    self.dashboard_minimized = false;
                    self.command_palette_open = false;
                    self.update_modal_open = false;
                    self.recording_hotkey = None;
                    self.dock.set_hovered(false);
                    self.cursor_norm = [-1.0, -1.0];
                    self.sync_telemetry_flag();
                }
                if self.ai_bar_id == Some(id) {
                    self.ai_bar_id = None;
                    self.ai_bar_target_hwnd = 0;
                    self.cancel_active_ai_request();
                }
                Task::none()
            }
            Message::WindowMaximizedQueried(is_max) => {
                self.dashboard_maximized = is_max;
                Task::none()
            }
            Message::WindowFocusChanged(id, focused) => {
                if self.dashboard_id == Some(id) && focused && self.dashboard_minimized {
                    self.dashboard_minimized = false;
                    self.sync_telemetry_flag();
                }
                Task::none()
            }
            Message::FileDropped(path) => self.handle_file_dropped(path),
            Message::DragWindow(id) => window::drag(id),
            Message::MinimizeWindow(id) => {
                if self.dashboard_id == Some(id) {
                    self.dashboard_minimized = true;
                    self.dock.set_hovered(false);
                    self.cursor_norm = [-1.0, -1.0];
                    self.sync_telemetry_flag();
                }
                window::minimize(id, true)
            }
            Message::ToggleMaximizeWindow(id) => {
                self.dashboard_maximized = !self.dashboard_maximized;
                Task::batch([
                    window::toggle_maximize(id),
                    window::is_maximized(id).map(Message::WindowMaximizedQueried),
                ])
            }
            Message::CloseDashboardToTray => self.close_dashboard_window(),
            Message::QuitApp => {
                self.cancel_active_ai_request();
                if let Some(tok) = self.update_cancel.take() {
                    tok.cancel();
                }
                self.persist_store_sync();
                self.shutdown_platform_service();
                iced::exit()
            }

            /* ---------------- Cursor / Resize / Tick ---------------- */
            Message::DashboardCursorMoved(win_id, pos) => {
                if self.dashboard_id == Some(win_id) && !self.dashboard_minimized {
                    self.cursor_norm = [
                        (pos.x / self.dashboard_size.width.max(1.0)).clamp(0.0, 1.0),
                        (pos.y / self.dashboard_size.height.max(1.0)).clamp(0.0, 1.0),
                    ];
                }
                Task::none()
            }
            Message::DashboardCursorLeft(win_id) => {
                if self.dashboard_id == Some(win_id) {
                    self.cursor_norm = [-1.0, -1.0];
                }
                Task::none()
            }
            Message::DashboardResized(win_id, size) => {
                if self.dashboard_id == Some(win_id) {
                    if size.width < 1.0 || size.height < 1.0 {
                        self.dashboard_minimized = true;
                        self.sync_telemetry_flag();
                    } else {
                        self.dashboard_size = size;
                        if self.dashboard_minimized {
                            self.dashboard_minimized = false;
                            self.sync_telemetry_flag();
                        }
                    }
                }
                Task::none()
            }
            Message::UiTick(dt) => {
                self.dock.tick(dt);
                if !self.effective_studio_is_lite() {
                    // Wrap modulo TAU so float precision never degrades across multi-day uptime!
                    self.shader_phase = (self.shader_phase + dt) % std::f32::consts::TAU;
                }
                Task::none()
            }

            /* ---------------- Keyboard Shortcuts & Hotkey Recorder ---------------- */
            Message::KeyboardShortcut(win_id, kev, consumed) => {
                if let keyboard::Event::KeyPressed {
                    key,
                    physical_key,
                    modifiers,
                    ..
                } = kev
                {
                    // 1. Active Hotkey Recorder takes priority on Dashboard
                    if self.dashboard_id == Some(win_id)
                        && let Some(target) = self.recording_hotkey
                    {
                        return self.handle_hotkey_record_key(
                            target,
                            &key,
                            &physical_key,
                            modifiers,
                        );
                    }

                    // 2. Global Dashboard shortcuts (blocked while Update Modal is open!)
                    if self.dashboard_id == Some(win_id) && !self.update_modal_open {
                        if modifiers.control() {
                            match key.as_ref() {
                                keyboard::Key::Character("k" | "K") => {
                                    return self.update(Message::ToggleCommandPalette);
                                }
                                keyboard::Key::Character("1") if !consumed => {
                                    return self.update(Message::SelectTab(NavTab::Control));
                                }
                                keyboard::Key::Character("2") if !consumed => {
                                    return self.update(Message::SelectTab(NavTab::Engine));
                                }
                                keyboard::Key::Character("3") if !consumed => {
                                    return self.update(Message::SelectTab(NavTab::Apps));
                                }
                                keyboard::Key::Character("4") if !consumed => {
                                    return self.update(Message::SelectTab(NavTab::Snippets));
                                }
                                keyboard::Key::Character("5") if !consumed => {
                                    return self.update(Message::SelectTab(NavTab::Ai));
                                }
                                keyboard::Key::Character("6") if !consumed => {
                                    return self.update(Message::SelectTab(NavTab::System));
                                }
                                _ => {}
                            }
                        }

                        // Tab / Shift+Tab keyboard focus traversal
                        if !consumed
                            && !self.command_palette_open
                            && matches!(key, keyboard::Key::Named(keyboard::key::Named::Tab))
                            && !modifiers.control()
                            && !modifiers.alt()
                        {
                            return if modifiers.shift() {
                                operation::focus_previous()
                            } else {
                                operation::focus_next()
                            };
                        }
                    }

                    // 3. Command Palette navigation + auto-scroll
                    if self.dashboard_id == Some(win_id) && self.command_palette_open {
                        match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::ArrowDown) => {
                                return self.update(Message::CommandPaletteMove(1));
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowUp) => {
                                return self.update(Message::CommandPaletteMove(-1));
                            }
                            keyboard::Key::Named(keyboard::key::Named::Enter) if !consumed => {
                                return self.update(Message::CommandPaletteConfirm);
                            }
                            _ => {}
                        }
                    }

                    // 4. Escape closes AI Bar or Dashboard overlays
                    if matches!(key, keyboard::Key::Named(keyboard::key::Named::Escape)) {
                        if self.ai_bar_id == Some(win_id) {
                            return self.close_ai_bar_window_ex(true);
                        }
                        if self.command_palette_open || self.update_modal_open {
                            return self.update(Message::CloseOverlays);
                        }
                    }

                    // 5. Floating AI Bar quick-action shortcuts (require unmodified 1–4!)
                    if !consumed
                        && self.ai_bar_id == Some(win_id)
                        && !self.ai_bar_busy
                        && modifiers.is_empty()
                    {
                        match key.as_ref() {
                            keyboard::Key::Character("1") => {
                                return self.update(Message::AiBarRunAction(
                                    AiQuickAction::RestoreAccentsAndFix,
                                ));
                            }
                            keyboard::Key::Character("2") => {
                                return self.update(Message::AiBarRunAction(
                                    AiQuickAction::TranslateBilingual,
                                ));
                            }
                            keyboard::Key::Character("3") => {
                                return self.update(Message::AiBarRunAction(
                                    AiQuickAction::RewriteProfessional,
                                ));
                            }
                            keyboard::Key::Character("4") => {
                                return self.update(Message::AiBarRunAction(
                                    AiQuickAction::RewriteConcise,
                                ));
                            }
                            keyboard::Key::Named(keyboard::key::Named::Enter) => {
                                if self.ai_bar_result.is_some() {
                                    return self.update(Message::AiBarCommitResult);
                                }
                                if self.ai_bar_web_handoff.is_some() {
                                    return self.update(Message::AiBarCommitClipboardWeb);
                                }
                            }
                            _ => {}
                        }
                    }
                }
                Task::none()
            }

            /* ---------------- Navigation & Overlays ---------------- */
            Message::SelectTab(tab) => {
                self.active_tab = tab;
                self.command_palette_open = false;
                self.recording_hotkey = None;
                self.sync_telemetry_flag();
                if tab == NavTab::Apps {
                    self.recent_apps = self.shared.recent_apps();
                    return self.queue_app_icons_load();
                }
                if tab == NavTab::System {
                    return Task::batch([
                        Self::refresh_diagnostic_logs_async(40, self.ui_is_vi()),
                        Self::refresh_autostart_async(),
                    ]);
                }
                Task::none()
            }
            Message::SelectSystemSubTab(sub) => {
                self.active_tab = NavTab::System;
                self.system_sub_tab = sub;
                self.recording_hotkey = None;
                self.sync_telemetry_flag();
                if sub == SystemSubTab::WindowsUpdates {
                    return Task::batch([
                        Self::refresh_diagnostic_logs_async(40, self.ui_is_vi()),
                        Self::refresh_autostart_async(),
                    ]);
                }
                Task::none()
            }
            Message::ToggleCommandPalette => {
                if self.update_modal_open {
                    return Task::none();
                }
                self.command_palette_open = !self.command_palette_open;
                self.recording_hotkey = None;
                self.command_query.clear();
                self.command_selected_idx = 0;
                if self.command_palette_open {
                    return Task::batch([
                        operation::focus(iced::widget::Id::new(COMMAND_PALETTE_INPUT_ID)),
                        operation::scroll_to(
                            iced::widget::Id::new(COMMAND_PALETTE_SCROLL_ID),
                            operation::AbsoluteOffset {
                                x: None,
                                y: Some(0.0),
                            },
                        ),
                    ]);
                }
                Task::none()
            }
            Message::CommandQueryChanged(q) => {
                self.command_query = q;
                self.command_selected_idx = 0;
                operation::scroll_to(
                    iced::widget::Id::new(COMMAND_PALETTE_SCROLL_ID),
                    operation::AbsoluteOffset {
                        x: None,
                        y: Some(0.0),
                    },
                )
            }
            Message::CommandPaletteMove(delta) => {
                let len = views::overlays::filtered_palette_commands(
                    &self.command_query,
                    self.ui_is_vi(),
                )
                .len();
                if len > 0 {
                    let next = (self.command_selected_idx as i32 + delta).rem_euclid(len as i32);
                    self.command_selected_idx = next as usize;
                    // Smoothly keep the selected command row visible inside the 270px viewport (~40px/row)
                    let target_y = (self.command_selected_idx as f32 * 40.0 - 96.0).max(0.0);
                    return operation::scroll_to(
                        iced::widget::Id::new(COMMAND_PALETTE_SCROLL_ID),
                        operation::AbsoluteOffset {
                            x: None,
                            y: Some(target_y),
                        },
                    );
                }
                Task::none()
            }
            Message::CommandPaletteConfirm => {
                let cmds = views::overlays::filtered_palette_commands(
                    &self.command_query,
                    self.ui_is_vi(),
                );
                if let Some((_, _, msg)) = cmds.get(self.command_selected_idx).cloned() {
                    return self.update(Message::RunPaletteCommand(Box::new(msg)));
                }
                Task::none()
            }
            Message::RunPaletteCommand(inner) => {
                self.command_palette_open = false;
                self.command_query.clear();
                self.command_selected_idx = 0;
                self.update(*inner)
            }
            Message::CloseOverlays => {
                self.command_palette_open = false;
                self.recording_hotkey = None;
                if !self.update_installing {
                    self.update_modal_open = false;
                }
                Task::none()
            }
            Message::OpenUpdateModal => {
                if self.available_update.is_some() {
                    self.update_modal_open = true;
                }
                Task::none()
            }
            Message::DismissToast => {
                self.toast = None;
                Task::none()
            }
            Message::AutoDismissToast(seq) => {
                if self.toast_seq == seq {
                    self.toast = None;
                }
                Task::none()
            }

            /* ---------------- Background Platform Events ---------------- */
            Message::PlatformEventReceived(ev) => self.handle_platform_event(ev),

            #[cfg(feature = "dev-preview")]
            Message::CapturePreviewTick => self.handle_preview_capture_tick(),
            #[cfg(feature = "dev-preview")]
            Message::CapturePreviewSaved(filename, shot) => {
                self.handle_preview_capture_saved(filename, shot)
            }

            // Already handled by domain routers above
            _ => Task::none(),
        }
    }

    fn handle_platform_event(&mut self, ev: PlatformEvent) -> Task<Message> {
        let is_vi = self.ui_is_vi();
        match ev {
            PlatformEvent::ModeChanged {
                vietnamese_enabled,
                from_per_app_rule,
                ..
            } => {
                // Always reflect live mode on Dashboard orb & status island;
                // ONLY mutate persisted base profile default when user manually toggled VI/EN!
                self.runtime_vietnamese_enabled = vietnamese_enabled;
                if !from_per_app_rule {
                    self.store.active_profile_mut().engine.vietnamese_enabled = vietnamese_enabled;
                }
                Task::none()
            }
            PlatformEvent::TrayConfigUpdated { engine, platform } => {
                self.runtime_vietnamese_enabled = self.shared.engine_config().vietnamese_enabled;
                let prof = self.store.active_profile_mut();
                prof.engine = engine;
                prof.platform = platform;
                self.persist_store();
                Task::none()
            }
            PlatformEvent::ForegroundAppChanged(app) => {
                self.current_app = app;
                if self.active_tab == NavTab::Apps {
                    self.recent_apps = self.shared.recent_apps();
                    return self.queue_app_icons_load();
                }
                Task::none()
            }
            PlatformEvent::EngineStateUpdated {
                word_surface,
                breakdown,
                latency_us,
            } => {
                self.live_word = word_surface;
                self.live_breakdown = breakdown;
                self.last_latency_us = latency_us;
                Task::none()
            }
            PlatformEvent::BypassStateChanged { reason, .. } => {
                self.bypass_reason = reason;
                Task::none()
            }
            PlatformEvent::AiAssistantHotkey => {
                if self.active_profile().ai.enabled {
                    return Task::perform(
                        async {
                            tokio::task::spawn_blocking(capture_inline_selection)
                                .await
                                .unwrap_or_else(|_| CapturedSelection {
                                    target_hwnd: 0,
                                    selected_text: String::new(),
                                    anchor_point: query_caret_or_cursor_point(),
                                })
                        },
                        Message::AiBarCapturedAndOpen,
                    );
                }
                Task::none()
            }
            PlatformEvent::QuickConvertClipboardRequested => self.perform_quick_convert_clipboard(),
            PlatformEvent::SystemThemeChanged { is_light } => {
                self.windows_uses_light = is_light;
                if self.store.ui_theme == "system" {
                    self.refresh_backdrop();
                    self.sync_hud_prefs();
                    return self.apply_dwm_style_all();
                }
                Task::none()
            }
            PlatformEvent::TypingStatsDelta {
                vietnamese_words,
                english_restores,
                snippet_expansions,
                chars_saved,
            } => {
                let stats = &mut self.store.typing_stats;
                stats.vietnamese_words = stats.vietnamese_words.saturating_add(vietnamese_words);
                stats.english_restores = stats.english_restores.saturating_add(english_restores);
                stats.snippet_expansions =
                    stats.snippet_expansions.saturating_add(snippet_expansions);
                stats.chars_saved = stats.chars_saved.saturating_add(chars_saved);
                if self.last_stats_save.elapsed() >= Duration::from_secs(30) {
                    self.last_stats_save = Instant::now();
                    self.persist_store();
                }
                Task::none()
            }
            PlatformEvent::TrayQuickAction(action) => match action {
                TrayQuickAction::QuickConvertClipboard => self.perform_quick_convert_clipboard(),
                TrayQuickAction::SwitchProfile { profile_id } => {
                    self.update(Message::SwitchProfile(profile_id))
                }
                TrayQuickAction::CheckForUpdates => {
                    let open_task = self.spawn_dashboard_window();
                    let check_task = self.update(Message::CheckUpdatesNow(true));
                    Task::batch([open_task, check_task])
                }
                TrayQuickAction::RelaunchAsAdmin => self.update(Message::RelaunchAsAdmin),
                TrayQuickAction::SetCurrentAppRule { exe_name, rule } => self.update(
                    Message::SetPerAppRule(exe_name, AppRuleOpt::new(rule, is_vi)),
                ),
            },
            PlatformEvent::RequestOpenDashboard => self.spawn_dashboard_window(),
            PlatformEvent::RequestOpenUpdateDialog => {
                self.update_modal_open = self.available_update.is_some();
                self.spawn_dashboard_window()
            }
            PlatformEvent::RequestReinstallHook => self.update(Message::ReinstallHook),
            PlatformEvent::HookRecovered {
                reinstall_count, ..
            } => {
                diagnostics::log_line(
                    "WARN",
                    &format!("Hook watchdog recovered hook (#{reinstall_count})."),
                );
                self.show_toast(
                    ToastTone::Info,
                    if is_vi {
                        format!("Watchdog đã tự khôi phục Hook (lần #{reinstall_count}).")
                    } else {
                        format!("Watchdog automatically recovered Hook (#{reinstall_count}).")
                    },
                )
            }
            PlatformEvent::HookError { message } => {
                diagnostics::log_line("ERROR", &format!("Hook error: {message}"));
                self.show_toast(ToastTone::Err, message)
            }
            PlatformEvent::RequestQuit => self.update(Message::QuitApp),
            _ => Task::none(),
        }
    }

    pub fn view(&self, id: window::Id) -> Element<'_, Message> {
        let p = self.palette();
        match self.windows.get(&id).copied() {
            Some(WindowKind::AiBar) => views::ai_bar_view::view(self, id, p),
            _ => self.view_dashboard(id, p),
        }
    }

    fn view_dashboard(&self, id: window::Id, p: PaletteTokens) -> Element<'_, Message> {
        let t = p.to_studio_theme();
        let is_vi = self.ui_is_vi();

        let subtitle = if self.render_lite() {
            "Lite CPU · 0 MB VRAM"
        } else if is_vi {
            "Bộ gõ Tiếng Việt · Native Rust"
        } else {
            "Vietnamese IME · Native Rust"
        };
        let palette_ph = tr(
            is_vi,
            "Tìm nhanh lệnh, chuyển mục...",
            "Quick command, jump to tab...",
        );
        let header_logo: Element<'_, Message> = iced_image(self.brand_icon_handle.clone())
            .width(iced::Length::Fixed(24.0))
            .height(iced::Length::Fixed(24.0))
            .into();

        let header = spatial_header(TitlebarProps {
            theme: t,
            subtitle,
            version: concat!("v", env!("CARGO_PKG_VERSION")),
            is_vi,
            is_maximized: self.dashboard_maximized,
            brand_icon: Some(header_logo),
            palette_placeholder: Some(palette_ph),
            on_toggle_mode: None,
            on_toggle_lang: Message::ToggleUiLanguage,
            on_open_palette: Some(Message::ToggleCommandPalette),
            on_minimize: Some(Message::MinimizeWindow(id)),
            on_maximize: Some(Message::ToggleMaximizeWindow(id)),
            on_close: Some(Message::CloseDashboardToTray),
            on_drag: Some(Message::DragWindow(id)),
        });

        let dock_items: Vec<DockItem<'_, Message>> = NavTab::ALL
            .iter()
            .map(|&tab| {
                let accent = match tab {
                    NavTab::Control => t.accent_from,
                    NavTab::Engine => p.feat_cyan,
                    NavTab::Apps => p.feat_violet,
                    NavTab::Snippets => p.feat_emerald,
                    NavTab::Ai => p.feat_amber,
                    NavTab::System => t.accent_to,
                };
                DockItem {
                    label: tab.label_for(is_vi),
                    sublabel: Some(tab.sublabel_for(is_vi)),
                    monogram: tab.monogram_for(is_vi),
                    accent,
                    active: self.active_tab == tab,
                    on_press: Message::SelectTab(tab),
                }
            })
            .collect();

        let left_dock = left_floating_dock(
            t,
            self.dock,
            dock_items,
            is_vi,
            Message::DockHover(true),
            Message::DockHover(false),
            Message::ToggleDockPin,
        );

        let page: Element<'_, Message> = match self.active_tab {
            NavTab::Control => views::control_view::view(self, p),
            NavTab::Engine => views::engine_view::view(self, p),
            NavTab::Apps => views::apps_view::view(self, p),
            NavTab::Snippets => views::snippets_view::view(self, p),
            NavTab::Ai => views::ai_view::view(self, p),
            NavTab::System => views::system_view::view(self, p),
        };

        let bottom_dock = self.available_update.as_ref().map(|upd| {
            let upd_row = row![
                button(status_pill(
                    p,
                    PillTone::Ok,
                    format!("↑ v{}", upd.latest_version),
                ))
                .padding(0)
                .style(ghost_btn_style(t, false, 999.0))
                .on_press(Message::OpenUpdateModal)
            ]
            .align_y(Alignment::Center);
            bottom_action_dock(t, upd_row)
        });

        let has_bottom_dock = bottom_dock.is_some();
        let modal_overlay = if self.command_palette_open {
            Some(views::overlays::command_palette_modal(self, p))
        } else if self.update_modal_open {
            Some(views::overlays::update_modal(self, p))
        } else {
            self.toast.as_ref().map(|(tone, msg)| {
                views::overlays::floating_toast_overlay(*tone, msg, p, has_bottom_dock)
            })
        };

        spatial_shell(SpatialShellProps {
            theme: t,
            time_sec: self.shader_phase,
            cursor_norm: self.cursor_norm,
            dock_state: self.dock,
            header,
            left_dock,
            main_content: page,
            bottom_dock,
            modal_overlay,
        })
    }
}

/* ============================================================================
Filtered Iced Event Listeners (Zero Wasted Events in Lite / Tray Mode)
============================================================================ */

fn map_shared_event(
    ev: Event,
    status: iced::event::Status,
    win_id: window::Id,
    capture_all_keys: bool,
) -> Option<Message> {
    match ev {
        Event::Window(window::Event::FileDropped(path)) => Some(Message::FileDropped(path)),
        Event::Window(window::Event::Resized(size)) => {
            Some(Message::DashboardResized(win_id, size))
        }
        Event::Window(window::Event::Focused) => Some(Message::WindowFocusChanged(win_id, true)),
        Event::Window(window::Event::Unfocused) => Some(Message::WindowFocusChanged(win_id, false)),
        Event::Keyboard(
            ref kev @ keyboard::Event::KeyPressed {
                ref key, modifiers, ..
            },
        ) => {
            let is_relevant = capture_all_keys
                || (modifiers.control()
                    && matches!(
                        key.as_ref(),
                        keyboard::Key::Character("k" | "K" | "1" | "2" | "3" | "4" | "5" | "6")
                    ))
                || matches!(
                    key.as_ref(),
                    keyboard::Key::Named(
                        keyboard::key::Named::Escape
                            | keyboard::key::Named::Tab
                            | keyboard::key::Named::ArrowUp
                            | keyboard::key::Named::ArrowDown
                            | keyboard::key::Named::Enter
                    ) | keyboard::Key::Character("1" | "2" | "3" | "4")
                );
            if is_relevant {
                let consumed = status == iced::event::Status::Captured;
                Some(Message::KeyboardShortcut(win_id, kev.clone(), consumed))
            } else {
                None
            }
        }
        _ => None,
    }
}

fn listen_events_full(
    ev: Event,
    status: iced::event::Status,
    win_id: window::Id,
) -> Option<Message> {
    match ev {
        Event::Mouse(mouse::Event::CursorMoved { position }) => {
            Some(Message::DashboardCursorMoved(win_id, position))
        }
        Event::Mouse(mouse::Event::CursorLeft) => Some(Message::DashboardCursorLeft(win_id)),
        other => map_shared_event(other, status, win_id, false),
    }
}

fn listen_events_lite(
    ev: Event,
    status: iced::event::Status,
    win_id: window::Id,
) -> Option<Message> {
    map_shared_event(ev, status, win_id, false)
}

fn listen_events_recording_full(
    ev: Event,
    status: iced::event::Status,
    win_id: window::Id,
) -> Option<Message> {
    match ev {
        Event::Mouse(mouse::Event::CursorMoved { position }) => {
            Some(Message::DashboardCursorMoved(win_id, position))
        }
        Event::Mouse(mouse::Event::CursorLeft) => Some(Message::DashboardCursorLeft(win_id)),
        other => map_shared_event(other, status, win_id, true),
    }
}

fn listen_events_recording_lite(
    ev: Event,
    status: iced::event::Status,
    win_id: window::Id,
) -> Option<Message> {
    map_shared_event(ev, status, win_id, true)
}

/* ============================================================================
Background Platform Event Stream & Pure Helpers
============================================================================ */

fn platform_event_stream() -> impl iced::futures::Stream<Item = Message> {
    iced::stream::channel(64, async move |mut sender| {
        let rx_opt = PLATFORM_EVENT_RX
            .get()
            .and_then(|m| m.lock().ok())
            .and_then(|mut g| g.take());

        let Some(std_rx) = rx_opt else {
            futures_pending_forever().await;
            return;
        };

        let (tx_async, mut rx_async) = tokio::sync::mpsc::unbounded_channel::<PlatformEvent>();
        std::thread::Builder::new()
            .name("minkey-event-bridge".to_string())
            .spawn(move || {
                while let Ok(ev) = std_rx.recv() {
                    if tx_async.send(ev).is_err() {
                        break;
                    }
                }
            })
            .ok();

        while let Some(ev) = rx_async.recv().await {
            if sender
                .send(Message::PlatformEventReceived(ev))
                .await
                .is_err()
            {
                break;
            }
        }
    })
}

async fn futures_pending_forever() {
    std::future::pending::<()>().await;
}

pub(crate) fn should_render_lite(configured_lite: bool, launch_renderer_is_lite: bool) -> bool {
    configured_lite || launch_renderer_is_lite
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_render_lite_locks_tiny_skia_against_runtime_shadow_overlap() {
        assert!(should_render_lite(false, true));
        assert!(should_render_lite(true, true));
        assert!(should_render_lite(true, false));
        assert!(!should_render_lite(false, false));

        let p = PaletteTokens::build(true, AccentId::Sapphire, should_render_lite(false, true));
        assert!(p.is_lite);
        assert_eq!(p.card_shadow().blur_radius, 0.0);
        assert_eq!(p.popover_shadow().blur_radius, 0.0);

        for mode in ThemeMode::ALL {
            let gpu_p = PaletteTokens::build_v3(
                mode,
                AccentId::Indigo,
                false,
                if mode.is_translucent() {
                    BackdropStatus::AcrylicActive
                } else {
                    BackdropStatus::Disabled
                },
                GlassSettings::balanced(),
            );
            let studio = gpu_p.to_studio_theme();
            assert_eq!(studio.is_dark, mode.is_dark());
            assert_eq!(studio.is_lite, mode.is_lite());

            let cpu_p = PaletteTokens::build_v3(
                mode,
                AccentId::Indigo,
                true,
                BackdropStatus::AcrylicActive,
                GlassSettings::clear(),
            );
            let cpu_studio = cpu_p.to_studio_theme();
            assert!(cpu_studio.is_lite);
            assert!(!cpu_studio.backdrop_active);
            assert_ne!(
                cpu_studio.application_style().background_color,
                iced::Color::TRANSPARENT
            );
        }

        let preset = LayoutPreset::default_for_app(AppId::MinKey);
        assert_eq!(preset, LayoutPreset::UltraMinimalFocus);

        let mut dock = FloatingDockState::compact_minimal();
        assert!(!dock.pinned);
        assert_eq!(dock.width, 60.0);
        dock.set_hovered(true);
        for _ in 0..45 {
            dock.tick(0.016);
        }
        assert!(dock.width > 190.0);

        assert_eq!(AccentId::Indigo.to_mood(), None);
        for acc in AccentId::ALL {
            let p_dark = PaletteTokens::build_v3(
                ThemeMode::VisionGlass,
                acc,
                false,
                BackdropStatus::AcrylicActive,
                GlassSettings::balanced(),
            );
            let st = p_dark.to_studio_theme();
            assert_eq!(st.palette.mood, acc.to_mood());
        }
    }

    #[test]
    fn test_v060_ui_input_helpers_and_utf16_import() {
        assert_eq!(
            normalize_exe_input(r#""C:\Program Files\Microsoft VS Code\Code.exe""#),
            "code.exe"
        );
        assert_eq!(normalize_exe_input("notepad"), "notepad.exe");
        assert_eq!(normalize_exe_input("   "), "");

        assert_eq!(pick_changed_ascii_char("fs", 's'), Some('f'));
        assert_eq!(pick_changed_ascii_char("sf", 's'), Some('f'));
        assert_eq!(pick_changed_ascii_char("z", 's'), Some('z'));

        let sample = "ko:không\r\ndc:được";
        let mut le_bytes = vec![0xFFu8, 0xFEu8];
        for u in sample.encode_utf16() {
            le_bytes.extend_from_slice(&u.to_le_bytes());
        }
        assert_eq!(decode_text_bytes_utf8_or_utf16(&le_bytes).unwrap(), sample);

        let mut utf8_bom = vec![0xEF, 0xBB, 0xBF];
        utf8_bom.extend_from_slice(sample.as_bytes());
        assert_eq!(decode_text_bytes_utf8_or_utf16(&utf8_bom).unwrap(), sample);
    }

    #[test]
    fn test_v071_auto_mode_gpu_fallback_and_relaunch_decision() {
        let capable_hw = HardwareProfile {
            total_ram_mb: 32_768,
            logical_cpus: 16,
            os_build: 26300,
            is_windows_11: true,
            supports_mica: true,
            is_remote_desktop: false,
            windows_transparency_enabled: true,
            windows_animations_enabled: true,
            recommended_mode: "quality".to_string(),
            recommendation_reason: "Đủ mạnh cho chế độ Đẹp đầy đủ".to_string(),
        };
        let eff_auto = resolve_effective_performance_mode("auto", &capable_hw);
        assert_eq!(eff_auto, "quality");
        let configured_lite = eff_auto == "lite";
        assert!(!configured_lite);

        let launch_fallback_lite = true;
        assert!(should_render_lite(configured_lite, launch_fallback_lite));
        assert!(configured_lite != launch_fallback_lite);

        let launch_gpu_ok = false;
        assert!(!should_render_lite(configured_lite, launch_gpu_ok));
        assert!(configured_lite == launch_gpu_ok);
    }

    #[test]
    fn test_v073_hotkey_recorder_vk_mapping_and_bilingual_picklist_options() {
        use keyboard::Modifiers;
        use keyboard::key::{Code, Physical};

        // Plain letter without modifier must be rejected so typing is never hijacked
        let vk_a = iced_key_to_win_vk(
            &keyboard::Key::Character("a".into()),
            &Physical::Code(Code::KeyA),
        )
        .unwrap();
        assert_eq!(vk_a, 0x41);
        assert!(build_recorded_hotkey(Modifiers::empty(), vk_a).is_none());

        // Ctrl+Shift+A accepted
        let hk = build_recorded_hotkey(Modifiers::CTRL | Modifiers::SHIFT, vk_a).unwrap();
        assert!(hk.ctrl && hk.shift && !hk.alt && !hk.win && hk.vk == 0x41);

        // Standalone Function key F8 accepted without modifier
        let vk_f8 =
            iced_key_to_win_vk(&keyboard::Key::Unidentified, &Physical::Code(Code::F8)).unwrap();
        assert_eq!(vk_f8, 0x77);
        assert!(build_recorded_hotkey(Modifiers::empty(), vk_f8).is_some());

        // Bilingual pick_list Display output
        assert_eq!(
            CharsetOpt::new(Charset::Unicode, true).to_string(),
            "Unicode (Chuẩn)"
        );
        assert_eq!(
            CharsetOpt::new(Charset::Unicode, false).to_string(),
            "Unicode (Standard)"
        );
        assert_eq!(
            AppRuleOpt::new(AppInputRule::ForceEnglish, false).to_string(),
            "Always English (EN)"
        );
    }
}
