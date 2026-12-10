use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use iced::futures::SinkExt;
use iced::keyboard;
use iced::widget::{
    button, column, container, image as iced_image, mouse_area, row, space, stack, text,
};
use iced::{
    Alignment, Background, Border, Element, Length, Padding, Size, Subscription, Task, Theme,
    window,
};
use minkey_ai::{
    AiQuickAction, AiRuntimeConfig, CliLoginStatus, build_web_companion_prompt,
    build_web_companion_url, delete_api_key, detect_cli_status, has_api_key,
    launch_cli_login_terminal, run_inline_action, save_api_key, test_provider_connection,
    validate_ai_endpoint_url,
};
use minkey_core::{
    Charset, CustomKeymap, EngineConfig, InputMethod, SnippetEntry, SnippetStore,
    SyllableBreakdown, TextCaseTransform, ToneStyle, convert_text,
};
use minkey_platform_win::{
    AppInputRule, AutoStartStatus, ForegroundAppInfo, HardwareProfile, InjectionMode,
    PlatformEvent, PlatformService, PlatformSettings, SharedState, SingleInstanceGuard,
    accent_name_to_id, capture_inline_selection, clamp_hud_to_monitor_sized,
    commit_inline_replacement, get_app_icon_data_url, get_monitor_dpi_at_point,
    is_running_as_admin, open_url_unelevated, query_auto_start_status,
    query_caret_or_cursor_point, read_clipboard_text, recheck_foreground_app, refocus_window,
    request_relaunch_as_admin, resolve_effective_performance_mode, set_auto_start_configured,
    set_window_position_physical, style_native_frameless_window, write_clipboard_text,
};

use crate::config_store::{
    PersistentStore, UserProfile, normalize_performance_mode, normalize_ui_accent,
    normalize_ui_theme,
};
use crate::icons::{IconKind, icon};
use crate::theme::{
    AccentId, PaletteTokens, close_window_button_style, ghost_button_style,
};
use crate::updater::{
    UpdateInfo, UpdateProgress, check_for_updates, download_and_verify_update,
    extract_short_summary, is_portable_runtime, launch_staged_update,
};
use crate::views;
use crate::widgets::bento::{PillTone, semibold_font, status_pill, top_pill_dock};
use crate::widgets::keycap_switch::brand_emblem;

const APP_ICON_PNG: &[u8] = include_bytes!("../../../packaging/icons/32x32.png");

/// Runtime bridge passed from `main.rs` into the Iced daemon boot function.
pub struct DaemonBootBridge {
    pub shared: Arc<SharedState>,
    pub service: Arc<Mutex<Option<PlatformService>>>,
    pub single_instance: Arc<Mutex<Option<SingleInstanceGuard>>>,
    pub store: PersistentStore,
    pub hw_profile: HardwareProfile,
    pub launch_renderer_is_lite: bool,
    pub start_minimized: bool,
    pub capture_preview_dir: Option<PathBuf>,
}

static BOOT_BRIDGE: OnceLock<Mutex<Option<DaemonBootBridge>>> = OnceLock::new();
static PLATFORM_EVENT_RX: OnceLock<Mutex<Option<std::sync::mpsc::Receiver<PlatformEvent>>>> =
    OnceLock::new();

pub fn install_runtime_bridge(
    bridge: DaemonBootBridge,
    event_rx: std::sync::mpsc::Receiver<PlatformEvent>,
) {
    let _ = BOOT_BRIDGE.set(Mutex::new(Some(bridge)));
    let _ = PLATFORM_EVENT_RX.set(Mutex::new(Some(event_rx)));
}

/* ============================================================================
   UI Navigation & Selectable Wrapper Enums
   ============================================================================ */

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Control,
    Engine,
    Apps,
    Snippets,
    Ai,
    System,
}

impl NavTab {
    pub const DOCK_ITEMS: [(NavTab, &'static str); 6] = [
        (NavTab::Control, "Điều khiển"),
        (NavTab::Engine, "Bộ gõ"),
        (NavTab::Apps, "Ứng dụng"),
        (NavTab::Snippets, "Gõ tắt"),
        (NavTab::Ai, "AI"),
        (NavTab::System, "Hệ thống"),
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemSubTab {
    PerformanceTheme,
    ConvertProfiles,
    WindowsUpdates,
}

impl SystemSubTab {
    pub const ITEMS: [(SystemSubTab, &'static str); 3] = [
        (SystemSubTab::PerformanceTheme, "Hiệu năng & Giao diện"),
        (SystemSubTab::ConvertProfiles, "Chuyển mã & Hồ sơ"),
        (SystemSubTab::WindowsUpdates, "Windows & Cập nhật"),
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowKind {
    Dashboard,
    AiBar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CharsetOpt(pub Charset);

impl CharsetOpt {
    pub const ALL: [CharsetOpt; 5] = [
        CharsetOpt(Charset::Unicode),
        CharsetOpt(Charset::UnicodeComposite),
        CharsetOpt(Charset::VniWindows),
        CharsetOpt(Charset::Tcvn3),
        CharsetOpt(Charset::Cp1258),
    ];
}

impl fmt::Display for CharsetOpt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self.0 {
            Charset::Unicode => "Unicode (Chuẩn)",
            Charset::UnicodeComposite => "Unicode tổ hợp",
            Charset::VniWindows => "VNI Windows",
            Charset::Tcvn3 => "TCVN3 (ABC)",
            Charset::Cp1258 => "Windows-1258",
        };
        f.write_str(s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaseOpt(pub TextCaseTransform);

impl CaseOpt {
    pub const ALL: [CaseOpt; 5] = [
        CaseOpt(TextCaseTransform::Keep),
        CaseOpt(TextCaseTransform::UpperCase),
        CaseOpt(TextCaseTransform::LowerCase),
        CaseOpt(TextCaseTransform::TitleCase),
        CaseOpt(TextCaseTransform::SentenceCase),
    ];
}

impl fmt::Display for CaseOpt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self.0 {
            TextCaseTransform::Keep => "Giữ nguyên chữ hoa/thường",
            TextCaseTransform::UpperCase => "CHỮ IN HOA",
            TextCaseTransform::LowerCase => "chữ thường",
            TextCaseTransform::TitleCase => "Viết Hoa Mỗi Từ",
            TextCaseTransform::SentenceCase => "Viết hoa đầu câu",
        };
        f.write_str(s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppRuleOpt(pub AppInputRule);

impl AppRuleOpt {
    pub const ALL: [AppRuleOpt; 4] = [
        AppRuleOpt(AppInputRule::RememberLast),
        AppRuleOpt(AppInputRule::ForceVietnamese),
        AppRuleOpt(AppInputRule::ForceEnglish),
        AppRuleOpt(AppInputRule::BypassHook),
    ];
}

impl fmt::Display for AppRuleOpt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self.0 {
            AppInputRule::RememberLast => "Nhớ VI/EN gần nhất",
            AppInputRule::ForceVietnamese => "Luôn Tiếng Việt (VI)",
            AppInputRule::ForceEnglish => "Luôn Tiếng Anh (EN)",
            AppInputRule::BypassHook => "Bỏ qua Hook (Game)",
        };
        f.write_str(s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomKeyField {
    ToneSac,
    ToneHuyen,
    ToneHoi,
    ToneNga,
    ToneNang,
    RemoveTone,
    CircumflexA,
    CircumflexE,
    CircumflexO,
    BreveA,
    HornOu,
    StrokeD,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastTone {
    Ok,
    Warn,
    Err,
    Info,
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
    pub hw_profile: HardwareProfile,
    pub launch_renderer_is_lite: bool,
    pub is_admin: bool,
    pub is_portable: bool,
    pub autostart: AutoStartStatus,
    pub cli_status: CliLoginStatus,

    // Multi-window daemon registry
    pub windows: HashMap<window::Id, WindowKind>,
    pub dashboard_id: Option<window::Id>,
    pub ai_bar_id: Option<window::Id>,

    // Navigation & overlays
    pub active_tab: NavTab,
    pub system_sub_tab: SystemSubTab,
    pub command_palette_open: bool,
    pub command_query: String,
    pub update_modal_open: bool,

    // Live Engine & Foreground Telemetry
    pub current_app: ForegroundAppInfo,
    pub recent_apps: Vec<ForegroundAppInfo>,
    pub app_icons: HashMap<String, iced_image::Handle>,
    pub icon_loading: HashSet<String>,
    pub bypass_reason: Option<String>,
    pub live_word: String,
    pub live_breakdown: Option<SyllableBreakdown>,
    pub last_latency_us: u64,
    pub sandbox_text: String,

    // Apps tab inputs
    pub app_filter: String,
    pub new_app_exe: String,
    pub new_app_rule: AppRuleOpt,

    // Snippets tab inputs
    pub snippet_search: String,
    pub snippet_trigger: String,
    pub snippet_expansion: String,
    pub snippet_category: String,
    pub snippet_case_sensitive: bool,
    pub snippet_editing_trigger: Option<String>,
    pub snippet_paste_open: bool,
    pub snippet_paste_text: String,

    // AI settings & Floating AI Bar state
    pub ai_api_key_input: String,
    pub ai_testing: bool,
    pub ai_test_feedback: Option<(bool, String)>,
    pub ai_bar_target_hwnd: isize,
    pub ai_bar_has_selection: bool,
    pub ai_bar_source_text: String,
    pub ai_bar_custom_prompt: String,
    pub ai_bar_busy: bool,
    pub ai_bar_result: Option<String>,
    pub ai_bar_elapsed_ms: Option<u64>,
    pub ai_bar_error: Option<String>,
    pub ai_bar_web_handoff: Option<String>,

    // Charset Converter state
    pub conv_source: CharsetOpt,
    pub conv_target: CharsetOpt,
    pub conv_case: CaseOpt,
    pub conv_strip_diacritics: bool,
    pub conv_input: String,
    pub conv_output: String,

    // Profiles state
    pub new_profile_name: String,

    // Updater state
    pub available_update: Option<UpdateInfo>,
    pub checking_update: bool,
    pub update_status_msg: Option<String>,
    pub update_installing: bool,
    pub update_progress: Option<UpdateProgress>,
    pub update_error: Option<String>,

    // Transient feedback toast
    pub toast: Option<(ToastTone, String)>,

    // Optional automated screenshot preview capture pipeline (for QA verification)
    pub capture_preview_dir: Option<PathBuf>,
    pub capture_step: usize,
}

/* ============================================================================
   Messages
   ============================================================================ */

#[derive(Debug, Clone)]
pub enum Message {
    NoOp,
    // Window & Chrome
    WindowOpened(window::Id),
    WindowCloseRequested(window::Id),
    DragWindow(window::Id),
    MinimizeWindow(window::Id),
    ToggleMaximizeWindow(window::Id),
    CloseDashboardToTray,
    QuitApp,
    KeyboardShortcut(window::Id, keyboard::Event, bool),

    // Navigation & Overlays
    SelectTab(NavTab),
    SelectSystemSubTab(SystemSubTab),
    ToggleCommandPalette,
    CommandQueryChanged(String),
    CloseOverlays,
    OpenUpdateModal,
    DismissToast,

    // Core IME controls
    ToggleVietnamese,
    SetInputMethod(InputMethod),
    SetCharset(CharsetOpt),
    ToggleToneStyle,
    SetToneStyle(ToneStyle),
    SetFreeToneMarking(bool),
    SetSpellcheck(bool),
    SetSmartEnglish(bool),
    SetAllowForeignConsonants(bool),
    SetQuickStartConsonants(bool),
    SetQuickEndConsonants(bool),
    SetTelexBracketVowels(bool),
    SetSnippetsEnabled(bool),
    SetSnippetsInEnglish(bool),
    UpdateCustomKey(CustomKeyField, String),
    ResetCustomKeymap,

    // Platform controls
    SetInjectionMode(InjectionMode),
    SetSmartPerApp(bool),
    SetShowFloatingHud(bool),
    SetGameBypass(bool),
    SetCtrlShiftToggle(bool),
    SetAltZToggle(bool),
    ReinstallHook,
    PreviewFloatingHud,

    // Live Sandbox
    SandboxTextChanged(String),
    SandboxInsertSample(String),
    SandboxClear,

    // Apps tab
    AppFilterChanged(String),
    NewAppExeChanged(String),
    NewAppRuleChanged(AppRuleOpt),
    AddPerAppRule,
    SetPerAppRule(String, AppRuleOpt),
    RemovePerAppRule(String),
    AppIconLoaded(String, Option<Vec<u8>>),

    // Snippets tab
    SnippetSearchChanged(String),
    SnippetTriggerChanged(String),
    SnippetExpansionChanged(String),
    SnippetCategoryChanged(String),
    SnippetCaseSensitiveChanged(bool),
    SnippetAppendVar(&'static str),
    SnippetSave,
    SnippetCancelEdit,
    SnippetStartEdit(String),
    SnippetToggleEnabled(String, bool),
    SnippetDelete(String),
    SnippetTogglePastePanel,
    SnippetPasteTextChanged(String),
    SnippetImportPasted,
    SnippetImportFileRequested,
    SnippetImportFileLoaded(Result<String, String>),
    SnippetExportFileRequested,
    SnippetExportCompleted(Result<String, String>),

    // AI tab & AI Bar
    SetAiEnabled(bool),
    SetAiProvider(String),
    SetAiModel(String),
    SetAiEndpoint(String),
    AiApiKeyInputChanged(String),
    SaveAiApiKey,
    DeleteAiApiKey,
    TestAiConnection,
    AiTestConnectionFinished(Result<String, String>),
    RefreshCliStatus,
    CliStatusLoaded(CliLoginStatus),
    LaunchCliLogin(String),
    OpenAiBar,
    CloseAiBar,
    AiBarSourceChanged(String),
    AiBarCustomPromptChanged(String),
    AiBarRunAction(AiQuickAction),
    AiBarRunCustom,
    AiBarActionFinished(Result<(String, u64), String>),
    AiBarCommitResult,
    AiBarCopyResult,
    AiBarCommitClipboardWeb,

    // Theme, Accent, Performance
    SetTheme(String),
    ToggleTheme,
    SetAccent(AccentId),
    SetPerformanceMode(String),
    CyclePerformanceMode,
    RelaunchForRenderer,

    // Charset Converter
    ConvSourceChanged(CharsetOpt),
    ConvTargetChanged(CharsetOpt),
    ConvSwapCharsets,
    ConvCaseChanged(CaseOpt),
    ConvStripChanged(bool),
    ConvInputChanged(String),
    ConvRun,
    ConvPasteAndRun,
    ConvCopyOutput,
    ConvClear,

    // Profiles
    SwitchProfile(String),
    NewProfileNameChanged(String),
    CreateProfile,
    DeleteProfile(String),
    ExportProfileRequested,
    ExportProfileFinished(Result<String, String>),
    ImportProfileRequested,
    ImportProfileLoaded(Result<String, String>),

    // Windows & Updates
    ToggleAutoStart(bool),
    SetStartMinimized(bool),
    SetAutoElevate(bool),
    SyncAutoStartNow,
    RelaunchAsAdmin,
    SetAutoCheckUpdates(bool),
    CheckUpdatesNow(bool),
    UpdateCheckFinished { manual: bool, result: Result<Option<UpdateInfo>, String> },
    SkipUpdateVersion,
    StartUpdateInstall,
    UpdateDownloadProgress(UpdateProgress),
    UpdateInstallFailed(String),
    OpenExternalUrl(String),

    // Background platform events
    PlatformEventReceived(PlatformEvent),

    // Automated preview capture sequence
    CapturePreviewTick,
    CapturePreviewSaved(String, iced::window::Screenshot),
}

/* ============================================================================
   Helper Methods on MinKeyApp
   ============================================================================ */

impl MinKeyApp {
    pub fn boot() -> (Self, Task<Message>) {
        let bridge = BOOT_BRIDGE
            .get()
            .and_then(|m| m.lock().ok())
            .and_then(|mut g| g.take())
            .expect("DaemonBootBridge must be installed before launching iced::daemon");

        let mut store = bridge.store;
        // Refresh Vault API key presence for active profile
        let active_provider = store.active_profile().ai.provider.clone();
        store.active_profile_mut().ai.has_api_key = has_api_key(&active_provider);

        let is_admin = is_running_as_admin();
        let is_portable = is_portable_runtime();
        let autostart = query_auto_start_status();
        let recent_apps = bridge.shared.recent_apps();
        let bypass_reason = bridge.shared.bypass_reason();
        let last_latency_us = bridge.shared.last_latency_us();
        let start_minimized = bridge.start_minimized;
        let capture_dir = bridge.capture_preview_dir;

        let mut app = Self {
            shared: bridge.shared,
            service: bridge.service,
            single_instance: bridge.single_instance,
            store,
            hw_profile: bridge.hw_profile,
            launch_renderer_is_lite: bridge.launch_renderer_is_lite,
            is_admin,
            is_portable,
            autostart,
            cli_status: CliLoginStatus::default(),
            windows: HashMap::new(),
            dashboard_id: None,
            ai_bar_id: None,
            active_tab: NavTab::Control,
            system_sub_tab: SystemSubTab::PerformanceTheme,
            command_palette_open: false,
            command_query: String::new(),
            update_modal_open: false,
            current_app: ForegroundAppInfo::default(),
            recent_apps,
            app_icons: HashMap::new(),
            icon_loading: HashSet::new(),
            bypass_reason,
            live_word: String::new(),
            live_breakdown: None,
            last_latency_us,
            sandbox_text: String::new(),
            app_filter: String::new(),
            new_app_exe: String::new(),
            new_app_rule: AppRuleOpt(AppInputRule::ForceEnglish),
            snippet_search: String::new(),
            snippet_trigger: String::new(),
            snippet_expansion: String::new(),
            snippet_category: String::new(),
            snippet_case_sensitive: false,
            snippet_editing_trigger: None,
            snippet_paste_open: false,
            snippet_paste_text: String::new(),
            ai_api_key_input: String::new(),
            ai_testing: false,
            ai_test_feedback: None,
            ai_bar_target_hwnd: 0,
            ai_bar_has_selection: false,
            ai_bar_source_text: String::new(),
            ai_bar_custom_prompt: String::new(),
            ai_bar_busy: false,
            ai_bar_result: None,
            ai_bar_elapsed_ms: None,
            ai_bar_error: None,
            ai_bar_web_handoff: None,
            conv_source: CharsetOpt(Charset::Unicode),
            conv_target: CharsetOpt(Charset::VniWindows),
            conv_case: CaseOpt(TextCaseTransform::Keep),
            conv_strip_diacritics: false,
            conv_input: String::new(),
            conv_output: String::new(),
            new_profile_name: String::new(),
            available_update: None,
            checking_update: false,
            update_status_msg: None,
            update_installing: false,
            update_progress: None,
            update_error: None,
            toast: None,
            capture_preview_dir: capture_dir.clone(),
            capture_step: 0,
        };

        let mut tasks: Vec<Task<Message>> = Vec::new();

        // Detect installed CLI tools asynchronously without blocking startup
        tasks.push(Task::perform(
            async { tokio::task::spawn_blocking(detect_cli_status).await.unwrap_or_default() },
            Message::CliStatusLoaded,
        ));

        // Open Dashboard immediately unless launched with `--minimized`
        if !start_minimized || capture_dir.is_some() {
            tasks.push(app.spawn_dashboard_window());
        }

        // Background auto-update check (delayed 8s so startup is instant)
        if app.store.auto_check_updates && capture_dir.is_none() {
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

        if capture_dir.is_some() {
            tasks.push(Task::perform(
                async {
                    tokio::time::sleep(Duration::from_millis(900)).await;
                },
                |()| Message::CapturePreviewTick,
            ));
        }

        (app, Task::batch(tasks))
    }

    pub fn effective_perf(&self) -> &'static str {
        resolve_effective_performance_mode(&self.store.performance_mode, &self.hw_profile)
    }

    pub fn is_lite(&self) -> bool {
        self.effective_perf() == "lite"
    }

    pub fn is_dark(&self) -> bool {
        self.store.ui_theme != "light"
    }

    pub fn accent_id(&self) -> AccentId {
        AccentId::from_str_name(&self.store.ui_accent)
    }

    pub fn palette(&self) -> PaletteTokens {
        PaletteTokens::build(self.is_dark(), self.accent_id(), self.is_lite())
    }

    pub fn renderer_restart_needed(&self) -> bool {
        self.is_lite() != self.launch_renderer_is_lite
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

    fn set_toast(&mut self, tone: ToastTone, msg: impl Into<String>) {
        self.toast = Some((tone, msg.into()));
    }

    fn sync_hud_prefs(&self) {
        self.shared.set_hud_visual_prefs(
            self.is_lite(),
            !self.is_dark(),
            accent_name_to_id(&self.store.ui_accent),
        );
    }

    fn persist_store(&mut self) {
        if let Err(e) = self.store.save() {
            self.set_toast(ToastTone::Err, e);
        }
    }

    fn sync_engine_and_save(&mut self) {
        let eng = self.store.active_profile().engine.clone();
        self.shared.update_engine_config(eng);
        self.persist_store();
    }

    fn sync_platform_and_save(&mut self) {
        let plat = self.store.active_profile().platform.clone();
        self.shared.update_platform_settings(plat);
        self.persist_store();
    }

    fn sync_snippets_and_save(&mut self) {
        let snips = self.store.active_profile().snippets.clone();
        self.shared.set_snippets(snips);
        self.persist_store();
    }

    fn sync_telemetry_flag(&self) {
        // Only emit per-keystroke AST events when Dashboard is open on the Control tab!
        let active = self.dashboard_id.is_some() && self.active_tab == NavTab::Control;
        self.shared.set_telemetry_active(active);
    }

    fn spawn_dashboard_window(&mut self) -> Task<Message> {
        if let Some(id) = self.dashboard_id {
            self.sync_telemetry_flag();
            return Task::batch([window::minimize(id, false), window::gain_focus(id)]);
        }

        let icon = window::icon::from_file_data(APP_ICON_PNG, None).ok();
        let settings = window::Settings {
            size: Size::new(840.0, 580.0),
            min_size: Some(Size::new(780.0, 520.0)),
            position: window::Position::Centered,
            resizable: true,
            decorations: false,
            transparent: false,
            visible: true,
            level: window::Level::Normal,
            icon,
            exit_on_close_request: false,
            platform_specific: window::settings::PlatformSpecific {
                drag_and_drop: false,
                skip_taskbar: false,
                undecorated_shadow: true,
                corner_preference: window::settings::platform::CornerPreference::Round,
            },
            ..window::Settings::default()
        };

        let (id, open_task) = window::open(settings);
        self.windows.insert(id, WindowKind::Dashboard);
        self.dashboard_id = Some(id);
        self.sync_telemetry_flag();
        open_task.map(Message::WindowOpened)
    }

    fn spawn_ai_bar_window(&mut self) -> Task<Message> {
        // Capture current foreground selection BEFORE stealing focus!
        let mut target_hwnd = self.shared.current_fg_hwnd();
        let captured = capture_inline_selection();
        if captured.target_hwnd != 0 {
            target_hwnd = captured.target_hwnd;
        }
        let selected_text = captured.selected_text.trim().to_string();
        let has_selection = !selected_text.is_empty();

        self.ai_bar_target_hwnd = target_hwnd;
        self.ai_bar_has_selection = has_selection;
        if has_selection {
            self.ai_bar_source_text = selected_text;
        } else {
            self.ai_bar_source_text.clear();
        }
        self.ai_bar_custom_prompt.clear();
        self.ai_bar_busy = false;
        self.ai_bar_result = None;
        self.ai_bar_elapsed_ms = None;
        self.ai_bar_error = None;
        self.ai_bar_web_handoff = None;

        if let Some(id) = self.ai_bar_id {
            let pos_task = Self::position_ai_bar_near_caret(id);
            return Task::batch([pos_task, window::gain_focus(id)]);
        }

        let settings = window::Settings {
            size: Size::new(600.0, 440.0),
            min_size: Some(Size::new(520.0, 380.0)),
            position: window::Position::Centered,
            resizable: false,
            decorations: false,
            transparent: false,
            visible: true,
            level: window::Level::AlwaysOnTop,
            icon: window::icon::from_file_data(APP_ICON_PNG, None).ok(),
            exit_on_close_request: false,
            platform_specific: window::settings::PlatformSpecific {
                drag_and_drop: false,
                skip_taskbar: true,
                undecorated_shadow: true,
                corner_preference: window::settings::platform::CornerPreference::Round,
            },
            ..window::Settings::default()
        };

        let (id, open_task) = window::open(settings);
        self.windows.insert(id, WindowKind::AiBar);
        self.ai_bar_id = Some(id);
        open_task.map(Message::WindowOpened)
    }

    fn apply_dwm_style(&self, id: window::Id) -> Task<Message> {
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

    fn apply_dwm_style_all(&self) -> Task<Message> {
        let tasks: Vec<Task<Message>> = self
            .windows
            .keys()
            .copied()
            .map(|id| self.apply_dwm_style(id))
            .collect();
        Task::batch(tasks)
    }

    fn position_ai_bar_near_caret(id: window::Id) -> Task<Message> {
        let anchor = query_caret_or_cursor_point();
        let dpi = get_monitor_dpi_at_point(anchor.0, anchor.1);
        let scale = (dpi as f32 / 96.0).max(1.0);
        let phys_w = (600.0 * scale).round() as i32;
        let phys_h = (440.0 * scale).round() as i32;
        let (x, y) = clamp_hud_to_monitor_sized(anchor.0, anchor.1 + 18, phys_w, phys_h);

        window::run(id, move |w| {
            use iced::window::raw_window_handle::RawWindowHandle;
            if let Ok(handle) = w.window_handle()
                && let RawWindowHandle::Win32(win32) = handle.as_raw()
            {
                set_window_position_physical(win32.hwnd.get(), x, y);
            }
        })
        .map(|()| Message::NoOp)
    }

    fn queue_app_icons_load(&mut self) -> Task<Message> {
        let mut tasks = Vec::new();
        for app in &self.recent_apps {
            let key = app.exe_name.to_ascii_lowercase();
            if app.exe_path.is_empty()
                || self.app_icons.contains_key(&key)
                || self.icon_loading.contains(&key)
            {
                continue;
            }
            self.icon_loading.insert(key.clone());
            let path = app.exe_path.clone();
            tasks.push(Task::perform(
                async move {
                    let bytes = tokio::task::spawn_blocking(move || {
                        get_app_icon_data_url(&path).and_then(|url| decode_data_url_png(&url))
                    })
                    .await
                    .ok()
                    .flatten();
                    (key, bytes)
                },
                |(k, b)| Message::AppIconLoaded(k, b),
            ));
        }
        Task::batch(tasks)
    }

    fn shutdown_platform_service(&self) {
        if let Ok(mut guard) = self.service.lock()
            && let Some(mut svc) = guard.take()
        {
            svc.shutdown();
        }
        if let Ok(mut guard) = self.single_instance.lock() {
            let _ = guard.take();
        }
    }

    /* ========================================================================
       Iced Program Hooks: title / theme / subscription / update / view
       ======================================================================== */

    pub fn title(&self, id: window::Id) -> String {
        match self.windows.get(&id) {
            Some(WindowKind::AiBar) => "MinKey AI Command Bar".to_string(),
            _ => format!("MinKey v{}", env!("CARGO_PKG_VERSION")),
        }
    }

    pub fn theme(&self, _id: window::Id) -> Theme {
        self.palette().iced_theme()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let platform_sub = Subscription::run(platform_event_stream);
        let close_sub = window::close_requests().map(Message::WindowCloseRequested);
        let key_sub = iced::event::listen_with(|ev, status, win_id| {
            if let iced::Event::Keyboard(kev) = ev {
                let consumed = status == iced::event::Status::Captured;
                Some(Message::KeyboardShortcut(win_id, kev, consumed))
            } else {
                None
            }
        });

        let update_timer = if self.store.auto_check_updates && self.capture_preview_dir.is_none() {
            iced::time::every(Duration::from_secs(12 * 3600))
                .map(|_| Message::CheckUpdatesNow(false))
        } else {
            Subscription::none()
        };

        Subscription::batch([platform_sub, close_sub, key_sub, update_timer])
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::NoOp => Task::none(),

            /* ---------------- Window Lifecycle ---------------- */
            Message::WindowOpened(id) => {
                let mut tasks = vec![self.apply_dwm_style(id)];
                if matches!(self.windows.get(&id), Some(WindowKind::AiBar)) {
                    tasks.push(Self::position_ai_bar_near_caret(id));
                    tasks.push(window::gain_focus(id));
                }
                Task::batch(tasks)
            }
            Message::WindowCloseRequested(id) => match self.windows.get(&id).copied() {
                Some(WindowKind::Dashboard) => self.close_dashboard_window(),
                Some(WindowKind::AiBar) => self.close_ai_bar_window(),
                None => window::close(id),
            },
            Message::DragWindow(id) => window::drag(id),
            Message::MinimizeWindow(id) => window::minimize(id, true),
            Message::ToggleMaximizeWindow(id) => window::toggle_maximize(id),
            Message::CloseDashboardToTray => self.close_dashboard_window(),
            Message::QuitApp => {
                self.shutdown_platform_service();
                iced::exit()
            }

            /* ---------------- Keyboard Shortcuts ---------------- */
            Message::KeyboardShortcut(win_id, kev, consumed) => {
                if let keyboard::Event::KeyPressed {
                    key, modifiers, ..
                } = kev
                {
                    let is_ctrl = modifiers.control();
                    if is_ctrl
                        && matches!(key.as_ref(), keyboard::Key::Character("k" | "K"))
                        && self.dashboard_id == Some(win_id)
                    {
                        self.command_palette_open = !self.command_palette_open;
                        self.command_query.clear();
                        return Task::none();
                    }
                    if matches!(key, keyboard::Key::Named(keyboard::key::Named::Escape)) {
                        if self.ai_bar_id == Some(win_id) {
                            return self.close_ai_bar_window();
                        }
                        if self.command_palette_open || self.update_modal_open {
                            self.command_palette_open = false;
                            self.update_modal_open = false;
                            return Task::none();
                        }
                    }
                    if !consumed && self.ai_bar_id == Some(win_id) && !self.ai_bar_busy {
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
                self.sync_telemetry_flag();
                if tab == NavTab::Apps {
                    self.recent_apps = self.shared.recent_apps();
                    return self.queue_app_icons_load();
                }
                if tab == NavTab::System {
                    self.autostart = query_auto_start_status();
                }
                Task::none()
            }
            Message::SelectSystemSubTab(sub) => {
                self.system_sub_tab = sub;
                if sub == SystemSubTab::WindowsUpdates {
                    self.autostart = query_auto_start_status();
                }
                Task::none()
            }
            Message::ToggleCommandPalette => {
                self.command_palette_open = !self.command_palette_open;
                self.command_query.clear();
                Task::none()
            }
            Message::CommandQueryChanged(q) => {
                self.command_query = q;
                Task::none()
            }
            Message::CloseOverlays => {
                self.command_palette_open = false;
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

            /* ---------------- Core IME Controls ---------------- */
            Message::ToggleVietnamese => {
                let next = !self.engine().vietnamese_enabled;
                self.store.active_profile_mut().engine.vietnamese_enabled = next;
                self.sync_engine_and_save();
                Task::none()
            }
            Message::SetInputMethod(method) => {
                self.store.active_profile_mut().engine.input_method = method;
                self.sync_engine_and_save();
                Task::none()
            }
            Message::SetCharset(CharsetOpt(cs)) => {
                self.store.active_profile_mut().engine.charset = cs;
                self.sync_engine_and_save();
                Task::none()
            }
            Message::ToggleToneStyle => {
                let next = match self.engine().tone_style {
                    ToneStyle::Modern => ToneStyle::Traditional,
                    ToneStyle::Traditional => ToneStyle::Modern,
                };
                self.store.active_profile_mut().engine.tone_style = next;
                self.sync_engine_and_save();
                Task::none()
            }
            Message::SetToneStyle(style) => {
                self.store.active_profile_mut().engine.tone_style = style;
                self.sync_engine_and_save();
                Task::none()
            }
            Message::SetFreeToneMarking(v) => {
                self.store.active_profile_mut().engine.free_tone_marking = v;
                self.sync_engine_and_save();
                Task::none()
            }
            Message::SetSpellcheck(v) => {
                self.store.active_profile_mut().engine.spellcheck_enabled = v;
                self.sync_engine_and_save();
                Task::none()
            }
            Message::SetSmartEnglish(v) => {
                self.store.active_profile_mut().engine.smart_english_restore = v;
                self.sync_engine_and_save();
                Task::none()
            }
            Message::SetAllowForeignConsonants(v) => {
                self.store
                    .active_profile_mut()
                    .engine
                    .allow_foreign_consonants = v;
                self.sync_engine_and_save();
                Task::none()
            }
            Message::SetQuickStartConsonants(v) => {
                self.store
                    .active_profile_mut()
                    .engine
                    .quick_start_consonants = v;
                self.sync_engine_and_save();
                Task::none()
            }
            Message::SetQuickEndConsonants(v) => {
                self.store
                    .active_profile_mut()
                    .engine
                    .quick_end_consonants = v;
                self.sync_engine_and_save();
                Task::none()
            }
            Message::SetTelexBracketVowels(v) => {
                self.store
                    .active_profile_mut()
                    .engine
                    .telex_bracket_vowels = v;
                self.sync_engine_and_save();
                Task::none()
            }
            Message::SetSnippetsEnabled(v) => {
                self.store.active_profile_mut().engine.snippets_enabled = v;
                self.sync_engine_and_save();
                Task::none()
            }
            Message::SetSnippetsInEnglish(v) => {
                self.store
                    .active_profile_mut()
                    .engine
                    .snippets_in_english_mode = v;
                self.sync_engine_and_save();
                Task::none()
            }
            Message::UpdateCustomKey(field, raw) => {
                if let Some(ch) = raw.chars().last().filter(|c| c.is_ascii_graphic()) {
                    let km = &mut self.store.active_profile_mut().engine.custom_keymap;
                    let c = ch.to_ascii_lowercase();
                    match field {
                        CustomKeyField::ToneSac => km.tone_sac = c,
                        CustomKeyField::ToneHuyen => km.tone_huyen = c,
                        CustomKeyField::ToneHoi => km.tone_hoi = c,
                        CustomKeyField::ToneNga => km.tone_nga = c,
                        CustomKeyField::ToneNang => km.tone_nang = c,
                        CustomKeyField::RemoveTone => km.remove_tone = c,
                        CustomKeyField::CircumflexA => km.circumflex_a = c,
                        CustomKeyField::CircumflexE => km.circumflex_e = c,
                        CustomKeyField::CircumflexO => km.circumflex_o = c,
                        CustomKeyField::BreveA => km.breve_a = c,
                        CustomKeyField::HornOu => km.horn_ou = c,
                        CustomKeyField::StrokeD => km.stroke_d = c,
                    }
                    self.sync_engine_and_save();
                }
                Task::none()
            }
            Message::ResetCustomKeymap => {
                self.store.active_profile_mut().engine.custom_keymap = CustomKeymap::default();
                self.sync_engine_and_save();
                self.set_toast(ToastTone::Ok, "Đã khôi phục bảng phím tuỳ chỉnh mặc định.");
                Task::none()
            }

            /* ---------------- Platform Controls ---------------- */
            Message::SetInjectionMode(mode) => {
                self.store.active_profile_mut().platform.injection_mode = mode;
                self.sync_platform_and_save();
                Task::none()
            }
            Message::SetSmartPerApp(v) => {
                self.store
                    .active_profile_mut()
                    .platform
                    .smart_per_app_enabled = v;
                self.sync_platform_and_save();
                Task::none()
            }
            Message::SetShowFloatingHud(v) => {
                self.store.active_profile_mut().platform.show_floating_hud = v;
                self.sync_platform_and_save();
                Task::none()
            }
            Message::SetGameBypass(v) => {
                self.store
                    .active_profile_mut()
                    .platform
                    .game_fullscreen_bypass = v;
                self.sync_platform_and_save();
                Task::none()
            }
            Message::SetCtrlShiftToggle(v) => {
                self.store.active_profile_mut().platform.ctrl_shift_toggle = v;
                self.sync_platform_and_save();
                Task::none()
            }
            Message::SetAltZToggle(v) => {
                self.store.active_profile_mut().platform.alt_z_toggle = v;
                self.sync_platform_and_save();
                Task::none()
            }
            Message::ReinstallHook => {
                if let Ok(guard) = self.service.lock()
                    && let Some(svc) = guard.as_ref()
                {
                    svc.reinstall_hook();
                }
                recheck_foreground_app(&self.shared);
                self.set_toast(ToastTone::Ok, "Đã làm mới bàn phím Hook thành công.");
                Task::none()
            }
            Message::PreviewFloatingHud => {
                let vi = self.engine().vietnamese_enabled;
                self.shared.emit(PlatformEvent::ModeChanged {
                    vietnamese_enabled: vi,
                    app_exe: "minkey-preview".to_string(),
                    hud_point: None,
                });
                self.set_toast(ToastTone::Info, "Đã hiển thị nhãn Floating HUD gần con trỏ.");
                Task::none()
            }

            /* ---------------- Live Sandbox ---------------- */
            Message::SandboxTextChanged(val) => {
                self.sandbox_text = val;
                Task::none()
            }
            Message::SandboxInsertSample(sample) => {
                self.sandbox_text = sample;
                Task::none()
            }
            Message::SandboxClear => {
                self.sandbox_text.clear();
                self.live_word.clear();
                self.live_breakdown = None;
                self.shared.reset_word_buffer();
                Task::none()
            }

            /* ---------------- Apps Tab ---------------- */
            Message::AppFilterChanged(f) => {
                self.app_filter = f;
                Task::none()
            }
            Message::NewAppExeChanged(s) => {
                self.new_app_exe = s;
                Task::none()
            }
            Message::NewAppRuleChanged(rule) => {
                self.new_app_rule = rule;
                Task::none()
            }
            Message::AddPerAppRule => {
                let mut exe = self.new_app_exe.trim().to_ascii_lowercase();
                if exe.is_empty() {
                    self.set_toast(ToastTone::Warn, "Hãy nhập tên tệp .exe (ví dụ: code.exe).");
                    return Task::none();
                }
                if !exe.ends_with(".exe") {
                    exe.push_str(".exe");
                }
                self.store
                    .active_profile_mut()
                    .platform
                    .per_app_rules
                    .insert(exe.clone(), self.new_app_rule.0);
                self.new_app_exe.clear();
                self.sync_platform_and_save();
                self.set_toast(ToastTone::Ok, format!("Đã lưu quy tắc cho {exe}."));
                Task::none()
            }
            Message::SetPerAppRule(exe, AppRuleOpt(rule)) => {
                let key = exe.trim().to_ascii_lowercase();
                if rule == AppInputRule::RememberLast {
                    self.store
                        .active_profile_mut()
                        .platform
                        .per_app_rules
                        .remove(&key);
                } else {
                    self.store
                        .active_profile_mut()
                        .platform
                        .per_app_rules
                        .insert(key, rule);
                }
                self.sync_platform_and_save();
                Task::none()
            }
            Message::RemovePerAppRule(exe) => {
                let key = exe.trim().to_ascii_lowercase();
                self.store
                    .active_profile_mut()
                    .platform
                    .per_app_rules
                    .remove(&key);
                self.sync_platform_and_save();
                Task::none()
            }
            Message::AppIconLoaded(key, bytes) => {
                self.icon_loading.remove(&key);
                if let Some(raw) = bytes {
                    self.app_icons
                        .insert(key, iced_image::Handle::from_bytes(raw));
                }
                Task::none()
            }

            /* ---------------- Snippets Tab ---------------- */
            Message::SnippetSearchChanged(s) => {
                self.snippet_search = s;
                Task::none()
            }
            Message::SnippetTriggerChanged(s) => {
                self.snippet_trigger = s;
                Task::none()
            }
            Message::SnippetExpansionChanged(s) => {
                self.snippet_expansion = s;
                Task::none()
            }
            Message::SnippetCategoryChanged(s) => {
                self.snippet_category = s;
                Task::none()
            }
            Message::SnippetCaseSensitiveChanged(v) => {
                self.snippet_case_sensitive = v;
                Task::none()
            }
            Message::SnippetAppendVar(var) => {
                self.snippet_expansion.push_str(var);
                Task::none()
            }
            Message::SnippetSave => {
                let trigger = self.snippet_trigger.trim().to_string();
                let expansion = self.snippet_expansion.clone();
                if trigger.is_empty() || expansion.trim().is_empty() {
                    self.set_toast(ToastTone::Warn, "Cần nhập cả từ viết tắt và nội dung thay thế.");
                    return Task::none();
                }
                let category = if self.snippet_category.trim().is_empty() {
                    "Tuỳ chỉnh".to_string()
                } else {
                    self.snippet_category.trim().to_string()
                };
                let mut tmp = SnippetStore::new();
                tmp.set_entries(self.store.active_profile().snippets.clone());
                if let Some(old) = self.snippet_editing_trigger.take()
                    && old != trigger
                {
                    tmp.remove(&old);
                }
                tmp.upsert(SnippetEntry {
                    trigger: trigger.clone(),
                    expansion,
                    category,
                    enabled: true,
                    case_sensitive: self.snippet_case_sensitive,
                });
                self.store.active_profile_mut().snippets = tmp.entries().to_vec();
                self.snippet_trigger.clear();
                self.snippet_expansion.clear();
                self.snippet_category.clear();
                self.snippet_case_sensitive = false;
                self.sync_snippets_and_save();
                self.set_toast(ToastTone::Ok, format!("Đã lưu gõ tắt \"{trigger}\"."));
                Task::none()
            }
            Message::SnippetCancelEdit => {
                self.snippet_editing_trigger = None;
                self.snippet_trigger.clear();
                self.snippet_expansion.clear();
                self.snippet_category.clear();
                self.snippet_case_sensitive = false;
                Task::none()
            }
            Message::SnippetStartEdit(trigger) => {
                if let Some(entry) = self
                    .store
                    .active_profile()
                    .snippets
                    .iter()
                    .find(|e| e.trigger == trigger)
                    .cloned()
                {
                    self.snippet_editing_trigger = Some(entry.trigger.clone());
                    self.snippet_trigger = entry.trigger;
                    self.snippet_expansion = entry.expansion;
                    self.snippet_category = entry.category;
                    self.snippet_case_sensitive = entry.case_sensitive;
                }
                Task::none()
            }
            Message::SnippetToggleEnabled(trigger, enabled) => {
                if let Some(e) = self
                    .store
                    .active_profile_mut()
                    .snippets
                    .iter_mut()
                    .find(|s| s.trigger == trigger)
                {
                    e.enabled = enabled;
                }
                self.sync_snippets_and_save();
                Task::none()
            }
            Message::SnippetDelete(trigger) => {
                self.store
                    .active_profile_mut()
                    .snippets
                    .retain(|s| s.trigger != trigger);
                self.sync_snippets_and_save();
                self.set_toast(ToastTone::Info, format!("Đã xoá gõ tắt \"{trigger}\"."));
                Task::none()
            }
            Message::SnippetTogglePastePanel => {
                self.snippet_paste_open = !self.snippet_paste_open;
                Task::none()
            }
            Message::SnippetPasteTextChanged(s) => {
                self.snippet_paste_text = s;
                Task::none()
            }
            Message::SnippetImportPasted => {
                let raw = self.snippet_paste_text.clone();
                if raw.trim().is_empty() {
                    return Task::none();
                }
                let mut tmp = SnippetStore::new();
                tmp.set_entries(self.store.active_profile().snippets.clone());
                let count = tmp.import_unikey_format(&raw);
                self.store.active_profile_mut().snippets = tmp.entries().to_vec();
                self.snippet_paste_text.clear();
                self.snippet_paste_open = false;
                self.sync_snippets_and_save();
                self.set_toast(ToastTone::Ok, format!("Đã nhập {count} mục gõ tắt UniKey."));
                Task::none()
            }
            Message::SnippetImportFileRequested => Task::perform(
                async {
                    let handle = rfd::AsyncFileDialog::new()
                        .set_title("Nhập tệp gõ tắt UniKey / EVKey")
                        .add_filter("UniKey Macro", &["txt"])
                        .pick_file()
                        .await;
                    let Some(file) = handle else {
                        return Err(String::new());
                    };
                    let bytes = file.read().await;
                    String::from_utf8(bytes)
                        .map_err(|_| "Tệp không phải định dạng UTF-8 hợp lệ.".to_string())
                },
                Message::SnippetImportFileLoaded,
            ),
            Message::SnippetImportFileLoaded(res) => {
                match res {
                    Ok(content) => {
                        let mut tmp = SnippetStore::new();
                        tmp.set_entries(self.store.active_profile().snippets.clone());
                        let count = tmp.import_unikey_format(&content);
                        self.store.active_profile_mut().snippets = tmp.entries().to_vec();
                        self.sync_snippets_and_save();
                        self.set_toast(ToastTone::Ok, format!("Đã nhập {count} mục từ tệp UniKey."));
                    }
                    Err(e) if !e.is_empty() => self.set_toast(ToastTone::Err, e),
                    Err(_) => {}
                }
                Task::none()
            }
            Message::SnippetExportFileRequested => {
                let mut tmp = SnippetStore::new();
                tmp.set_entries(self.store.active_profile().snippets.clone());
                let exported = tmp.export_unikey_format();
                Task::perform(
                    async move {
                        let handle = rfd::AsyncFileDialog::new()
                            .set_title("Xuất tệp gõ tắt chuẩn UniKey")
                            .set_file_name("minkey_snippets.txt")
                            .add_filter("UniKey Macro", &["txt"])
                            .save_file()
                            .await;
                        let Some(file) = handle else {
                            return Err(String::new());
                        };
                        file.write(exported.as_bytes())
                            .await
                            .map_err(|e| format!("Lỗi ghi tệp: {e}"))?;
                        Ok("Đã xuất danh sách gõ tắt chuẩn UniKey thành công.".to_string())
                    },
                    Message::SnippetExportCompleted,
                )
            }
            Message::SnippetExportCompleted(res) => {
                match res {
                    Ok(msg) => self.set_toast(ToastTone::Ok, msg),
                    Err(e) if !e.is_empty() => self.set_toast(ToastTone::Err, e),
                    Err(_) => {}
                }
                Task::none()
            }

            /* ---------------- AI Settings & Floating AI Bar ---------------- */
            Message::SetAiEnabled(v) => {
                self.store.active_profile_mut().ai.enabled = v;
                self.shared.set_ai_hotkey_enabled(v);
                self.persist_store();
                Task::none()
            }
            Message::SetAiProvider(provider) => {
                let default_model = default_model_for_provider(&provider);
                let default_ep = default_endpoint_for_provider(&provider);
                let has_key = has_api_key(&provider);
                let ai = &mut self.store.active_profile_mut().ai;
                ai.provider = provider;
                ai.model = default_model.to_string();
                ai.endpoint_url = default_ep.to_string();
                ai.has_api_key = has_key;
                self.ai_api_key_input.clear();
                self.ai_test_feedback = None;
                self.persist_store();
                Task::none()
            }
            Message::SetAiModel(m) => {
                self.store.active_profile_mut().ai.model = m;
                self.persist_store();
                Task::none()
            }
            Message::SetAiEndpoint(ep) => {
                self.store.active_profile_mut().ai.endpoint_url = ep;
                self.persist_store();
                Task::none()
            }
            Message::AiApiKeyInputChanged(k) => {
                self.ai_api_key_input = k;
                Task::none()
            }
            Message::SaveAiApiKey => {
                let provider = self.active_profile().ai.provider.clone();
                let secret = self.ai_api_key_input.trim().to_string();
                if secret.is_empty() {
                    self.set_toast(ToastTone::Warn, "Vui lòng nhập API Key trước khi lưu.");
                    return Task::none();
                }
                match save_api_key(&provider, &secret) {
                    Ok(()) => {
                        self.store.active_profile_mut().ai.has_api_key = true;
                        self.ai_api_key_input.clear();
                        self.persist_store();
                        self.set_toast(
                            ToastTone::Ok,
                            "Đã mã hoá và lưu API Key vào Windows Credential Manager.",
                        );
                    }
                    Err(e) => self.set_toast(ToastTone::Err, e.to_string()),
                }
                Task::none()
            }
            Message::DeleteAiApiKey => {
                let provider = self.active_profile().ai.provider.clone();
                let _ = delete_api_key(&provider);
                self.store.active_profile_mut().ai.has_api_key = false;
                self.persist_store();
                self.set_toast(ToastTone::Info, "Đã xoá API Key khỏi Windows Vault.");
                Task::none()
            }
            Message::TestAiConnection => {
                let ai = self.active_profile().ai.clone();
                if matches!(ai.provider.as_str(), "openai" | "ollama")
                    && let Err(e) = validate_ai_endpoint_url(&ai.endpoint_url, true)
                {
                    self.ai_test_feedback = Some((false, e.to_string()));
                    return Task::none();
                }
                self.ai_testing = true;
                self.ai_test_feedback = None;
                let runtime_cfg = AiRuntimeConfig {
                    provider: ai.provider,
                    model: ai.model,
                    endpoint_url: ai.endpoint_url,
                };
                Task::perform(
                    async move {
                        test_provider_connection(&runtime_cfg)
                            .await
                            .map(|r| format!("Kết nối thành công ({} ms) · {}", r.elapsed_ms, r.model))
                            .map_err(|e| e.to_string())
                    },
                    Message::AiTestConnectionFinished,
                )
            }
            Message::AiTestConnectionFinished(res) => {
                self.ai_testing = false;
                match res {
                    Ok(msg) => self.ai_test_feedback = Some((true, msg)),
                    Err(e) => self.ai_test_feedback = Some((false, e)),
                }
                Task::none()
            }
            Message::RefreshCliStatus => Task::perform(
                async { tokio::task::spawn_blocking(detect_cli_status).await.unwrap_or_default() },
                Message::CliStatusLoaded,
            ),
            Message::CliStatusLoaded(status) => {
                self.cli_status = status;
                Task::none()
            }
            Message::LaunchCliLogin(provider) => {
                match launch_cli_login_terminal(&provider) {
                    Ok(()) => self.set_toast(
                        ToastTone::Ok,
                        "Đã mở cửa sổ Terminal để đăng nhập CLI OAuth.",
                    ),
                    Err(e) => self.set_toast(ToastTone::Err, e),
                }
                Task::none()
            }
            Message::OpenAiBar => self.spawn_ai_bar_window(),
            Message::CloseAiBar => self.close_ai_bar_window(),
            Message::AiBarSourceChanged(s) => {
                self.ai_bar_source_text = s;
                Task::none()
            }
            Message::AiBarCustomPromptChanged(s) => {
                self.ai_bar_custom_prompt = s;
                Task::none()
            }
            Message::AiBarRunCustom => {
                let instr = self.ai_bar_custom_prompt.trim().to_string();
                if instr.is_empty() {
                    return Task::none();
                }
                self.run_ai_bar_action(AiQuickAction::Custom { instruction: instr })
            }
            Message::AiBarRunAction(action) => self.run_ai_bar_action(action),
            Message::AiBarActionFinished(res) => {
                self.ai_bar_busy = false;
                match res {
                    Ok((text_out, ms)) => {
                        self.ai_bar_result = Some(text_out);
                        self.ai_bar_elapsed_ms = Some(ms);
                        self.ai_bar_error = None;
                    }
                    Err(e) => {
                        self.ai_bar_error = Some(e);
                    }
                }
                Task::none()
            }
            Message::AiBarCommitResult => {
                if let Some(output) = self.ai_bar_result.clone() {
                    let target = self.ai_bar_target_hwnd;
                    let close_task = self.close_ai_bar_window();
                    if target != 0 {
                        std::thread::spawn(move || {
                            std::thread::sleep(Duration::from_millis(60));
                            commit_inline_replacement(target, &output);
                        });
                    } else {
                        let _ = write_clipboard_text(&output);
                    }
                    return close_task;
                }
                Task::none()
            }
            Message::AiBarCopyResult => {
                if let Some(output) = &self.ai_bar_result {
                    let _ = write_clipboard_text(output);
                    self.set_toast(ToastTone::Ok, "Đã sao chép kết quả AI vào Clipboard.");
                }
                Task::none()
            }
            Message::AiBarCommitClipboardWeb => {
                let clip = read_clipboard_text().unwrap_or_default();
                if clip.trim().is_empty() {
                    self.ai_bar_error = Some(
                        "Clipboard đang trống — hãy nhấn Copy câu trả lời trên trình duyệt trước."
                            .to_string(),
                    );
                    return Task::none();
                }
                let target = self.ai_bar_target_hwnd;
                let close_task = self.close_ai_bar_window();
                if target != 0 {
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(60));
                        commit_inline_replacement(target, &clip);
                    });
                }
                close_task
            }

            /* ---------------- Theme, Accent, Performance ---------------- */
            Message::SetTheme(theme) => {
                self.store.ui_theme = normalize_ui_theme(&theme);
                self.sync_hud_prefs();
                self.persist_store();
                self.apply_dwm_style_all()
            }
            Message::ToggleTheme => {
                let next = if self.is_dark() { "light" } else { "dark" };
                self.update(Message::SetTheme(next.to_string()))
            }
            Message::SetAccent(acc) => {
                self.store.ui_accent = normalize_ui_accent(acc.as_str());
                self.sync_hud_prefs();
                self.persist_store();
                Task::none()
            }
            Message::SetPerformanceMode(mode) => {
                self.store.performance_mode = normalize_performance_mode(&mode);
                self.sync_hud_prefs();
                self.persist_store();
                self.apply_dwm_style_all()
            }
            Message::CyclePerformanceMode => {
                let next = match self.store.performance_mode.as_str() {
                    "auto" => "lite",
                    "lite" => "quality",
                    _ => "auto",
                };
                self.update(Message::SetPerformanceMode(next.to_string()))
            }
            Message::RelaunchForRenderer => {
                if let Ok(exe) = std::env::current_exe() {
                    self.shutdown_platform_service();
                    let _ = std::process::Command::new(exe)
                        .args(["--relaunch", "--no-elevate"])
                        .spawn();
                    return iced::exit();
                }
                Task::none()
            }

            /* ---------------- Charset Converter ---------------- */
            Message::ConvSourceChanged(cs) => {
                self.conv_source = cs;
                Task::none()
            }
            Message::ConvTargetChanged(cs) => {
                self.conv_target = cs;
                Task::none()
            }
            Message::ConvSwapCharsets => {
                std::mem::swap(&mut self.conv_source, &mut self.conv_target);
                Task::none()
            }
            Message::ConvCaseChanged(c) => {
                self.conv_case = c;
                Task::none()
            }
            Message::ConvStripChanged(v) => {
                self.conv_strip_diacritics = v;
                Task::none()
            }
            Message::ConvInputChanged(s) => {
                self.conv_input = s;
                Task::none()
            }
            Message::ConvRun => {
                self.conv_output = convert_text(
                    &self.conv_input,
                    self.conv_source.0,
                    self.conv_target.0,
                    self.conv_strip_diacritics,
                    self.conv_case.0,
                );
                Task::none()
            }
            Message::ConvPasteAndRun => {
                let clip = read_clipboard_text().unwrap_or_default();
                self.conv_input = clip;
                self.conv_output = convert_text(
                    &self.conv_input,
                    self.conv_source.0,
                    self.conv_target.0,
                    self.conv_strip_diacritics,
                    self.conv_case.0,
                );
                if !self.conv_output.is_empty() {
                    let _ = write_clipboard_text(&self.conv_output);
                    self.set_toast(ToastTone::Ok, "Đã chuyển mã Clipboard và sao chép lại kết quả.");
                }
                Task::none()
            }
            Message::ConvCopyOutput => {
                if !self.conv_output.is_empty() {
                    let _ = write_clipboard_text(&self.conv_output);
                    self.set_toast(ToastTone::Ok, "Đã sao chép kết quả chuyển mã.");
                }
                Task::none()
            }
            Message::ConvClear => {
                self.conv_input.clear();
                self.conv_output.clear();
                Task::none()
            }

            /* ---------------- Profiles ---------------- */
            Message::SwitchProfile(id) => {
                if self.store.profiles.iter().any(|p| p.id == id) {
                    self.store.active_profile_id = id;
                    let prof = self.store.active_profile().clone();
                    self.shared.update_engine_config(prof.engine);
                    self.shared.update_platform_settings(prof.platform);
                    self.shared.set_snippets(prof.snippets);
                    self.shared.set_ai_hotkey_enabled(prof.ai.enabled);
                    let has_key = has_api_key(&prof.ai.provider);
                    self.store.active_profile_mut().ai.has_api_key = has_key;
                    self.persist_store();
                    self.set_toast(ToastTone::Ok, format!("Đã chuyển sang hồ sơ \"{}\".", prof.name));
                }
                Task::none()
            }
            Message::NewProfileNameChanged(n) => {
                self.new_profile_name = n;
                Task::none()
            }
            Message::CreateProfile => {
                let name = self.new_profile_name.trim().to_string();
                if name.is_empty() {
                    self.set_toast(ToastTone::Warn, "Hãy nhập tên hồ sơ mới.");
                    return Task::none();
                }
                let id = format!("profile_{}", chrono::Local::now().timestamp_millis());
                let mut cloned = self.store.active_profile().clone();
                cloned.id = id.clone();
                cloned.name = name.clone();
                self.store.profiles.push(cloned);
                self.store.active_profile_id = id;
                self.new_profile_name.clear();
                self.persist_store();
                self.set_toast(ToastTone::Ok, format!("Đã tạo hồ sơ \"{name}\"."));
                Task::none()
            }
            Message::DeleteProfile(id) => {
                if self.store.profiles.len() <= 1 {
                    self.set_toast(ToastTone::Warn, "Phải giữ lại ít nhất 1 hồ sơ.");
                    return Task::none();
                }
                self.store.profiles.retain(|p| p.id != id);
                if self.store.active_profile_id == id {
                    let first_id = self.store.profiles[0].id.clone();
                    return self.update(Message::SwitchProfile(first_id));
                }
                self.persist_store();
                Task::none()
            }
            Message::ExportProfileRequested => {
                let json = serde_json::to_string_pretty(&self.store).unwrap_or_default();
                Task::perform(
                    async move {
                        let handle = rfd::AsyncFileDialog::new()
                            .set_title("Xuất bản sao lưu cấu hình MinKey")
                            .set_file_name("minkey_backup.minkey.json")
                            .add_filter("MinKey Backup", &["json"])
                            .save_file()
                            .await;
                        let Some(file) = handle else {
                            return Err(String::new());
                        };
                        file.write(json.as_bytes())
                            .await
                            .map_err(|e| format!("Lỗi ghi tệp sao lưu: {e}"))?;
                        Ok("Đã xuất tệp sao lưu hồ sơ MinKey thành công.".to_string())
                    },
                    Message::ExportProfileFinished,
                )
            }
            Message::ExportProfileFinished(res) => {
                match res {
                    Ok(msg) => self.set_toast(ToastTone::Ok, msg),
                    Err(e) if !e.is_empty() => self.set_toast(ToastTone::Err, e),
                    Err(_) => {}
                }
                Task::none()
            }
            Message::ImportProfileRequested => Task::perform(
                async {
                    let handle = rfd::AsyncFileDialog::new()
                        .set_title("Nhập tệp cấu hình MinKey (.minkey.json)")
                        .add_filter("MinKey Backup", &["json"])
                        .pick_file()
                        .await;
                    let Some(file) = handle else {
                        return Err(String::new());
                    };
                    let bytes = file.read().await;
                    String::from_utf8(bytes)
                        .map_err(|_| "Tệp sao lưu không phải UTF-8 hợp lệ.".to_string())
                },
                Message::ImportProfileLoaded,
            ),
            Message::ImportProfileLoaded(res) => {
                match res {
                    Ok(raw) => match serde_json::from_str::<PersistentStore>(&raw) {
                        Ok(mut parsed) if !parsed.profiles.is_empty() => {
                            parsed.ui_theme = normalize_ui_theme(&parsed.ui_theme);
                            parsed.ui_accent = normalize_ui_accent(&parsed.ui_accent);
                            parsed.performance_mode =
                                normalize_performance_mode(&parsed.performance_mode);
                            if !parsed
                                .profiles
                                .iter()
                                .any(|p| p.id == parsed.active_profile_id)
                            {
                                parsed.active_profile_id = parsed.profiles[0].id.clone();
                            }
                            self.store = parsed;
                            let active = self.store.active_profile().clone();
                            self.shared.update_engine_config(active.engine);
                            self.shared.update_platform_settings(active.platform);
                            self.shared.set_snippets(active.snippets);
                            self.shared.set_ai_hotkey_enabled(active.ai.enabled);
                            self.sync_hud_prefs();
                            self.persist_store();
                            self.set_toast(ToastTone::Ok, "Đã khôi phục cấu hình MinKey thành công.");
                            return self.apply_dwm_style_all();
                        }
                        _ => self.set_toast(
                            ToastTone::Err,
                            "Tệp JSON không đúng định dạng cấu hình MinKey.",
                        ),
                    },
                    Err(e) if !e.is_empty() => self.set_toast(ToastTone::Err, e),
                    Err(_) => {}
                }
                Task::none()
            }

            /* ---------------- Windows & Updates ---------------- */
            Message::ToggleAutoStart(enabled) => {
                let elev = self.store.auto_elevate_admin;
                let min = self.store.start_minimized_to_tray;
                match set_auto_start_configured(enabled, elev, min) {
                    Ok(status) => {
                        self.autostart = status;
                        self.set_toast(
                            ToastTone::Ok,
                            if enabled {
                                "Đã bật tự khởi động cùng Windows."
                            } else {
                                "Đã tắt tự khởi động cùng Windows."
                            },
                        );
                    }
                    Err(e) => self.set_toast(ToastTone::Err, e),
                }
                Task::none()
            }
            Message::SetStartMinimized(v) => {
                self.store.start_minimized_to_tray = v;
                self.persist_store();
                if self.autostart.enabled
                    && let Ok(status) =
                        set_auto_start_configured(true, self.store.auto_elevate_admin, v)
                {
                    self.autostart = status;
                }
                Task::none()
            }
            Message::SetAutoElevate(v) => {
                self.store.auto_elevate_admin = v;
                self.persist_store();
                if self.autostart.enabled {
                    match set_auto_start_configured(true, v, self.store.start_minimized_to_tray) {
                        Ok(status) => self.autostart = status,
                        Err(e) => self.set_toast(ToastTone::Warn, e),
                    }
                }
                Task::none()
            }
            Message::SyncAutoStartNow => {
                match set_auto_start_configured(
                    true,
                    self.store.auto_elevate_admin,
                    self.store.start_minimized_to_tray,
                ) {
                    Ok(status) => {
                        self.autostart = status;
                        self.set_toast(ToastTone::Ok, "Đã đồng bộ tác vụ khởi động Windows.");
                    }
                    Err(e) => self.set_toast(ToastTone::Err, e),
                }
                Task::none()
            }
            Message::RelaunchAsAdmin => {
                self.shutdown_platform_service();
                match request_relaunch_as_admin() {
                    Ok(()) => iced::exit(),
                    Err(e) => {
                        self.set_toast(ToastTone::Err, e);
                        Task::none()
                    }
                }
            }
            Message::SetAutoCheckUpdates(v) => {
                self.store.auto_check_updates = v;
                self.persist_store();
                Task::none()
            }
            Message::CheckUpdatesNow(manual) => {
                if self.checking_update {
                    return Task::none();
                }
                self.checking_update = true;
                if manual {
                    self.update_status_msg = Some("Đang kiểm tra GitHub Releases...".to_string());
                }
                let skipped = self.store.skipped_update_version.clone();
                Task::perform(
                    async move { check_for_updates(skipped, manual).await },
                    move |result| Message::UpdateCheckFinished { manual, result },
                )
            }
            Message::UpdateCheckFinished { manual, result } => {
                self.checking_update = false;
                match result {
                    Ok(Some(info)) => {
                        let summary = extract_short_summary(&info.release_notes);
                        self.shared.emit(PlatformEvent::UpdateAvailableNotification {
                            version: info.latest_version.clone(),
                            summary,
                            silent: manual,
                        });
                        self.available_update = Some(info.clone());
                        self.update_status_msg =
                            Some(format!("Có bản cập nhật mới v{}!", info.latest_version));
                        if manual {
                            self.update_modal_open = true;
                        }
                    }
                    Ok(None) => {
                        if manual {
                            self.update_status_msg = Some(format!(
                                "Bạn đang dùng phiên bản mới nhất (v{}).",
                                env!("CARGO_PKG_VERSION")
                            ));
                            self.set_toast(ToastTone::Ok, "MinKey đã là phiên bản mới nhất.");
                        }
                    }
                    Err(e) => {
                        if manual {
                            self.update_status_msg = Some(e.clone());
                            self.set_toast(ToastTone::Err, e);
                        }
                    }
                }
                Task::none()
            }
            Message::SkipUpdateVersion => {
                if let Some(info) = self.available_update.take() {
                    self.store.skipped_update_version = Some(info.latest_version);
                    self.persist_store();
                    self.shared.emit(PlatformEvent::UpdateNotificationCleared);
                }
                self.update_modal_open = false;
                Task::none()
            }
            Message::StartUpdateInstall => {
                let Some(info) = self.available_update.clone() else {
                    return Task::none();
                };
                if self.update_installing {
                    return Task::none();
                }
                self.update_installing = true;
                self.update_error = None;
                self.update_progress = Some(UpdateProgress {
                    stage: "downloading".to_string(),
                    downloaded_bytes: 0,
                    total_bytes: None,
                    percent: 0.0,
                    message: Some("Đang chuẩn bị tải gói cập nhật...".to_string()),
                });
                let service_arc = Arc::clone(&self.service);
                let mutex_arc = Arc::clone(&self.single_instance);
                Task::run(
                    iced::stream::channel(32, async move |mut sender| {
                        let mut progress_sender = sender.clone();
                        let res = download_and_verify_update(&info, |prog| {
                            let _ = progress_sender.try_send(Message::UpdateDownloadProgress(prog));
                        })
                        .await;
                        match res {
                            Ok(staged) => {
                                let _ = sender
                                    .send(Message::UpdateDownloadProgress(UpdateProgress {
                                        stage: "installing".to_string(),
                                        downloaded_bytes: 0,
                                        total_bytes: None,
                                        percent: 100.0,
                                        message: Some(
                                            "Chữ ký Ed25519 hợp lệ! Đang khởi chạy cập nhật..."
                                                .to_string(),
                                        ),
                                    }))
                                    .await;
                                // Shut down keyboard hook, tray & single-instance mutex BEFORE spawning installer/swap!
                                if let Ok(mut guard) = service_arc.lock()
                                    && let Some(mut svc) = guard.take()
                                {
                                    svc.shutdown();
                                }
                                if let Ok(mut guard) = mutex_arc.lock() {
                                    let _ = guard.take();
                                }
                                match launch_staged_update(staged) {
                                    Ok(()) => {
                                        let _ = sender.send(Message::QuitApp).await;
                                    }
                                    Err(e) => {
                                        let _ = sender.send(Message::UpdateInstallFailed(e)).await;
                                    }
                                }
                            }
                            Err(e) => {
                                let _ = sender.send(Message::UpdateInstallFailed(e)).await;
                            }
                        }
                    }),
                    |m| m,
                )
            }
            Message::UpdateDownloadProgress(prog) => {
                self.update_progress = Some(prog);
                Task::none()
            }
            Message::UpdateInstallFailed(e) => {
                self.update_installing = false;
                self.update_error = Some(e);
                Task::none()
            }
            Message::OpenExternalUrl(url) => {
                let _ = open_url_unelevated(&url);
                Task::none()
            }

            /* ---------------- Background Platform Events ---------------- */
            Message::PlatformEventReceived(ev) => match ev {
                PlatformEvent::ModeChanged {
                    vietnamese_enabled, ..
                } => {
                    self.store.active_profile_mut().engine.vietnamese_enabled = vietnamese_enabled;
                    Task::none()
                }
                PlatformEvent::TrayConfigUpdated { engine, platform } => {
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
                        return self.spawn_ai_bar_window();
                    }
                    Task::none()
                }
                PlatformEvent::RequestOpenDashboard => self.spawn_dashboard_window(),
                PlatformEvent::RequestOpenUpdateDialog => {
                    self.update_modal_open = self.available_update.is_some();
                    self.spawn_dashboard_window()
                }
                PlatformEvent::RequestReinstallHook => self.update(Message::ReinstallHook),
                PlatformEvent::HookRecovered {
                    reinstall_count, ..
                } => {
                    self.set_toast(
                        ToastTone::Info,
                        format!("Watchdog đã tự khôi phục Hook (lần #{reinstall_count})."),
                    );
                    Task::none()
                }
                PlatformEvent::RequestQuit => self.update(Message::QuitApp),
                _ => Task::none(),
            },

            /* ---------------- Optional Automated Preview Capture ---------------- */
            Message::CapturePreviewTick => {
                let Some(dash_id) = self.dashboard_id else {
                    return Task::none();
                };
                match self.capture_step {
                    0 => {
                        self.store.ui_theme = "dark".to_string();
                        self.store.ui_accent = "sapphire".to_string();
                        self.active_tab = NavTab::Control;
                        self.live_word = "tiếng".to_string();
                        self.live_breakdown = Some(SyllableBreakdown {
                            initial: "t".to_string(),
                            medial: String::new(),
                            nucleus: "iê".to_string(),
                            coda: "ng".to_string(),
                            tone: minkey_core::Tone::Sac,
                        });
                        self.sandbox_text = "Gõ tiếng Việt mượt mà — Native Rust".to_string();
                        self.last_latency_us = 18;
                        self.capture_step = 1;
                        Task::batch([
                            self.apply_dwm_style(dash_id),
                            Task::perform(
                                async { tokio::time::sleep(Duration::from_millis(350)).await },
                                |()| Message::CapturePreviewTick,
                            ),
                        ])
                    }
                    1 => {
                        self.capture_step = 2;
                        window::screenshot(dash_id).map(|s| {
                            Message::CapturePreviewSaved("native_bento_dark.png".to_string(), s)
                        })
                    }
                    2 => {
                        self.store.ui_theme = "light".to_string();
                        self.active_tab = NavTab::Control;
                        self.capture_step = 3;
                        Task::batch([
                            self.apply_dwm_style(dash_id),
                            Task::perform(
                                async { tokio::time::sleep(Duration::from_millis(350)).await },
                                |()| Message::CapturePreviewTick,
                            ),
                        ])
                    }
                    3 => {
                        self.capture_step = 4;
                        window::screenshot(dash_id).map(|s| {
                            Message::CapturePreviewSaved("native_bento_light.png".to_string(), s)
                        })
                    }
                    4 => {
                        self.store.ui_theme = "dark".to_string();
                        self.active_tab = NavTab::System;
                        self.system_sub_tab = SystemSubTab::PerformanceTheme;
                        self.capture_step = 5;
                        Task::batch([
                            self.apply_dwm_style(dash_id),
                            Task::perform(
                                async { tokio::time::sleep(Duration::from_millis(350)).await },
                                |()| Message::CapturePreviewTick,
                            ),
                        ])
                    }
                    5 => {
                        self.capture_step = 6;
                        window::screenshot(dash_id).map(|s| {
                            Message::CapturePreviewSaved("native_system_dark.png".to_string(), s)
                        })
                    }
                    _ => self.update(Message::QuitApp),
                }
            }
            Message::CapturePreviewSaved(filename, shot) => {
                if let Some(dir) = &self.capture_preview_dir {
                    let _ = std::fs::create_dir_all(dir);
                    let path = dir.join(&filename);
                    let _ = save_rgba_screenshot_png(&path, &shot);
                }
                Task::perform(
                    async { tokio::time::sleep(Duration::from_millis(200)).await },
                    |()| Message::CapturePreviewTick,
                )
            }
        }
    }

    fn close_dashboard_window(&mut self) -> Task<Message> {
        self.command_palette_open = false;
        self.update_modal_open = false;
        if let Some(id) = self.dashboard_id.take() {
            self.windows.remove(&id);
            self.sync_telemetry_flag();
            return window::close(id);
        }
        Task::none()
    }

    fn close_ai_bar_window(&mut self) -> Task<Message> {
        let target = self.ai_bar_target_hwnd;
        self.ai_bar_target_hwnd = 0;
        if let Some(id) = self.ai_bar_id.take() {
            self.windows.remove(&id);
            if target != 0 {
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(30));
                    refocus_window(target);
                });
            }
            return window::close(id);
        }
        Task::none()
    }

    fn run_ai_bar_action(&mut self, action: AiQuickAction) -> Task<Message> {
        let ai = self.active_profile().ai.clone();
        let source = self.ai_bar_source_text.clone();
        let is_custom = matches!(action, AiQuickAction::Custom { .. });
        if source.trim().is_empty() && !is_custom {
            self.ai_bar_error = Some(
                "Hãy bôi đen văn bản trước khi nhấn Ctrl+Shift+Space hoặc nhập nội dung vào ô trên."
                    .to_string(),
            );
            return Task::none();
        }

        // Web Companion mode: zero WebView — copy prompt & open system browser!
        if matches!(ai.provider.as_str(), "gemini_web" | "chatgpt_web") {
            let prompt = build_web_companion_prompt(&action, &source);
            let _ = write_clipboard_text(&prompt);
            let url = build_web_companion_url(&ai.provider, &prompt);
            match open_url_unelevated(&url) {
                Ok(()) => {
                    let label = if ai.provider == "chatgpt_web" {
                        "ChatGPT Web"
                    } else {
                        "Gemini Web"
                    };
                    self.ai_bar_web_handoff = Some(label.to_string());
                    self.ai_bar_result = None;
                    self.ai_bar_error = None;
                }
                Err(e) => {
                    self.ai_bar_error = Some(format!("Không thể mở trình duyệt mặc định: {e}"));
                }
            }
            return Task::none();
        }

        // Headless CLI or API/Ollama execution
        self.ai_bar_busy = true;
        self.ai_bar_result = None;
        self.ai_bar_error = None;
        self.ai_bar_web_handoff = None;

        let runtime_cfg = AiRuntimeConfig {
            provider: ai.provider,
            model: ai.model,
            endpoint_url: ai.endpoint_url,
        };
        Task::perform(
            async move {
                run_inline_action(&runtime_cfg, &action, &source)
                    .await
                    .map(|r| (r.output_text, r.elapsed_ms))
                    .map_err(|e| e.to_string())
            },
            Message::AiBarActionFinished,
        )
    }

    /* ========================================================================
       Main View Router (Multi-Window: Dashboard + Floating AI Bar)
       ======================================================================== */

    pub fn view(&self, id: window::Id) -> Element<'_, Message> {
        let p = self.palette();
        match self.windows.get(&id).copied() {
            Some(WindowKind::AiBar) => views::ai_bar_view::view(self, id, p),
            _ => self.view_dashboard(id, p),
        }
    }

    fn view_dashboard(&self, id: window::Id, p: PaletteTokens) -> Element<'_, Message> {
        // 1. Frameless Top Bento Chrome with centered Top Pill Navigation Dock
        let perf_icon = if self.is_lite() {
            IconKind::Feather
        } else {
            IconKind::Sparkles
        };
        let perf_label = match self.store.performance_mode.as_str() {
            "lite" => "Siêu nhẹ",
            "quality" => "Đẹp",
            _ => {
                if self.is_lite() {
                    "Tự động · Nhẹ"
                } else {
                    "Tự động"
                }
            }
        };

        let mut brand_row = row![
            brand_emblem(p, 24.0),
            text("MinKey")
                .size(14.5)
                .font(semibold_font())
                .color(p.text_primary),
            text(format!("v{}", env!("CARGO_PKG_VERSION")))
                .size(11.0)
                .color(p.text_muted),
        ]
        .spacing(7)
        .align_y(Alignment::Center);

        if let Some(upd) = &self.available_update {
            brand_row = brand_row.push(
                button(status_pill(p, PillTone::Ok, format!("↑ v{}", upd.latest_version)))
                    .padding(0)
                    .on_press(Message::OpenUpdateModal)
                    .style(ghost_button_style(p, 999.0)),
            );
        }

        let nav_dock = top_pill_dock(p, &NavTab::DOCK_ITEMS, self.active_tab, Message::SelectTab);

        let perf_btn = button(
            row![
                icon(
                    perf_icon,
                    13.0,
                    if self.is_lite() {
                        p.ok
                    } else {
                        p.accent_text
                    },
                ),
                text(perf_label).size(11.5).color(p.text_secondary),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([5, 9]))
        .on_press(Message::CyclePerformanceMode)
        .style(ghost_button_style(p, 8.0));

        let cmd_btn = button(icon(IconKind::Search, 14.0, p.text_secondary))
            .padding(Padding::from([6, 7]))
            .on_press(Message::ToggleCommandPalette)
            .style(ghost_button_style(p, 7.0));

        let theme_btn = button(icon(
            if self.is_dark() {
                IconKind::Sun
            } else {
                IconKind::Moon
            },
            14.5,
            p.text_secondary,
        ))
        .padding(Padding::from([6, 7]))
        .on_press(Message::ToggleTheme)
        .style(ghost_button_style(p, 7.0));

        let min_btn = button(icon(IconKind::Minimize, 13.0, p.text_secondary))
            .padding(Padding::from([6, 8]))
            .on_press(Message::MinimizeWindow(id))
            .style(ghost_button_style(p, 7.0));

        let max_btn = button(icon(IconKind::Maximize, 12.5, p.text_secondary))
            .padding(Padding::from([6, 8]))
            .on_press(Message::ToggleMaximizeWindow(id))
            .style(ghost_button_style(p, 7.0));

        let close_btn = button(icon(IconKind::Close, 13.5, p.text_secondary))
            .padding(Padding::from([6, 8]))
            .on_press(Message::CloseDashboardToTray)
            .style(close_window_button_style(p));

        let drag_brand = mouse_area(container(brand_row).padding(Padding::from([4, 6])))
            .on_press(Message::DragWindow(id));

        let drag_spacer_left = mouse_area(space::horizontal()).on_press(Message::DragWindow(id));
        let drag_spacer_right = mouse_area(space::horizontal()).on_press(Message::DragWindow(id));

        let topbar = container(
            row![
                drag_brand,
                drag_spacer_left,
                nav_dock,
                drag_spacer_right,
                perf_btn,
                cmd_btn,
                theme_btn,
                min_btn,
                max_btn,
                close_btn,
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fixed(52.0))
        .padding(Padding::from([0, 12]))
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.bg_topbar)),
            border: Border {
                color: p.border_subtle,
                width: 0.0,
                radius: 0.0.into(),
            },
            ..container::Style::default()
        });

        let top_divider = container(space::horizontal())
            .width(Length::Fill)
            .height(Length::Fixed(1.0))
            .style(move |_| container::Style {
                background: Some(Background::Color(p.border_subtle)),
                ..container::Style::default()
            });

        // 2. Main Tab Page Content
        let page: Element<'_, Message> = match self.active_tab {
            NavTab::Control => views::control_view::view(self, p),
            NavTab::Engine => views::engine_view::view(self, p),
            NavTab::Apps => views::apps_view::view(self, p),
            NavTab::Snippets => views::snippets_view::view(self, p),
            NavTab::Ai => views::ai_view::view(self, p),
            NavTab::System => views::system_view::view(self, p),
        };

        // 3. Subtle Bottom Status Strip (Profile · Renderer · Admin · Toast)
        let renderer_tag = if self.launch_renderer_is_lite {
            "tiny-skia CPU"
        } else {
            "wgpu GPU"
        };
        let mut footer_row = row![
            text(format!("Hồ sơ: {}", self.active_profile().name))
                .size(11.0)
                .color(p.text_muted),
            text("·").size(11.0).color(p.text_muted),
            text(renderer_tag).size(11.0).color(p.text_muted),
            text("·").size(11.0).color(p.text_muted),
            text(if self.is_admin {
                "Admin"
            } else {
                "Standard"
            })
            .size(11.0)
            .color(if self.is_admin { p.ok } else { p.text_muted }),
            space::horizontal(),
        ]
        .spacing(7)
        .align_y(Alignment::Center);

        if let Some((tone, msg)) = &self.toast {
            let color = match tone {
                ToastTone::Ok => p.ok,
                ToastTone::Warn => p.warn,
                ToastTone::Err => p.err,
                ToastTone::Info => p.accent_text,
            };
            footer_row = footer_row.push(
                button(text(msg.as_str()).size(11.5).color(color))
                    .padding(Padding::from([2, 6]))
                    .on_press(Message::DismissToast)
                    .style(ghost_button_style(p, 6.0)),
            );
        } else {
            footer_row = footer_row.push(
                text("Ctrl+K lệnh nhanh · Ctrl+Shift+Space AI")
                    .size(11.0)
                    .color(p.text_muted),
            );
        }

        let footer = container(footer_row)
            .width(Length::Fill)
            .height(Length::Fixed(28.0))
            .padding(Padding::from([0, 16]))
            .align_y(Alignment::Center)
            .style(move |_| container::Style {
                background: Some(Background::Color(p.bg_topbar)),
                ..container::Style::default()
            });

        let bottom_divider = container(space::horizontal())
            .width(Length::Fill)
            .height(Length::Fixed(1.0))
            .style(move |_| container::Style {
                background: Some(Background::Color(p.border_subtle)),
                ..container::Style::default()
            });

        let base = container(column![
            topbar,
            top_divider,
            container(page)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(Padding::from([12, 16])),
            bottom_divider,
            footer,
        ])
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.bg_window)),
            text_color: Some(p.text_primary),
            border: Border {
                color: p.border_subtle,
                width: 1.0,
                radius: 0.0.into(),
            },
            ..container::Style::default()
        });

        let mut layers = stack![base].width(Length::Fill).height(Length::Fill);

        if self.command_palette_open {
            layers = layers.push(views::overlays::command_palette_modal(self, p));
        } else if self.update_modal_open {
            layers = layers.push(views::overlays::update_modal(self, p));
        }

        layers.into()
    }
}

/* ============================================================================
   Background Platform Event Stream & Utilities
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
            if sender.send(Message::PlatformEventReceived(ev)).await.is_err() {
                break;
            }
        }
    })
}

async fn futures_pending_forever() {
    std::future::pending::<()>().await;
}

pub fn default_model_for_provider(provider: &str) -> &'static str {
    match provider {
        "gemini" => "gemini-2.5-flash",
        "openai" => "gpt-4o-mini",
        "ollama" => "qwen2.5:7b",
        _ => "default",
    }
}

pub fn default_endpoint_for_provider(provider: &str) -> &'static str {
    match provider {
        "openai" => "https://api.openai.com/v1/chat/completions",
        "ollama" => "http://localhost:11434",
        _ => "",
    }
}

pub fn provider_display_name(provider: &str) -> &'static str {
    match provider {
        "gemini_web" => "Gemini Web",
        "chatgpt_web" => "ChatGPT Web",
        "gemini_cli" => "Gemini / Agy CLI",
        "codex_cli" => "Codex CLI",
        "gemini" => "Gemini API",
        "openai" => "OpenAI API",
        "ollama" => "Local Ollama",
        _ => "Gemini Web",
    }
}

fn decode_data_url_png(url: &str) -> Option<Vec<u8>> {
    let b64 = url.strip_prefix("data:image/png;base64,")?;
    let clean: Vec<u8> = b64.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if !clean.len().is_multiple_of(4) {
        return None;
    }
    let val = |b: u8| -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    for chunk in clean.as_chunks::<4>().0 {
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        out.push((a << 2) | (b >> 4));
        if chunk[2] != b'=' {
            let c = val(chunk[2])?;
            out.push((b << 4) | (c >> 2));
            if chunk[3] != b'=' {
                let d = val(chunk[3])?;
                out.push((c << 6) | d);
            }
        }
    }
    Some(out)
}

fn save_rgba_screenshot_png(
    path: &std::path::Path,
    shot: &iced::window::Screenshot,
) -> Result<(), String> {
    // Minimal uncompressed PNG encoder (zero extra crate deps!) using zlib stored blocks + CRC32.
    let w = shot.size.width;
    let h = shot.size.height;
    let rgba = &shot.rgba;
    let stride = (w as usize) * 4;
    if rgba.len() < stride * (h as usize) {
        return Err("Screenshot buffer too small".to_string());
    }

    let mut raw = Vec::with_capacity((stride + 1) * (h as usize));
    for y in 0..h as usize {
        raw.push(0u8); // filter type 0 (None)
        raw.extend_from_slice(&rgba[y * stride..(y + 1) * stride]);
    }

    let mut zlib = Vec::with_capacity(raw.len() + 64);
    zlib.push(0x78);
    zlib.push(0x01);
    let mut pos = 0;
    while pos < raw.len() {
        let remaining = raw.len() - pos;
        let block_len = remaining.min(65535);
        let is_final = if pos + block_len >= raw.len() { 1u8 } else { 0u8 };
        zlib.push(is_final);
        let len_u16 = block_len as u16;
        zlib.extend_from_slice(&len_u16.to_le_bytes());
        zlib.extend_from_slice(&(!len_u16).to_le_bytes());
        zlib.extend_from_slice(&raw[pos..pos + block_len]);
        pos += block_len;
    }
    let adler = adler32(&raw);
    zlib.extend_from_slice(&adler.to_be_bytes());

    let mut png = Vec::with_capacity(zlib.len() + 64);
    png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA
    write_png_chunk(&mut png, b"IHDR", &ihdr);
    write_png_chunk(&mut png, b"IDAT", &zlib);
    write_png_chunk(&mut png, b"IEND", &[]);

    std::fs::write(path, &png).map_err(|e| e.to_string())
}

fn write_png_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(data);
    let mut crc_buf = Vec::with_capacity(4 + data.len());
    crc_buf.extend_from_slice(chunk_type);
    crc_buf.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_buf).to_be_bytes());
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in bytes {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}
