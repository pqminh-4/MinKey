use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use iced::futures::SinkExt;
use iced::keyboard;
use iced::widget::{
    button, column, container, image as iced_image, mouse_area, operation, row, space, stack,
    text_editor,
};
use iced::{
    Alignment, Border, Element, Length, Padding, Point, Size, Subscription, Task, Theme, window,
};
use minkey_ai::{
    AiQuickAction, AiRuntimeConfig, CancelToken, CliLoginStatus,
    build_web_companion_prompt_localized, build_web_companion_url_with_options, delete_api_key,
    detect_cli_status, has_api_key, launch_cli_login_terminal_localized, list_ollama_models,
    run_inline_action_cancellable, run_inline_action_streaming_cancellable, save_api_key,
    test_provider_connection, validate_ai_endpoint_url,
};
use minkey_core::{
    Charset, CustomKeymap, EngineConfig, InputMethod, SnippetEntry, SnippetStore,
    SyllableBreakdown, TextCaseTransform, Tone, ToneStyle, VnLetter, breakdown_syllable,
    convert_rtf_stream, convert_text, detect_charset,
};
use minkey_platform_win::{
    AppInputRule, AutoStartStatus, BackdropStatus, CapturedSelection, CustomHotkey,
    ForegroundAppInfo, HardwareProfile, InjectionMode, PerAppOverride, PlatformEvent,
    PlatformService, PlatformSettings, SharedState, SingleInstanceGuard, TrayProfileSummary,
    TrayQuickAction, accent_name_to_id, apply_native_glass_backdrop, can_use_elevated_auto_start,
    capture_inline_selection, clamp_hud_to_monitor_sized, commit_inline_replacement,
    get_app_icon_rgba, get_monitor_dpi_at_point, is_running_as_admin, open_url_unelevated,
    query_auto_start_status, query_caret_or_cursor_point, query_windows_apps_use_light_theme,
    read_clipboard_rtf, read_clipboard_text, recheck_foreground_app, refocus_window,
    request_relaunch_as_admin, resolve_effective_performance_mode, set_auto_start_configured,
    set_startup_ui_is_vi, set_window_position_physical, write_clipboard_text,
    write_clipboard_text_and_rtf,
};

use crate::config_store::{
    AiPromptPreset, PersistentStore, TypingStats, UserProfile, is_portable_local_config_active,
    normalize_performance_mode, normalize_ui_accent, normalize_ui_language, normalize_ui_theme,
    resolve_is_dark_theme, set_portable_local_config_mode_localized,
};
use crate::diagnostics;
use crate::i18n::{
    action_short_label, app_rule_label, case_transform_label, charset_label,
    format_hotkey_conflicts, input_method_name, nav_tab_label, tr,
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
use crate::widgets::bento::{PillTone, bold_font, status_pill, tip, top_nav_tabs};
use crate::widgets::liquid_orb::{
    ambient_wash_backdrop, brand_emblem, generate_ambient_wash_backdrop,
};

const APP_ICON_PNG: &[u8] = include_bytes!("../../../packaging/icons/32x32.png");
pub const COMMAND_PALETTE_INPUT_ID: &str = "minkey-command-palette-input";
pub const ENGINE_SCROLL_ID: &str = "minkey-engine-scroll";
const MAX_SNIPPET_IMPORT_BYTES: usize = 2 * 1024 * 1024;

/// Runtime bridge passed from `main.rs` into the Iced daemon boot function.
pub struct DaemonBootBridge {
    pub shared: Arc<SharedState>,
    pub service: Arc<Mutex<Option<PlatformService>>>,
    pub single_instance: Arc<Mutex<Option<SingleInstanceGuard>>>,
    pub store: PersistentStore,
    pub hw_profile: HardwareProfile,
    pub launch_renderer_is_lite: bool,
    pub direct_composition_available: bool,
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
    pub fn tabs(is_vi: bool) -> [(NavTab, IconKind, &'static str); 6] {
        [
            (NavTab::Control, IconKind::Sliders, nav_tab_label(NavTab::Control, is_vi)),
            (NavTab::Engine, IconKind::Cpu, nav_tab_label(NavTab::Engine, is_vi)),
            (NavTab::Apps, IconKind::AppsGrid, nav_tab_label(NavTab::Apps, is_vi)),
            (NavTab::Snippets, IconKind::Snippets, nav_tab_label(NavTab::Snippets, is_vi)),
            (NavTab::Ai, IconKind::Sparkles, nav_tab_label(NavTab::Ai, is_vi)),
            (NavTab::System, IconKind::Settings, nav_tab_label(NavTab::System, is_vi)),
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemSubTab {
    PerformanceTheme,
    ConvertProfiles,
    WindowsUpdates,
}

impl SystemSubTab {
    pub fn items(is_vi: bool) -> [(SystemSubTab, &'static str); 3] {
        use crate::i18n::system_sub_tab_label;
        [
            (
                SystemSubTab::PerformanceTheme,
                system_sub_tab_label(SystemSubTab::PerformanceTheme, is_vi),
            ),
            (
                SystemSubTab::ConvertProfiles,
                system_sub_tab_label(SystemSubTab::ConvertProfiles, is_vi),
            ),
            (
                SystemSubTab::WindowsUpdates,
                system_sub_tab_label(SystemSubTab::WindowsUpdates, is_vi),
            ),
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowKind {
    Dashboard,
    AiBar,
}

#[derive(Debug, Clone, Copy, Eq)]
pub struct CharsetOpt {
    pub value: Charset,
    pub is_vi: bool,
}

impl PartialEq for CharsetOpt {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl CharsetOpt {
    pub const fn new(value: Charset, is_vi: bool) -> Self {
        Self { value, is_vi }
    }

    pub fn all(is_vi: bool) -> [CharsetOpt; 5] {
        [
            Self::new(Charset::Unicode, is_vi),
            Self::new(Charset::UnicodeComposite, is_vi),
            Self::new(Charset::VniWindows, is_vi),
            Self::new(Charset::Tcvn3, is_vi),
            Self::new(Charset::Cp1258, is_vi),
        ]
    }
}

impl fmt::Display for CharsetOpt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(charset_label(self.value, self.is_vi))
    }
}

#[derive(Debug, Clone, Copy, Eq)]
pub struct OptionalCharsetOpt {
    pub value: Option<Charset>,
    pub is_vi: bool,
}

impl PartialEq for OptionalCharsetOpt {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl OptionalCharsetOpt {
    pub const fn new(value: Option<Charset>, is_vi: bool) -> Self {
        Self { value, is_vi }
    }

    pub fn all(is_vi: bool) -> [OptionalCharsetOpt; 6] {
        [
            Self::new(None, is_vi),
            Self::new(Some(Charset::Unicode), is_vi),
            Self::new(Some(Charset::UnicodeComposite), is_vi),
            Self::new(Some(Charset::VniWindows), is_vi),
            Self::new(Some(Charset::Tcvn3), is_vi),
            Self::new(Some(Charset::Cp1258), is_vi),
        ]
    }
}

impl fmt::Display for OptionalCharsetOpt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let prefix = tr(self.is_vi, "Mã", "Charset");
        match self.value {
            None => write!(f, "{prefix}: {}", tr(self.is_vi, "Theo hồ sơ", "Profile default")),
            Some(c) => write!(f, "{prefix}: {}", charset_label(c, self.is_vi)),
        }
    }
}

#[derive(Debug, Clone, Copy, Eq)]
pub struct OptionalMethodOpt {
    pub value: Option<InputMethod>,
    pub is_vi: bool,
}

impl PartialEq for OptionalMethodOpt {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl OptionalMethodOpt {
    pub const fn new(value: Option<InputMethod>, is_vi: bool) -> Self {
        Self { value, is_vi }
    }

    pub fn all(is_vi: bool) -> [OptionalMethodOpt; 6] {
        [
            Self::new(None, is_vi),
            Self::new(Some(InputMethod::Telex), is_vi),
            Self::new(Some(InputMethod::SimpleTelex), is_vi),
            Self::new(Some(InputMethod::Vni), is_vi),
            Self::new(Some(InputMethod::Viqr), is_vi),
            Self::new(Some(InputMethod::Custom), is_vi),
        ]
    }
}

impl fmt::Display for OptionalMethodOpt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let prefix = tr(self.is_vi, "Kiểu", "Method");
        match self.value {
            None => write!(f, "{prefix}: {}", tr(self.is_vi, "Theo hồ sơ", "Profile default")),
            Some(m) => write!(f, "{prefix}: {}", input_method_name(m, self.is_vi)),
        }
    }
}

#[derive(Debug, Clone, Copy, Eq)]
pub struct OptionalSnippetsOpt {
    pub value: Option<bool>,
    pub is_vi: bool,
}

impl PartialEq for OptionalSnippetsOpt {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl OptionalSnippetsOpt {
    pub const fn new(value: Option<bool>, is_vi: bool) -> Self {
        Self { value, is_vi }
    }

    pub fn all(is_vi: bool) -> [OptionalSnippetsOpt; 3] {
        [
            Self::new(None, is_vi),
            Self::new(Some(true), is_vi),
            Self::new(Some(false), is_vi),
        ]
    }
}

impl fmt::Display for OptionalSnippetsOpt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.is_vi, self.value) {
            (true, None) => f.write_str("Gõ tắt: Theo hồ sơ"),
            (true, Some(true)) => f.write_str("Gõ tắt: Luôn bật"),
            (true, Some(false)) => f.write_str("Gõ tắt: Tắt riêng app"),
            (false, None) => f.write_str("Snippets: Profile default"),
            (false, Some(true)) => f.write_str("Snippets: Always on"),
            (false, Some(false)) => f.write_str("Snippets: Off for app"),
        }
    }
}

#[derive(Debug, Clone, Copy, Eq)]
pub struct CaseOpt {
    pub value: TextCaseTransform,
    pub is_vi: bool,
}

impl PartialEq for CaseOpt {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl CaseOpt {
    pub const fn new(value: TextCaseTransform, is_vi: bool) -> Self {
        Self { value, is_vi }
    }

    pub fn all(is_vi: bool) -> [CaseOpt; 5] {
        [
            Self::new(TextCaseTransform::Keep, is_vi),
            Self::new(TextCaseTransform::UpperCase, is_vi),
            Self::new(TextCaseTransform::LowerCase, is_vi),
            Self::new(TextCaseTransform::TitleCase, is_vi),
            Self::new(TextCaseTransform::SentenceCase, is_vi),
        ]
    }
}

impl fmt::Display for CaseOpt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(case_transform_label(self.value, self.is_vi))
    }
}

#[derive(Debug, Clone, Copy, Eq)]
pub struct AppRuleOpt {
    pub value: AppInputRule,
    pub is_vi: bool,
}

impl PartialEq for AppRuleOpt {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl AppRuleOpt {
    pub const fn new(value: AppInputRule, is_vi: bool) -> Self {
        Self { value, is_vi }
    }

    pub fn all(is_vi: bool) -> [AppRuleOpt; 4] {
        [
            Self::new(AppInputRule::RememberLast, is_vi),
            Self::new(AppInputRule::ForceVietnamese, is_vi),
            Self::new(AppInputRule::ForceEnglish, is_vi),
            Self::new(AppInputRule::BypassHook, is_vi),
        ]
    }
}

impl fmt::Display for AppRuleOpt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(app_rule_label(self.value, self.is_vi))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyRecordTarget {
    ViToggle,
    AiBar,
    QuickConvert,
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
    pub direct_composition_available: bool,
    /// Shared persistence snapshots used by the `WM_ENDSESSION` synchronous flush handler (`P1-10`).
    pub sync_store_snapshot: Arc<Mutex<PersistentStore>>,
    pub sync_stats_snapshot: Arc<Mutex<TypingStats>>,
    pub is_admin: bool,
    pub is_portable: bool,
    pub portable_local_config: bool,
    pub windows_uses_light: bool,
    pub autostart: AutoStartStatus,
    pub autostart_busy: bool,
    pub cli_status: CliLoginStatus,

    // Multi-window daemon registry
    pub windows: HashMap<window::Id, WindowKind>,
    pub dashboard_id: Option<window::Id>,
    pub dashboard_maximized: bool,
    pub last_titlebar_click: Option<Instant>,
    pub ai_bar_id: Option<window::Id>,

    // Cached 160×104 2-tone diagonal ambient wash backdrop (rebuilt on Theme/Accent/Glass change)
    pub backdrop_handle: iced_image::Handle,
    /// Active native Windows 11 DirectComposition glass status (`AcrylicActive` / `MicaFallback` / `Disabled` / `OpaqueFallback`).
    pub backdrop_status: BackdropStatus,
    /// Active interactive Hotkey Recorder capture slot (`None` when idle).
    pub recording_hotkey: Option<HotkeyRecordTarget>,

    // Navigation & overlays
    pub active_tab: NavTab,
    pub system_sub_tab: SystemSubTab,
    pub command_palette_open: bool,
    pub command_query: String,
    pub command_selected_idx: usize,
    pub update_modal_open: bool,

    // Live Engine & Foreground Telemetry
    pub current_app: ForegroundAppInfo,
    pub recent_apps: Vec<ForegroundAppInfo>,
    pub app_icons: HashMap<String, iced_image::Handle>,
    pub icon_loading: HashSet<String>,
    pub icon_attempted: HashSet<String>,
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
    pub new_app_rule: AppRuleOpt,
    /// Exe names whose per-app override panel was manually expanded even in `RememberLast` mode (`P3-05`).
    pub expanded_override_apps: HashSet<String>,

    // Snippets tab inputs (multi-line `text_editor::Content` — `BUG-05`)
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

    // Charset Converter state (multi-line `text_editor::Content` — `BUG-05`)
    pub conv_source: CharsetOpt,
    pub conv_target: CharsetOpt,
    pub conv_case: CaseOpt,
    pub conv_strip_diacritics: bool,
    pub conv_input_content: text_editor::Content,
    pub conv_output_content: text_editor::Content,
    pub conv_detected_hint: Option<String>,

    // Profiles & Diagnostics state
    pub new_profile_name: String,
    pub profile_confirm_delete: Option<String>,
    pub diagnostics_log_text: String,

    // Updater state
    pub available_update: Option<UpdateInfo>,
    pub checking_update: bool,
    pub update_status_msg: Option<String>,
    pub update_installing: bool,
    pub update_progress: Option<UpdateProgress>,
    pub update_error: Option<String>,

    // Transient feedback toast (floating bottom pill with 4s auto-dismiss — `BUG-19`)
    pub toast: Option<(ToastTone, String)>,
    pub toast_seq: u64,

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
    WindowClosed(window::Id),
    WindowResized(window::Id),
    WindowMaximizedQueried(bool),
    BackdropStatusUpdated(BackdropStatus),
    FileDropped(PathBuf),
    TitlebarPress(window::Id),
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
    CommandPaletteMove(i32),
    CommandPaletteConfirm,
    RunPaletteCommand(Box<Message>),
    CloseOverlays,
    OpenUpdateModal,
    DismissToast,
    AutoDismissToast(u64),

    // Core IME controls
    ToggleVietnamese,
    SetInputMethod(InputMethod),
    SetCharset(CharsetOpt),
    SetToneStyle(ToneStyle),
    SetFreeToneMarking(bool),
    SetSpellcheck(bool),
    SetSmartEnglish(bool),
    SetAllowForeignConsonants(bool),
    SetQuickStartConsonants(bool),
    SetQuickEndConsonants(bool),
    SetTelexBracketVowels(bool),
    SetAutoCapitalize(bool),
    SetSnippetsEnabled(bool),
    SetSnippetsInEnglish(bool),
    UpdateCustomKey(CustomKeyField, String),
    ResetCustomKeymap,
    ResetEngineDefaults,
    UserEnWordInputChanged(String),
    AddUserEnWord,
    RemoveUserEnWord(String),
    UserVnWordInputChanged(String),
    AddUserVnWord,
    RemoveUserVnWord(String),

    // Platform controls
    SetInjectionMode(InjectionMode),
    SetSmartPerApp(bool),
    SetShowFloatingHud(bool),
    SetGameBypass(bool),
    SetCtrlShiftToggle(bool),
    SetAltZToggle(bool),
    SetAltShiftToggle(bool),
    SetEscRestore(bool),
    SetSoundFeedback(bool),
    StartHotkeyRecord(HotkeyRecordTarget),
    CancelHotkeyRecord,
    ClearCustomHotkey(HotkeyRecordTarget),
    ResetCustomHotkey(HotkeyRecordTarget),
    HotkeyRecordEvent(
        window::Id,
        keyboard::Key,
        keyboard::key::Physical,
        keyboard::Modifiers,
    ),
    ReinstallHook,
    PreviewFloatingHud,

    // Live Sandbox & Stats
    SandboxTextChanged(String),
    SandboxClear,
    SandboxInsertSample(&'static str),
    ResetTypingStats,

    // Apps tab
    AppFilterChanged(String),
    NewAppExeChanged(String),
    NewAppRuleChanged(AppRuleOpt),
    PickAppExeRequested,
    AppExePicked(Option<String>),
    AddPerAppRule,
    SetPerAppRule(String, AppRuleOpt),
    SetPerAppCharset(String, OptionalCharsetOpt),
    SetPerAppMethod(String, OptionalMethodOpt),
    SetPerAppSnippets(String, OptionalSnippetsOpt),
    RemovePerAppRule(String),
    ToggleAppOverridePanel(String),
    AppIconLoaded(String, Option<(u32, u32, Vec<u8>)>),

    // Snippets tab
    SnippetSearchChanged(String),
    SnippetCategoryFilterChanged(Option<String>),
    SnippetTriggerChanged(String),
    SnippetExpansionAction(text_editor::Action),
    SnippetCategoryChanged(String),
    SnippetCaseSensitiveChanged(bool),
    SnippetAppendVar(&'static str),
    SnippetSave,
    SnippetCancelEdit,
    SnippetStartEdit(String),
    SnippetToggleEnabled(String, bool),
    SnippetDelete(String),
    SnippetResetDefaults,
    SnippetTogglePastePanel,
    SnippetPasteAction(text_editor::Action),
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
    SetChatGptWebUrlPrefill(bool),
    AiDebouncedSave(u64),
    AiApiKeyInputChanged(String),
    SaveAiApiKey,
    DeleteAiApiKey,
    TestAiConnection,
    AiTestConnectionFinished(Result<String, String>),
    RefreshOllamaModels,
    OllamaModelsLoaded(Result<Vec<String>, String>),
    SelectOllamaModel(String),
    AiPresetNameChanged(String),
    AiPresetInstrChanged(String),
    AddAiPreset,
    DeleteAiPreset(String),
    RefreshCliStatus,
    CliStatusLoaded(CliLoginStatus),
    LaunchCliLogin(String),
    OpenAiBar,
    AiBarCapturedAndOpen(CapturedSelection),
    CloseAiBar,
    AiBarSourceAction(text_editor::Action),
    AiBarResultAction(text_editor::Action),
    AiBarCustomPromptChanged(String),
    AiBarRunAction(AiQuickAction),
    AiBarRunCustom,
    AiBarStreamDelta(u64, String),
    AiBarStreamFinished(u64, Result<(String, u64), String>),
    AiBarCancel,
    AiBarRetry,
    AiBarClearResult,
    AiBarRestoreHistory(usize),
    AiBarCommitResult,
    AiBarCommitFinished { ok: bool, fallback_text: String },
    AiBarCopyResult,
    AiBarClearCopiedBadge,
    AiBarCommitClipboardWeb,

    // Theme, Language, Accent, Performance
    SetTheme(String),
    ToggleTheme,
    SetLanguage(String),
    ToggleLanguage,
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
    ConvInputAction(text_editor::Action),
    ConvOutputAction(text_editor::Action),
    ConvAutoDetect,
    ConvRun,
    ConvPasteAndRun,
    QuickConvertClipboardNow,
    SetPreserveRtfClipboard(bool),
    ConvCopyOutput,
    ConvClear,

    // Profiles
    SwitchProfile(String),
    NewProfileNameChanged(String),
    CreateProfile,
    RequestDeleteProfile(String),
    CancelDeleteProfile,
    DeleteProfile(String),
    ExportProfileRequested,
    ExportProfileFinished(Result<String, String>),
    ImportProfileRequested,
    ImportProfileLoaded(Result<String, String>),

    // Windows, Portable Config, Diagnostics & Updates
    AutoStartStatusLoaded(AutoStartStatus),
    AutoStartApplyFinished {
        ok_msg: String,
        result: Result<AutoStartStatus, String>,
    },
    ToggleAutoStart(bool),
    SetStartMinimized(bool),
    SetAutoElevate(bool),
    SyncAutoStartNow,
    RelaunchAsAdmin,
    TogglePortableLocalConfig(bool),
    RefreshDiagnosticLogs,
    ClearDiagnosticLogs,
    ExportDiagnosticReport,
    DiagnosticReportExported(Result<String, String>),
    SetAutoCheckUpdates(bool),
    CheckUpdatesNow(bool),
    UpdateCheckFinished {
        manual: bool,
        result: Result<Option<UpdateInfo>, String>,
    },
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

        // `winit::EventLoop::new()` overwrites process-wide `RegisterRawInputDevices` during `iced::daemon`
        // startup; immediately reclaim Keyboard (`0x01/0x06`, `RIDEV_INPUTSINK`) for our hook eviction watchdog!
        if let Ok(guard) = bridge.service.lock()
            && let Some(svc) = guard.as_ref()
        {
            svc.reclaim_keyboard_watchdog();
        }

        let mut store = bridge.store;
        // Refresh Vault API key presence for active profile
        let active_provider = store.active_profile().ai.provider.clone();
        store.active_profile_mut().ai.has_api_key = has_api_key(&active_provider);

        let is_admin = is_running_as_admin();
        let is_portable = is_portable_runtime();
        let portable_local_config = is_portable_local_config_active();
        let windows_uses_light = query_windows_apps_use_light_theme();
        let autostart = query_auto_start_status();
        let recent_apps = bridge.shared.recent_apps();
        let bypass_reason = bridge.shared.bypass_reason();
        let last_latency_us = bridge.shared.last_latency_us();
        let start_minimized = bridge.start_minimized;
        let capture_dir = bridge.capture_preview_dir;
        let initial_dark = resolve_is_dark_theme(&store.ui_theme, windows_uses_light);
        let initial_is_vi = store.ui_language != "en";
        let can_direct_glass = !bridge.launch_renderer_is_lite
            && bridge.direct_composition_available
            && bridge.hw_profile.windows_transparency_enabled
            && !bridge.hw_profile.is_remote_desktop
            && capture_dir.is_none();
        let initial_backdrop_status = if can_direct_glass {
            BackdropStatus::AcrylicActive
        } else if bridge.launch_renderer_is_lite {
            BackdropStatus::Disabled
        } else {
            BackdropStatus::OpaqueFallback
        };
        let initial_backdrop = generate_ambient_wash_backdrop(
            initial_dark,
            AccentId::from_str_name(&store.ui_accent),
            can_direct_glass,
        );

        let sync_store_snapshot = Arc::new(Mutex::new(store.clone()));
        let sync_stats_snapshot = Arc::new(Mutex::new(store.typing_stats.clone()));
        if capture_dir.is_none() {
            let store_arc = Arc::clone(&sync_store_snapshot);
            let stats_arc = Arc::clone(&sync_stats_snapshot);
            bridge.shared.set_sync_flush_handler(move || {
                if let Ok(mut snap) = store_arc.lock() {
                    if let Ok(stats) = stats_arc.lock() {
                        snap.typing_stats = stats.clone();
                    }
                    let _ = snap.save();
                }
            });
        }

        let mut app = Self {
            shared: bridge.shared,
            service: bridge.service,
            single_instance: bridge.single_instance,
            store,
            hw_profile: bridge.hw_profile,
            launch_renderer_is_lite: bridge.launch_renderer_is_lite,
            direct_composition_available: bridge.direct_composition_available,
            sync_store_snapshot,
            sync_stats_snapshot,
            is_admin,
            is_portable,
            portable_local_config,
            windows_uses_light,
            autostart,
            autostart_busy: false,
            cli_status: CliLoginStatus::default(),
            windows: HashMap::new(),
            dashboard_id: None,
            dashboard_maximized: false,
            last_titlebar_click: None,
            ai_bar_id: None,
            backdrop_handle: initial_backdrop,
            backdrop_status: initial_backdrop_status,
            recording_hotkey: None,
            active_tab: NavTab::Control,
            system_sub_tab: SystemSubTab::PerformanceTheme,
            command_palette_open: false,
            command_query: String::new(),
            command_selected_idx: 0,
            update_modal_open: false,
            current_app: ForegroundAppInfo::default(),
            recent_apps,
            app_icons: HashMap::new(),
            icon_loading: HashSet::new(),
            icon_attempted: HashSet::new(),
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
            new_app_rule: AppRuleOpt::new(AppInputRule::ForceEnglish, initial_is_vi),
            expanded_override_apps: HashSet::new(),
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
            conv_source: CharsetOpt::new(Charset::Unicode, initial_is_vi),
            conv_target: CharsetOpt::new(Charset::VniWindows, initial_is_vi),
            conv_case: CaseOpt::new(TextCaseTransform::Keep, initial_is_vi),
            conv_strip_diacritics: false,
            conv_input_content: text_editor::Content::new(),
            conv_output_content: text_editor::Content::new(),
            conv_detected_hint: None,
            new_profile_name: String::new(),
            profile_confirm_delete: None,
            diagnostics_log_text: diagnostics::read_recent_logs_localized(40, initial_is_vi),
            available_update: None,
            checking_update: false,
            update_status_msg: None,
            update_installing: false,
            update_progress: None,
            update_error: None,
            toast: None,
            toast_seq: 0,
            capture_preview_dir: capture_dir.clone(),
            capture_step: 0,
        };

        // Mirror profile list to the expanded native System Tray menu (`FEAT-06`).
        app.sync_tray_profiles();

        let mut tasks: Vec<Task<Message>> = Vec::new();

        // Detect installed CLI tools asynchronously without blocking startup
        tasks.push(Task::perform(
            async {
                tokio::task::spawn_blocking(detect_cli_status)
                    .await
                    .unwrap_or_default()
            },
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

    pub fn render_lite(&self) -> bool {
        should_render_lite(self.is_lite(), self.launch_renderer_is_lite)
    }

    pub fn is_dark(&self) -> bool {
        resolve_is_dark_theme(&self.store.ui_theme, self.windows_uses_light)
    }

    pub fn ui_is_vi(&self) -> bool {
        self.store.ui_language != "en"
    }

    pub fn direct_glass_desired(&self) -> bool {
        !self.render_lite()
            && !self.launch_renderer_is_lite
            && self.direct_composition_available
            && self.hw_profile.windows_transparency_enabled
            && !self.hw_profile.is_remote_desktop
    }

    pub fn is_direct_glass_active(&self) -> bool {
        self.direct_glass_desired()
            && matches!(
                self.backdrop_status,
                BackdropStatus::AcrylicActive | BackdropStatus::MicaFallback
            )
    }

    pub fn accent_id(&self) -> AccentId {
        AccentId::from_str_name(&self.store.ui_accent)
    }

    pub fn palette(&self) -> PaletteTokens {
        PaletteTokens::build(self.is_dark(), self.accent_id(), self.render_lite())
    }

    pub fn renderer_restart_needed(&self) -> bool {
        self.is_lite() != self.launch_renderer_is_lite
    }

    pub fn effective_auto_elevate(&self) -> bool {
        self.store.auto_elevate_admin && can_use_elevated_auto_start()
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

    fn refresh_backdrop(&mut self) {
        self.backdrop_handle = generate_ambient_wash_backdrop(
            self.is_dark(),
            self.accent_id(),
            self.is_direct_glass_active(),
        );
    }

    fn show_toast(&mut self, tone: ToastTone, msg: impl Into<String>) -> Task<Message> {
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

    fn sync_hud_prefs(&self) {
        self.shared.set_hud_visual_prefs(
            self.render_lite(),
            !self.is_dark(),
            accent_name_to_id(&self.store.ui_accent),
        );
    }

    fn sync_tray_profiles(&self) {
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

    fn persist_store(&mut self) {
        if self.capture_preview_dir.is_some() {
            return;
        }
        if let Ok(mut snap) = self.sync_store_snapshot.lock() {
            *snap = self.store.clone();
        }
        if let Ok(mut stats) = self.sync_stats_snapshot.lock() {
            *stats = self.store.typing_stats.clone();
        }
        if let Err(e) = self.store.save() {
            diagnostics::log_line("ERROR", &format!("Failed to save config: {e}"));
            self.toast = Some((ToastTone::Err, e));
        }
    }

    fn refresh_autostart_async() -> Task<Message> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(query_auto_start_status)
                    .await
                    .unwrap_or_default()
            },
            Message::AutoStartStatusLoaded,
        )
    }

    fn apply_autostart_async(&mut self, enabled: bool, ok_msg: impl Into<String>) -> Task<Message> {
        self.autostart_busy = true;
        let is_vi = self.ui_is_vi();
        let elev = self.effective_auto_elevate();
        let min = self.store.start_minimized_to_tray;
        let ok_msg = ok_msg.into();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || set_auto_start_configured(enabled, elev, min))
                    .await
                    .unwrap_or_else(|e| {
                        Err(if is_vi {
                            format!("Lỗi tác vụ nền Auto-Start: {e}")
                        } else {
                            format!("Auto-Start background task error: {e}")
                        })
                    })
            },
            move |result| Message::AutoStartApplyFinished { ok_msg, result },
        )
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
        let active = self.dashboard_id.is_some() && self.active_tab == NavTab::Control;
        self.shared.set_telemetry_active(active);
    }

    fn ensure_platform_service_running(&self) {
        if self.capture_preview_dir.is_some() {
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
            diagnostics::log_line("INFO", "PlatformService restarted after aborted relaunch/update.");
        }
    }

    fn spawn_dashboard_window(&mut self) -> Task<Message> {
        if let Some(id) = self.dashboard_id {
            self.sync_telemetry_flag();
            return Task::batch([window::minimize(id, false), window::gain_focus(id)]);
        }

        let icon = window::icon::from_file_data(APP_ICON_PNG, None).ok();
        let settings = window::Settings {
            size: Size::new(880.0, 570.0),
            min_size: Some(Size::new(880.0, 500.0)),
            position: window::Position::Centered,
            resizable: true,
            decorations: false,
            transparent: !self.launch_renderer_is_lite && self.direct_composition_available,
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

        let (id, open_task) = window::open(settings);
        self.windows.insert(id, WindowKind::Dashboard);
        self.dashboard_id = Some(id);
        self.dashboard_maximized = false;
        self.sync_telemetry_flag();
        open_task.map(Message::WindowOpened)
    }

    /// Opens the floating AI Bar immediately from a pre-captured external selection (or Dashboard demo).
    fn open_ai_bar_with_capture(&mut self, captured: Option<CapturedSelection>) -> Task<Message> {
        if let Some(cap) = captured {
            let mut target_hwnd = self.shared.current_fg_hwnd();
            if cap.target_hwnd != 0 {
                target_hwnd = cap.target_hwnd;
            }
            let selected_text = cap.selected_text.trim().to_string();
            self.ai_bar_target_hwnd = target_hwnd;
            self.ai_bar_has_selection = !selected_text.is_empty();
            self.ai_bar_source_content = text_editor::Content::with_text(&selected_text);
            self.ai_bar_anchor = Some(cap.anchor_point);
        } else {
            // Opened directly from Dashboard "Mở thử AI Command Bar" (`BUG-19`): never self-capture!
            self.ai_bar_target_hwnd = 0;
            self.ai_bar_has_selection = false;
            if self.ai_bar_source_content.text().trim().is_empty() {
                self.ai_bar_source_content = text_editor::Content::with_text(
                    "Hom nay troi dep qua, chung ta cung thu nghiem MinKey AI nhe!",
                );
            }
            self.ai_bar_anchor = None;
        }

        self.ai_bar_custom_prompt.clear();
        self.ai_bar_busy = false;
        self.ai_bar_result = None;
        self.ai_bar_result_content = text_editor::Content::new();
        self.ai_bar_elapsed_ms = None;
        self.ai_bar_error = None;
        self.ai_bar_web_handoff = None;
        self.ai_bar_last_web_prompt = None;
        self.ai_bar_copied_feedback = false;

        if let Some(id) = self.ai_bar_id {
            let anchor = self.ai_bar_anchor;
            let pos_task = Self::position_ai_bar_near_caret(id, anchor);
            return Task::batch([pos_task, window::gain_focus(id)]);
        }

        let initial_pos = if let Some((ax, ay)) = self.ai_bar_anchor {
            let dpi = get_monitor_dpi_at_point(ax, ay);
            let scale = (dpi as f32 / 96.0).max(1.0);
            let phys_w = (620.0 * scale).round() as i32;
            let phys_h = (470.0 * scale).round() as i32;
            let (px, py) = clamp_hud_to_monitor_sized(ax, ay + 18, phys_w, phys_h);
            window::Position::Specific(Point::new(px as f32 / scale, py as f32 / scale))
        } else {
            window::Position::Centered
        };

        let settings = window::Settings {
            size: Size::new(620.0, 470.0),
            min_size: Some(Size::new(540.0, 400.0)),
            position: initial_pos,
            resizable: false,
            decorations: false,
            transparent: !self.launch_renderer_is_lite && self.direct_composition_available,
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
        let enable_glass = self.direct_glass_desired();
        window::run(id, move |w| {
            use iced::window::raw_window_handle::RawWindowHandle;
            if let Ok(handle) = w.window_handle()
                && let RawWindowHandle::Win32(win32) = handle.as_raw()
            {
                return apply_native_glass_backdrop(
                    win32.hwnd.get(),
                    p.is_dark,
                    enable_glass,
                    Some(p.dwm_border_rgb),
                );
            }
            BackdropStatus::Disabled
        })
        .map(Message::BackdropStatusUpdated)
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

    fn position_ai_bar_near_caret(id: window::Id, pre_anchor: Option<(i32, i32)>) -> Task<Message> {
        let anchor = pre_anchor.unwrap_or_else(query_caret_or_cursor_point);
        let dpi = get_monitor_dpi_at_point(anchor.0, anchor.1);
        let scale = (dpi as f32 / 96.0).max(1.0);
        let phys_w = (620.0 * scale).round() as i32;
        let phys_h = (470.0 * scale).round() as i32;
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
                || self.icon_attempted.contains(&key)
            {
                continue;
            }
            self.icon_loading.insert(key.clone());
            self.icon_attempted.insert(key.clone());
            let path = app.exe_path.clone();
            tasks.push(Task::perform(
                async move {
                    let rgba = tokio::task::spawn_blocking(move || get_app_icon_rgba(&path))
                        .await
                        .ok()
                        .flatten();
                    (key, rgba)
                },
                |(k, rgba)| Message::AppIconLoaded(k, rgba),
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

    fn perform_quick_convert_clipboard(&mut self) -> Task<Message> {
        let is_vi = self.ui_is_vi();
        let clip = read_clipboard_text().unwrap_or_default();
        if clip.trim().is_empty() {
            return self.show_toast(
                ToastTone::Warn,
                tr(
                    is_vi,
                    "Clipboard đang trống — hãy sao chép văn bản trước.",
                    "Clipboard is empty — copy some text first.",
                ),
            );
        }
        let detected = detect_charset(&clip);
        let (src, dst) = if detected != Charset::Unicode {
            (detected, Charset::Unicode)
        } else {
            let dst = if self.conv_target.value == Charset::Unicode {
                Charset::VniWindows
            } else {
                self.conv_target.value
            };
            (Charset::Unicode, dst)
        };
        let converted = convert_text(&clip, src, dst, false, TextCaseTransform::Keep);
        let rtf_converted = if self.store.preserve_rtf_clipboard {
            read_clipboard_rtf().map(|rtf| {
                convert_rtf_stream(&rtf, src, dst, false, TextCaseTransform::Keep)
            })
        } else {
            None
        };
        let wrote_ok = match &rtf_converted {
            Some(rtf) => write_clipboard_text_and_rtf(&converted, rtf),
            None => write_clipboard_text(&converted),
        };
        if wrote_ok {
            self.conv_source = CharsetOpt::new(src, is_vi);
            self.conv_target = CharsetOpt::new(dst, is_vi);
            self.conv_input_content = text_editor::Content::with_text(&clip);
            self.conv_output_content = text_editor::Content::with_text(&converted);
            let rtf_suffix = if rtf_converted.is_some() { " · RTF" } else { "" };
            self.conv_detected_hint = Some(format!(
                "{}: {} → {}{rtf_suffix}",
                tr(is_vi, "Tự nhận diện", "Auto-detected"),
                charset_label(src, is_vi),
                charset_label(dst, is_vi)
            ));
            self.show_toast(
                ToastTone::Ok,
                if is_vi {
                    format!(
                        "Đã chuyển mã nhanh Clipboard ({} → {}{rtf_suffix}).",
                        charset_label(src, true),
                        charset_label(dst, true)
                    )
                } else {
                    format!(
                        "Quick-converted clipboard ({} → {}{rtf_suffix}).",
                        charset_label(src, false),
                        charset_label(dst, false)
                    )
                },
            )
        } else {
            self.show_toast(
                ToastTone::Err,
                tr(
                    is_vi,
                    "Không thể ghi kết quả chuyển mã vào Clipboard.",
                    "Failed to write converted text back to clipboard.",
                ),
            )
        }
    }

    fn schedule_ai_debounced_save(&mut self) -> Task<Message> {
        self.ai_save_seq = self.ai_save_seq.wrapping_add(1);
        let seq = self.ai_save_seq;
        Task::perform(
            async move {
                tokio::time::sleep(Duration::from_millis(400)).await;
                seq
            },
            Message::AiDebouncedSave,
        )
    }

    fn import_unikey_content(&mut self, content: &str, source_label: &str) -> Task<Message> {
        let is_vi = self.ui_is_vi();
        let mut tmp = SnippetStore::new();
        tmp.set_entries(self.store.active_profile().snippets.clone());
        let count = tmp.import_unikey_format(content);
        self.store.active_profile_mut().snippets = tmp.entries().to_vec();
        self.sync_snippets_and_save();
        self.show_toast(
            ToastTone::Ok,
            if is_vi {
                format!("Đã nhập {count} mục gõ tắt từ {source_label}.")
            } else {
                format!("Imported {count} snippets from {source_label}.")
            },
        )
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
        self.palette().iced_theme(self.is_direct_glass_active())
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let platform_sub = Subscription::run(platform_event_stream);
        let close_req_sub = window::close_requests().map(Message::WindowCloseRequested);
        let close_done_sub = window::close_events().map(Message::WindowClosed);

        let recording_sub = if self.recording_hotkey.is_some() && self.dashboard_id.is_some() {
            iced::event::listen_with(|ev, _status, win_id| match ev {
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key,
                    physical_key,
                    modifiers,
                    ..
                }) => Some(Message::HotkeyRecordEvent(
                    win_id,
                    key,
                    physical_key,
                    modifiers,
                )),
                _ => None,
            })
        } else {
            Subscription::none()
        };

        // Filter ONLY relevant KeyPressed shortcuts + FileDropped + Window Resized so normal typing doesn't spam redraws (`BUG-37`).
        let event_sub = iced::event::listen_with(|ev, status, win_id| match ev {
            iced::Event::Window(window::Event::FileDropped(path)) => {
                Some(Message::FileDropped(path))
            }
            iced::Event::Window(window::Event::Resized(_)) => Some(Message::WindowResized(win_id)),
            iced::Event::Keyboard(
                ref kev @ keyboard::Event::KeyPressed {
                    ref key, modifiers, ..
                },
            ) => {
                let is_relevant = (modifiers.control()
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
        });

        let update_timer = if self.store.auto_check_updates && self.capture_preview_dir.is_none() {
            iced::time::every(Duration::from_secs(12 * 3600))
                .map(|_| Message::CheckUpdatesNow(false))
        } else {
            Subscription::none()
        };

        Subscription::batch([
            platform_sub,
            close_req_sub,
            close_done_sub,
            recording_sub,
            event_sub,
            update_timer,
        ])
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::NoOp => Task::none(),

            /* ---------------- Window Lifecycle ---------------- */
            Message::WindowOpened(id) => {
                diagnostics::mark_wgpu_boot_succeeded();
                let mut tasks = vec![self.apply_dwm_style(id)];
                match self.windows.get(&id) {
                    Some(WindowKind::AiBar) => {
                        if let Some(anchor) = self.ai_bar_anchor {
                            tasks.push(Self::position_ai_bar_near_caret(id, Some(anchor)));
                        }
                        tasks.push(window::gain_focus(id));
                    }
                    Some(WindowKind::Dashboard) => {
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
                // Clean up stale window references even when closed via OS Taskbar (`BUG-28`).
                self.windows.remove(&id);
                if self.dashboard_id == Some(id) {
                    self.dashboard_id = None;
                    self.dashboard_maximized = false;
                    self.command_palette_open = false;
                    self.update_modal_open = false;
                    self.recording_hotkey = None;
                    self.shared.set_hotkey_recording_active(false);
                    self.sync_telemetry_flag();
                }
                if self.ai_bar_id == Some(id) {
                    self.ai_bar_id = None;
                    self.ai_bar_target_hwnd = 0;
                    self.ai_bar_busy = false;
                    if let Some(tok) = self.ai_bar_cancel.take() {
                        tok.cancel();
                    }
                }
                Task::none()
            }
            Message::WindowResized(id) => {
                if self.dashboard_id == Some(id) {
                    return window::is_maximized(id).map(Message::WindowMaximizedQueried);
                }
                Task::none()
            }
            Message::WindowMaximizedQueried(is_max) => {
                self.dashboard_maximized = is_max;
                Task::none()
            }
            Message::BackdropStatusUpdated(status) => {
                if self.backdrop_status != status {
                    diagnostics::log_line(
                        "INFO",
                        &format!(
                            "DWM backdrop status changed: {:?} -> {:?}",
                            self.backdrop_status, status
                        ),
                    );
                    self.backdrop_status = status;
                    self.refresh_backdrop();
                }
                Task::none()
            }
            Message::FileDropped(path) => {
                let is_vi = self.ui_is_vi();
                // Drag-and-drop `.txt` UniKey macro file anywhere on Dashboard (`FEAT-07`).
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if ext != "txt" {
                    return self.show_toast(
                        ToastTone::Warn,
                        tr(
                            is_vi,
                            "Chỉ hỗ trợ kéo-thả tệp gõ tắt UniKey / EVKey định dạng `.txt`.",
                            "Only `.txt` UniKey / EVKey macro files can be dropped here.",
                        ),
                    );
                }
                let fname = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(if is_vi { "tệp .txt" } else { ".txt file" })
                    .to_string();
                match std::fs::metadata(&path) {
                    Ok(meta) if meta.len() > MAX_SNIPPET_IMPORT_BYTES as u64 => {
                        return self.show_toast(
                            ToastTone::Err,
                            tr(
                                is_vi,
                                "Tệp kéo-thả vượt quá giới hạn an toàn 2 MB.",
                                "Dropped file exceeds the 2 MB safety limit.",
                            ),
                        );
                    }
                    Err(e) => {
                        return self.show_toast(
                            ToastTone::Err,
                            if is_vi {
                                format!("Không thể đọc tệp: {e}")
                            } else {
                                format!("Cannot read file: {e}")
                            },
                        );
                    }
                    Ok(_) => {}
                }
                match std::fs::read(&path) {
                    Ok(bytes) => match decode_text_bytes_utf8_or_utf16_localized(&bytes, is_vi) {
                        Ok(content) => {
                            self.active_tab = NavTab::Snippets;
                            self.import_unikey_content(&content, &fname)
                        }
                        Err(e) => self.show_toast(ToastTone::Err, e),
                    },
                    Err(e) => self.show_toast(
                        ToastTone::Err,
                        if is_vi {
                            format!("Không thể đọc tệp: {e}")
                        } else {
                            format!("Cannot read file: {e}")
                        },
                    ),
                }
            }
            Message::TitlebarPress(id) => {
                let now = Instant::now();
                let is_double_click = self
                    .last_titlebar_click
                    .is_some_and(|prev| now.duration_since(prev) <= Duration::from_millis(300));
                if is_double_click {
                    self.last_titlebar_click = None;
                    return self.update(Message::ToggleMaximizeWindow(id));
                }
                self.last_titlebar_click = Some(now);
                window::drag(id)
            }
            Message::DragWindow(id) => window::drag(id),
            Message::MinimizeWindow(id) => window::minimize(id, true),
            Message::ToggleMaximizeWindow(id) => {
                self.dashboard_maximized = !self.dashboard_maximized;
                Task::batch([
                    window::toggle_maximize(id),
                    window::is_maximized(id).map(Message::WindowMaximizedQueried),
                ])
            }
            Message::CloseDashboardToTray => self.close_dashboard_window(),
            Message::QuitApp => {
                self.persist_store();
                self.shutdown_platform_service();
                iced::exit()
            }

            /* ---------------- Keyboard Shortcuts ---------------- */
            Message::KeyboardShortcut(win_id, kev, consumed) => {
                if self.recording_hotkey.is_some() {
                    return Task::none();
                }
                if let keyboard::Event::KeyPressed {
                    key, modifiers, ..
                } = kev
                {
                    let is_ctrl = modifiers.control();
                    if is_ctrl && self.dashboard_id == Some(win_id) {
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

                    if matches!(key, keyboard::Key::Named(keyboard::key::Named::Tab))
                        && !consumed
                        && !modifiers.control()
                        && !modifiers.alt()
                        && !modifiers.logo()
                    {
                        return if modifiers.shift() {
                            operation::focus_previous()
                        } else {
                            operation::focus_next()
                        };
                    }

                    if matches!(key, keyboard::Key::Named(keyboard::key::Named::Escape)) {
                        if self.ai_bar_id == Some(win_id) {
                            return self.close_ai_bar_window_ex(true);
                        }
                        if self.command_palette_open || self.update_modal_open {
                            return self.update(Message::CloseOverlays);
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
                self.recording_hotkey = None;
                self.sync_telemetry_flag();
                if tab == NavTab::Apps {
                    self.recent_apps = self.shared.recent_apps();
                    return self.queue_app_icons_load();
                }
                if tab == NavTab::System {
                    self.diagnostics_log_text = diagnostics::read_recent_logs(40);
                    return Self::refresh_autostart_async();
                }
                Task::none()
            }
            Message::SelectSystemSubTab(sub) => {
                self.active_tab = NavTab::System;
                self.system_sub_tab = sub;
                self.recording_hotkey = None;
                self.sync_telemetry_flag();
                if sub == SystemSubTab::WindowsUpdates {
                    self.diagnostics_log_text = diagnostics::read_recent_logs(40);
                    return Self::refresh_autostart_async();
                }
                Task::none()
            }
            Message::ToggleCommandPalette => {
                self.command_palette_open = !self.command_palette_open;
                self.command_query.clear();
                self.command_selected_idx = 0;
                if self.command_palette_open {
                    return operation::focus(iced::widget::Id::new(COMMAND_PALETTE_INPUT_ID));
                }
                Task::none()
            }
            Message::CommandQueryChanged(q) => {
                self.command_query = q;
                self.command_selected_idx = 0;
                Task::none()
            }
            Message::CommandPaletteMove(delta) => {
                let len =
                    views::overlays::filtered_palette_commands(&self.command_query, self.ui_is_vi())
                        .len();
                if len > 0 {
                    let next = (self.command_selected_idx as i32 + delta).rem_euclid(len as i32);
                    self.command_selected_idx = next as usize;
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
            Message::SetCharset(CharsetOpt { value: cs, .. }) => {
                self.store.active_profile_mut().engine.charset = cs;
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
            Message::SetAutoCapitalize(v) => {
                self.store.active_profile_mut().engine.auto_capitalize = v;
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
                // Diff against existing single character so typing at cursor position 0 works cleanly (`BUG-20`).
                let km = &mut self.store.active_profile_mut().engine.custom_keymap;
                let current_char = match field {
                    CustomKeyField::ToneSac => km.tone_sac,
                    CustomKeyField::ToneHuyen => km.tone_huyen,
                    CustomKeyField::ToneHoi => km.tone_hoi,
                    CustomKeyField::ToneNga => km.tone_nga,
                    CustomKeyField::ToneNang => km.tone_nang,
                    CustomKeyField::RemoveTone => km.remove_tone,
                    CustomKeyField::CircumflexA => km.circumflex_a,
                    CustomKeyField::CircumflexE => km.circumflex_e,
                    CustomKeyField::CircumflexO => km.circumflex_o,
                    CustomKeyField::BreveA => km.breve_a,
                    CustomKeyField::HornOu => km.horn_ou,
                    CustomKeyField::StrokeD => km.stroke_d,
                };
                let picked = pick_changed_ascii_char(&raw, current_char);
                if let Some(ch) = picked {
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
                let is_vi = self.ui_is_vi();
                self.store.active_profile_mut().engine.custom_keymap = CustomKeymap::default();
                self.sync_engine_and_save();
                self.show_toast(
                    ToastTone::Ok,
                    tr(
                        is_vi,
                        "Đã khôi phục bảng phím tuỳ chỉnh mặc định.",
                        "Restored default custom keymap.",
                    ),
                )
            }
            Message::ResetEngineDefaults => {
                let is_vi = self.ui_is_vi();
                let keep_vi = self.engine().vietnamese_enabled;
                self.store.active_profile_mut().engine = EngineConfig {
                    vietnamese_enabled: keep_vi,
                    ..Default::default()
                };
                self.sync_engine_and_save();
                self.show_toast(
                    ToastTone::Ok,
                    tr(
                        is_vi,
                        "Đã khôi phục toàn bộ cài đặt bộ gõ về mặc định.",
                        "Restored all engine settings to defaults.",
                    ),
                )
            }
            Message::UserEnWordInputChanged(s) => {
                self.user_en_word_input = s;
                Task::none()
            }
            Message::AddUserEnWord => {
                let is_vi = self.ui_is_vi();
                let word = self.user_en_word_input.trim().to_ascii_lowercase();
                if word.is_empty() || word.contains(char::is_whitespace) {
                    return self.show_toast(
                        ToastTone::Warn,
                        tr(
                            is_vi,
                            "Hãy nhập 1 từ tiếng Anh/thuật ngữ không có khoảng trắng (vd: kubectl).",
                            "Enter a single English term without spaces (e.g. kubectl).",
                        ),
                    );
                }
                let list = &mut self.store.active_profile_mut().engine.user_english_whitelist;
                if !list.iter().any(|w| w.eq_ignore_ascii_case(&word)) {
                    list.push(word.clone());
                    list.sort();
                }
                self.user_en_word_input.clear();
                self.sync_engine_and_save();
                self.show_toast(
                    ToastTone::Ok,
                    if is_vi {
                        format!("Đã thêm \"{word}\" vào từ điển Tiếng Anh giữ nguyên.")
                    } else {
                        format!("Added \"{word}\" to English keep-raw dictionary.")
                    },
                )
            }
            Message::RemoveUserEnWord(word) => {
                self.store
                    .active_profile_mut()
                    .engine
                    .user_english_whitelist
                    .retain(|w| !w.eq_ignore_ascii_case(&word));
                self.sync_engine_and_save();
                Task::none()
            }
            Message::UserVnWordInputChanged(s) => {
                self.user_vn_word_input = s;
                Task::none()
            }
            Message::AddUserVnWord => {
                let is_vi = self.ui_is_vi();
                let word = self.user_vn_word_input.trim().to_lowercase();
                if word.is_empty() || word.contains(char::is_whitespace) {
                    return self.show_toast(
                        ToastTone::Warn,
                        tr(
                            is_vi,
                            "Hãy nhập 1 từ tiếng Việt không có khoảng trắng (vd: bùng, xoã).",
                            "Enter a single Vietnamese word without spaces (e.g. xoã).",
                        ),
                    );
                }
                let list = &mut self.store.active_profile_mut().engine.user_vietnamese_words;
                if !list.iter().any(|w| w.eq_ignore_ascii_case(&word)) {
                    list.push(word.clone());
                    list.sort();
                }
                self.user_vn_word_input.clear();
                self.sync_engine_and_save();
                self.show_toast(
                    ToastTone::Ok,
                    if is_vi {
                        format!("Đã thêm \"{word}\" vào từ điển Tiếng Việt ngoại lệ.")
                    } else {
                        format!("Added \"{word}\" to Vietnamese exception dictionary.")
                    },
                )
            }
            Message::RemoveUserVnWord(word) => {
                self.store
                    .active_profile_mut()
                    .engine
                    .user_vietnamese_words
                    .retain(|w| !w.eq_ignore_ascii_case(&word));
                self.sync_engine_and_save();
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
            Message::SetAltShiftToggle(v) => {
                self.store.active_profile_mut().platform.alt_shift_toggle = v;
                self.sync_platform_and_save();
                Task::none()
            }
            Message::SetEscRestore(v) => {
                self.store
                    .active_profile_mut()
                    .platform
                    .esc_restore_raw_word = v;
                self.sync_platform_and_save();
                Task::none()
            }
            Message::SetSoundFeedback(v) => {
                self.store
                    .active_profile_mut()
                    .platform
                    .sound_feedback_on_switch = v;
                self.sync_platform_and_save();
                Task::none()
            }
            Message::StartHotkeyRecord(target) => {
                self.recording_hotkey = Some(target);
                self.shared.set_hotkey_recording_active(true);
                Task::none()
            }
            Message::CancelHotkeyRecord => {
                self.recording_hotkey = None;
                self.shared.set_hotkey_recording_active(false);
                Task::none()
            }
            Message::ClearCustomHotkey(target) => {
                self.recording_hotkey = None;
                self.shared.set_hotkey_recording_active(false);
                let is_vi = self.ui_is_vi();
                let prof = self.store.active_profile_mut();
                match target {
                    HotkeyRecordTarget::ViToggle => {
                        prof.platform.vi_toggle_custom_hotkey = None;
                    }
                    HotkeyRecordTarget::AiBar => {
                        prof.platform.ai_hotkey.enabled = false;
                        prof.ai.enabled = false;
                        self.shared.set_ai_hotkey_enabled(false);
                    }
                    HotkeyRecordTarget::QuickConvert => {
                        prof.platform.quick_convert_hotkey.enabled = false;
                    }
                }
                self.sync_platform_and_save();
                self.show_toast(
                    ToastTone::Info,
                    tr(is_vi, "Đã tắt phím tắt tuỳ chỉnh.", "Custom hotkey disabled."),
                )
            }
            Message::ResetCustomHotkey(target) => {
                self.recording_hotkey = None;
                self.shared.set_hotkey_recording_active(false);
                let is_vi = self.ui_is_vi();
                let prof = self.store.active_profile_mut();
                match target {
                    HotkeyRecordTarget::ViToggle => {
                        prof.platform.vi_toggle_custom_hotkey = None;
                    }
                    HotkeyRecordTarget::AiBar => {
                        prof.platform.ai_hotkey = CustomHotkey::default_ai_bar();
                        prof.ai.enabled = true;
                        self.shared.set_ai_hotkey_enabled(true);
                    }
                    HotkeyRecordTarget::QuickConvert => {
                        prof.platform.quick_convert_hotkey = CustomHotkey::default_quick_convert();
                    }
                }
                self.sync_platform_and_save();
                self.show_toast(
                    ToastTone::Ok,
                    tr(
                        is_vi,
                        "Đã khôi phục phím tắt mặc định.",
                        "Restored default hotkey.",
                    ),
                )
            }
            Message::HotkeyRecordEvent(win_id, key, physical, modifiers) => {
                if self.dashboard_id != Some(win_id) {
                    return Task::none();
                }
                let Some(target) = self.recording_hotkey else {
                    return Task::none();
                };
                let is_vi = self.ui_is_vi();
                if matches!(key, keyboard::Key::Named(keyboard::key::Named::Escape)) {
                    self.recording_hotkey = None;
                    self.shared.set_hotkey_recording_active(false);
                    return self.show_toast(
                        ToastTone::Info,
                        tr(is_vi, "Đã huỷ ghi phím tắt.", "Hotkey recording cancelled."),
                    );
                }
                let Some(vk) = iced_key_to_win_vk(&key, &physical) else {
                    return Task::none();
                };
                let Some(hk) = build_recorded_hotkey(modifiers, vk) else {
                    return self.show_toast(
                        ToastTone::Warn,
                        tr(
                            is_vi,
                            "Phím tắt cần Ctrl/Alt/Win (không dùng Shift đơn lẻ với chữ/số/Space) hoặc phím F1–F12.",
                            "Hotkeys require Ctrl/Alt/Win (Shift alone with letters/digits/Space is blocked) or F1–F12.",
                        ),
                    );
                };
                self.recording_hotkey = None;
                self.shared.set_hotkey_recording_active(false);
                let label = hk.display_label();
                let prof = self.store.active_profile_mut();
                match target {
                    HotkeyRecordTarget::ViToggle => {
                        prof.platform.vi_toggle_custom_hotkey = Some(hk);
                    }
                    HotkeyRecordTarget::AiBar => {
                        prof.platform.ai_hotkey = hk;
                        prof.ai.enabled = true;
                        self.shared.set_ai_hotkey_enabled(true);
                    }
                    HotkeyRecordTarget::QuickConvert => {
                        prof.platform.quick_convert_hotkey = hk;
                    }
                }
                let conflicts = prof.platform.find_hotkey_conflicts();
                self.sync_platform_and_save();
                if !conflicts.is_empty() {
                    let conflict_str = format_hotkey_conflicts(&conflicts, is_vi);
                    return self.show_toast(
                        ToastTone::Warn,
                        if is_vi {
                            format!("Đã lưu phím tắt {label} (cảnh báo trùng: {conflict_str}).")
                        } else {
                            format!("Saved hotkey {label} (conflict: {conflict_str}).")
                        },
                    );
                }
                self.show_toast(
                    ToastTone::Ok,
                    if is_vi {
                        format!("Đã đặt phím tắt mới: {label}")
                    } else {
                        format!("Updated hotkey to: {label}")
                    },
                )
            }
            Message::ReinstallHook => {
                let is_vi = self.ui_is_vi();
                if let Ok(guard) = self.service.lock()
                    && let Some(svc) = guard.as_ref()
                {
                    svc.reinstall_hook();
                }
                recheck_foreground_app(&self.shared);
                self.show_toast(
                    ToastTone::Ok,
                    tr(
                        is_vi,
                        "Đã làm mới bàn phím Hook thành công.",
                        "Keyboard hook reinstalled successfully.",
                    ),
                )
            }
            Message::PreviewFloatingHud => {
                let is_vi = self.ui_is_vi();
                if !self.platform().show_floating_hud {
                    return self.show_toast(
                        ToastTone::Warn,
                        tr(
                            is_vi,
                            "Floating Caret HUD đang tắt — hãy bật trước để xem thử nhãn nổi.",
                            "Floating Caret HUD is off — enable it first to preview.",
                        ),
                    );
                }
                let vi = self.engine().vietnamese_enabled;
                self.shared.emit(PlatformEvent::ModeChanged {
                    vietnamese_enabled: vi,
                    app_exe: "minkey-preview".to_string(),
                    hud_point: None,
                });
                self.show_toast(
                    ToastTone::Info,
                    tr(
                        is_vi,
                        "Đã hiển thị nhãn Floating HUD gần con trỏ.",
                        "Displayed Floating Caret HUD near your cursor.",
                    ),
                )
            }

            /* ---------------- Live Sandbox & Stats ---------------- */
            Message::SandboxTextChanged(val) => {
                self.sandbox_text = val;
                // Keep AST syllable breakdown responsive even if text was pasted or hook is paused (`FEAT-13`).
                if let Some(last_word) = self
                    .sandbox_text
                    .split(|c: char| c.is_whitespace() || c.is_ascii_punctuation())
                    .rev()
                    .find(|w| !w.is_empty())
                {
                    self.live_word = last_word.to_string();
                    self.live_breakdown = breakdown_utf8_word(last_word);
                } else {
                    self.live_word.clear();
                    self.live_breakdown = None;
                }
                Task::none()
            }
            Message::SandboxClear => {
                self.sandbox_text.clear();
                self.live_word.clear();
                self.live_breakdown = None;
                Task::none()
            }
            Message::SandboxInsertSample(sample) => {
                self.update(Message::SandboxTextChanged(sample.to_string()))
            }
            Message::ResetTypingStats => {
                let is_vi = self.ui_is_vi();
                self.store.typing_stats = TypingStats::default();
                self.persist_store();
                self.show_toast(
                    ToastTone::Info,
                    tr(is_vi, "Đã đặt lại thống kê gõ phím.", "Typing statistics reset."),
                )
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
            Message::PickAppExeRequested => {
                let is_vi = self.ui_is_vi();
                Task::perform(
                    async move {
                        let handle = rfd::AsyncFileDialog::new()
                            .set_title(tr(
                                is_vi,
                                "Chọn tệp ứng dụng (.exe)",
                                "Select Application Executable (.exe)",
                            ))
                            .add_filter(
                                tr(is_vi, "Ứng dụng Windows", "Windows Applications"),
                                &["exe"],
                            )
                            .pick_file()
                            .await;
                        handle.and_then(|f| {
                            f.path()
                                .file_name()
                                .and_then(|n| n.to_str())
                                .map(|s| s.to_ascii_lowercase())
                        })
                    },
                    Message::AppExePicked,
                )
            }
            Message::AppExePicked(opt) => {
                if let Some(exe) = opt {
                    self.new_app_exe = exe;
                }
                Task::none()
            }
            Message::AddPerAppRule => {
                let is_vi = self.ui_is_vi();
                let exe = normalize_exe_input(&self.new_app_exe);
                if exe.is_empty() {
                    return self.show_toast(
                        ToastTone::Warn,
                        tr(
                            is_vi,
                            "Hãy nhập tên tệp .exe (ví dụ: code.exe) hoặc chọn từ nút Duyệt.",
                            "Enter an executable name (e.g. code.exe) or click Browse.",
                        ),
                    );
                }
                self.store
                    .active_profile_mut()
                    .platform
                    .per_app_rules
                    .insert(exe.clone(), self.new_app_rule.value);
                self.new_app_exe.clear();
                self.sync_platform_and_save();
                self.show_toast(
                    ToastTone::Ok,
                    if is_vi {
                        format!("Đã lưu quy tắc cho {exe}.")
                    } else {
                        format!("Saved rule for {exe}.")
                    },
                )
            }
            Message::SetPerAppRule(exe, AppRuleOpt { value: rule, .. }) => {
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
            Message::SetPerAppCharset(exe, OptionalCharsetOpt { value: cs, .. }) => {
                let key = exe.trim().to_ascii_lowercase();
                let ov = self
                    .store
                    .active_profile_mut()
                    .platform
                    .per_app_overrides
                    .entry(key.clone())
                    .or_default();
                ov.charset = cs;
                prune_empty_override(&mut self.store.active_profile_mut().platform.per_app_overrides, &key);
                self.sync_platform_and_save();
                Task::none()
            }
            Message::SetPerAppMethod(exe, OptionalMethodOpt { value: m, .. }) => {
                let key = exe.trim().to_ascii_lowercase();
                let ov = self
                    .store
                    .active_profile_mut()
                    .platform
                    .per_app_overrides
                    .entry(key.clone())
                    .or_default();
                ov.input_method = m;
                prune_empty_override(&mut self.store.active_profile_mut().platform.per_app_overrides, &key);
                self.sync_platform_and_save();
                Task::none()
            }
            Message::SetPerAppSnippets(exe, OptionalSnippetsOpt { value: sn, .. }) => {
                let key = exe.trim().to_ascii_lowercase();
                let ov = self
                    .store
                    .active_profile_mut()
                    .platform
                    .per_app_overrides
                    .entry(key.clone())
                    .or_default();
                ov.snippets_enabled = sn;
                prune_empty_override(&mut self.store.active_profile_mut().platform.per_app_overrides, &key);
                self.sync_platform_and_save();
                Task::none()
            }
            Message::RemovePerAppRule(exe) => {
                let key = exe.trim().to_ascii_lowercase();
                let plat = &mut self.store.active_profile_mut().platform;
                plat.per_app_rules.remove(&key);
                plat.per_app_overrides.remove(&key);
                self.sync_platform_and_save();
                Task::none()
            }
            Message::ToggleAppOverridePanel(exe) => {
                let key = exe.trim().to_ascii_lowercase();
                if !self.expanded_override_apps.remove(&key) {
                    self.expanded_override_apps.insert(key);
                }
                Task::none()
            }
            Message::AppIconLoaded(key, rgba_opt) => {
                self.icon_loading.remove(&key);
                if let Some((w, h, rgba)) = rgba_opt {
                    self.app_icons
                        .insert(key, iced_image::Handle::from_rgba(w, h, rgba));
                }
                Task::none()
            }

            /* ---------------- Snippets Tab ---------------- */
            Message::SnippetSearchChanged(s) => {
                self.snippet_search = s;
                Task::none()
            }
            Message::SnippetCategoryFilterChanged(cat) => {
                self.snippet_category_filter = cat;
                Task::none()
            }
            Message::SnippetTriggerChanged(s) => {
                self.snippet_trigger = s;
                Task::none()
            }
            Message::SnippetExpansionAction(action) => {
                self.snippet_expansion_content.perform(action);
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
                // Insert dynamic variable at the current caret position instead of jumping to end (`P3-06`).
                self.snippet_expansion_content
                    .perform(text_editor::Action::Edit(text_editor::Edit::Paste(
                        Arc::new(var.to_string()),
                    )));
                Task::none()
            }
            Message::SnippetSave => {
                let is_vi = self.ui_is_vi();
                let trigger = self.snippet_trigger.trim().to_string();
                let expansion = editor_text_trimmed_end_nl(&self.snippet_expansion_content);
                if trigger.is_empty() || expansion.trim().is_empty() {
                    return self.show_toast(
                        ToastTone::Warn,
                        tr(
                            is_vi,
                            "Cần nhập cả từ viết tắt và nội dung thay thế.",
                            "Both abbreviation and replacement text are required.",
                        ),
                    );
                }
                if let Err(msg) = validate_snippet_trigger(&trigger, is_vi) {
                    return self.show_toast(ToastTone::Warn, msg);
                }
                let category = if self.snippet_category.trim().is_empty() {
                    tr(is_vi, "Tuỳ chỉnh", "Custom").to_string()
                } else {
                    self.snippet_category.trim().to_string()
                };
                let mut tmp = SnippetStore::new();
                tmp.set_entries(self.store.active_profile().snippets.clone());
                let keep_enabled = if let Some(old) = self.snippet_editing_trigger.take() {
                    if old != trigger {
                        tmp.remove(&old);
                    }
                    self.snippet_editing_enabled
                } else {
                    true
                };
                tmp.upsert(SnippetEntry {
                    trigger: trigger.clone(),
                    expansion,
                    category,
                    enabled: keep_enabled,
                    case_sensitive: self.snippet_case_sensitive,
                });
                self.store.active_profile_mut().snippets = tmp.entries().to_vec();
                self.snippet_trigger.clear();
                self.snippet_expansion_content = text_editor::Content::new();
                self.snippet_category.clear();
                self.snippet_case_sensitive = false;
                self.snippet_editing_enabled = true;
                self.sync_snippets_and_save();
                self.show_toast(
                    ToastTone::Ok,
                    if is_vi {
                        format!("Đã lưu gõ tắt \"{trigger}\".")
                    } else {
                        format!("Saved snippet \"{trigger}\".")
                    },
                )
            }
            Message::SnippetCancelEdit => {
                self.snippet_editing_trigger = None;
                self.snippet_editing_enabled = true;
                self.snippet_trigger.clear();
                self.snippet_expansion_content = text_editor::Content::new();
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
                    self.snippet_editing_enabled = entry.enabled;
                    self.snippet_trigger = entry.trigger;
                    self.snippet_expansion_content =
                        text_editor::Content::with_text(&entry.expansion);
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
                if self.snippet_editing_trigger.as_deref() == Some(trigger.as_str()) {
                    self.snippet_editing_enabled = enabled;
                }
                self.sync_snippets_and_save();
                Task::none()
            }
            Message::SnippetDelete(trigger) => {
                self.store
                    .active_profile_mut()
                    .snippets
                    .retain(|s| s.trigger != trigger);
                if self.snippet_editing_trigger.as_deref() == Some(trigger.as_str()) {
                    self.snippet_editing_trigger = None;
                    self.snippet_editing_enabled = true;
                    self.snippet_trigger.clear();
                    self.snippet_expansion_content = text_editor::Content::new();
                    self.snippet_category.clear();
                    self.snippet_case_sensitive = false;
                }
                let is_vi = self.ui_is_vi();
                self.sync_snippets_and_save();
                self.show_toast(
                    ToastTone::Info,
                    if is_vi {
                        format!("Đã xoá gõ tắt \"{trigger}\".")
                    } else {
                        format!("Deleted snippet \"{trigger}\".")
                    },
                )
            }
            Message::SnippetResetDefaults => {
                let is_vi = self.ui_is_vi();
                self.store.active_profile_mut().snippets =
                    SnippetStore::with_defaults().entries().to_vec();
                self.snippet_category_filter = None;
                self.sync_snippets_and_save();
                self.show_toast(
                    ToastTone::Ok,
                    tr(
                        is_vi,
                        "Đã khôi phục bộ gõ tắt mặc định.",
                        "Restored default snippets.",
                    ),
                )
            }
            Message::SnippetTogglePastePanel => {
                self.snippet_paste_open = !self.snippet_paste_open;
                Task::none()
            }
            Message::SnippetPasteAction(action) => {
                self.snippet_paste_content.perform(action);
                Task::none()
            }
            Message::SnippetImportPasted => {
                let is_vi = self.ui_is_vi();
                let raw = self.snippet_paste_content.text();
                if raw.trim().is_empty() {
                    return self.show_toast(
                        ToastTone::Warn,
                        tr(
                            is_vi,
                            "Hãy dán ít nhất 1 dòng `từ_tắt:nội dung` trước khi nhập.",
                            "Paste at least one `trigger:expansion` line before importing.",
                        ),
                    );
                }
                self.snippet_paste_content = text_editor::Content::new();
                self.snippet_paste_open = false;
                self.import_unikey_content(&raw, tr(is_vi, "khung dán UniKey", "pasted UniKey text"))
            }
            Message::SnippetImportFileRequested => {
                let is_vi = self.ui_is_vi();
                Task::perform(
                    async move {
                        let handle = rfd::AsyncFileDialog::new()
                            .set_title(tr(
                                is_vi,
                                "Nhập tệp gõ tắt UniKey / EVKey",
                                "Import UniKey / EVKey Macro File",
                            ))
                            .add_filter("UniKey Macro", &["txt"])
                            .pick_file()
                            .await;
                        let Some(file) = handle else {
                            return Err(String::new());
                        };
                        let bytes = file.read().await;
                        if bytes.len() > MAX_SNIPPET_IMPORT_BYTES {
                            return Err(tr(
                                is_vi,
                                "Tệp vượt quá giới hạn an toàn 2 MB.",
                                "File exceeds the 2 MB safety limit.",
                            )
                            .to_string());
                        }
                        decode_text_bytes_utf8_or_utf16_localized(&bytes, is_vi)
                    },
                    Message::SnippetImportFileLoaded,
                )
            }
            Message::SnippetImportFileLoaded(res) => match res {
                Ok(content) => {
                    let is_vi = self.ui_is_vi();
                    self.import_unikey_content(&content, tr(is_vi, "tệp UniKey", "UniKey file"))
                }
                Err(e) if !e.is_empty() => self.show_toast(ToastTone::Err, e),
                Err(_) => Task::none(),
            },
            Message::SnippetExportFileRequested => {
                let is_vi = self.ui_is_vi();
                let mut tmp = SnippetStore::new();
                tmp.set_entries(self.store.active_profile().snippets.clone());
                let exported = tmp.export_unikey_format();
                Task::perform(
                    async move {
                        let handle = rfd::AsyncFileDialog::new()
                            .set_title(tr(
                                is_vi,
                                "Xuất tệp gõ tắt chuẩn UniKey",
                                "Export Snippets (UniKey Format)",
                            ))
                            .set_file_name("minkey_snippets.txt")
                            .add_filter("UniKey Macro", &["txt"])
                            .save_file()
                            .await;
                        let Some(file) = handle else {
                            return Err(String::new());
                        };
                        file.write(exported.as_bytes()).await.map_err(|e| {
                            if is_vi {
                                format!("Lỗi ghi tệp: {e}")
                            } else {
                                format!("Failed writing file: {e}")
                            }
                        })?;
                        Ok(tr(
                            is_vi,
                            "Đã xuất danh sách gõ tắt chuẩn UniKey thành công.",
                            "Exported snippets in UniKey format successfully.",
                        )
                        .to_string())
                    },
                    Message::SnippetExportCompleted,
                )
            }
            Message::SnippetExportCompleted(res) => match res {
                Ok(msg) => self.show_toast(ToastTone::Ok, msg),
                Err(e) if !e.is_empty() => self.show_toast(ToastTone::Err, e),
                Err(_) => Task::none(),
            },

            /* ---------------- AI Settings & Floating AI Bar ---------------- */
            Message::SetAiEnabled(v) => {
                let prof = self.store.active_profile_mut();
                prof.ai.enabled = v;
                if v && prof.platform.ai_hotkey.vk == 0 {
                    prof.platform.ai_hotkey = CustomHotkey::default_ai_bar();
                } else {
                    prof.platform.ai_hotkey.enabled = v;
                }
                self.shared.set_ai_hotkey_enabled(v);
                self.sync_platform_and_save();
                Task::none()
            }
            Message::SetAiProvider(provider) => {
                let default_model = default_model_for_provider(&provider);
                let default_ep = default_endpoint_for_provider(&provider);
                let has_key = has_api_key(&provider);
                let ai = &mut self.store.active_profile_mut().ai;
                ai.switch_provider(provider.clone(), default_model, default_ep);
                ai.has_api_key = has_key;
                self.ai_api_key_input.clear();
                self.ai_test_feedback = None;
                self.persist_store();
                if provider == "ollama" && self.ollama_models.is_empty() {
                    return self.update(Message::RefreshOllamaModels);
                }
                Task::none()
            }
            Message::SetAiModel(m) => {
                let ai = &mut self.store.active_profile_mut().ai;
                ai.model = m;
                ai.sync_active_slot();
                self.schedule_ai_debounced_save()
            }
            Message::SetAiEndpoint(ep) => {
                let ai = &mut self.store.active_profile_mut().ai;
                ai.endpoint_url = ep;
                ai.sync_active_slot();
                self.schedule_ai_debounced_save()
            }
            Message::SetChatGptWebUrlPrefill(v) => {
                self.store.active_profile_mut().ai.chatgpt_web_url_prefill = v;
                self.persist_store();
                Task::none()
            }
            Message::AiDebouncedSave(seq) => {
                if self.ai_save_seq == seq {
                    self.persist_store();
                }
                Task::none()
            }
            Message::AiApiKeyInputChanged(k) => {
                self.ai_api_key_input = k;
                Task::none()
            }
            Message::SaveAiApiKey => {
                let is_vi = self.ui_is_vi();
                let provider = self.active_profile().ai.provider.clone();
                let secret = self.ai_api_key_input.trim().to_string();
                if secret.is_empty() {
                    return self.show_toast(
                        ToastTone::Warn,
                        tr(
                            is_vi,
                            "Vui lòng nhập API Key trước khi lưu.",
                            "Please enter an API key before saving.",
                        ),
                    );
                }
                match save_api_key(&provider, &secret) {
                    Ok(()) => {
                        self.store.active_profile_mut().ai.has_api_key = true;
                        self.ai_api_key_input.clear();
                        self.persist_store();
                        self.show_toast(
                            ToastTone::Ok,
                            tr(
                                is_vi,
                                "Đã mã hoá và lưu API Key vào Windows Credential Manager.",
                                "Encrypted and saved API key to Windows Credential Manager.",
                            ),
                        )
                    }
                    Err(e) => self.show_toast(ToastTone::Err, e.to_localized_string(is_vi)),
                }
            }
            Message::DeleteAiApiKey => {
                let is_vi = self.ui_is_vi();
                let provider = self.active_profile().ai.provider.clone();
                match delete_api_key(&provider) {
                    Ok(()) => {
                        self.store.active_profile_mut().ai.has_api_key = false;
                        self.persist_store();
                        self.show_toast(
                            ToastTone::Info,
                            tr(
                                is_vi,
                                "Đã xoá API Key khỏi Windows Vault.",
                                "Removed API key from Windows Vault.",
                            ),
                        )
                    }
                    Err(e) => self.show_toast(ToastTone::Err, e.to_localized_string(is_vi)),
                }
            }
            Message::TestAiConnection => {
                let is_vi = self.ui_is_vi();
                let ai = self.active_profile().ai.clone();
                if matches!(ai.provider.as_str(), "openai" | "ollama" | "gemini")
                    && !ai.endpoint_url.trim().is_empty()
                    && let Err(e) =
                        validate_ai_endpoint_url(&ai.endpoint_url, ai.provider == "ollama")
                {
                    self.ai_test_feedback = Some((false, e.to_localized_string(is_vi)));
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
                            .map(|r| {
                                if is_vi {
                                    format!("Kết nối thành công ({} ms) · {}", r.elapsed_ms, r.model)
                                } else {
                                    format!("Connected ({} ms) · {}", r.elapsed_ms, r.model)
                                }
                            })
                            .map_err(|e| e.to_localized_string(is_vi))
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
            Message::RefreshOllamaModels => {
                if self.ollama_scanning {
                    return Task::none();
                }
                self.ollama_scanning = true;
                let is_vi = self.ui_is_vi();
                let ep = self.active_profile().ai.endpoint_url.clone();
                Task::perform(
                    async move {
                        list_ollama_models(&ep)
                            .await
                            .map_err(|e| e.to_localized_string(is_vi))
                    },
                    Message::OllamaModelsLoaded,
                )
            }
            Message::OllamaModelsLoaded(res) => {
                self.ollama_scanning = false;
                match res {
                    Ok(models) => {
                        let is_vi = self.ui_is_vi();
                        let count = models.len();
                        self.ollama_models = models;
                        if count == 0 {
                            return self.show_toast(
                                ToastTone::Warn,
                                tr(
                                    is_vi,
                                    "Ollama đang chạy nhưng chưa kéo model nào (chạy `ollama pull qwen2.5:7b`).",
                                    "Ollama is running but no models are installed (run `ollama pull qwen2.5:7b`).",
                                ),
                            );
                        }
                        self.show_toast(
                            ToastTone::Ok,
                            if is_vi {
                                format!("Đã quét thấy {count} model Ollama đang có sẵn.")
                            } else {
                                format!("Found {count} local Ollama model(s).")
                            },
                        )
                    }
                    Err(e) => self.show_toast(ToastTone::Warn, e),
                }
            }
            Message::SelectOllamaModel(model) => {
                let is_vi = self.ui_is_vi();
                let ai = &mut self.store.active_profile_mut().ai;
                ai.model = model.clone();
                ai.sync_active_slot();
                self.persist_store();
                self.show_toast(
                    ToastTone::Ok,
                    if is_vi {
                        format!("Đã chọn model Ollama: {model}")
                    } else {
                        format!("Selected Ollama model: {model}")
                    },
                )
            }
            Message::AiPresetNameChanged(s) => {
                self.ai_preset_name_input = s;
                Task::none()
            }
            Message::AiPresetInstrChanged(s) => {
                self.ai_preset_instr_input = s;
                Task::none()
            }
            Message::AddAiPreset => {
                let is_vi = self.ui_is_vi();
                let name = self.ai_preset_name_input.trim().to_string();
                let instruction = self.ai_preset_instr_input.trim().to_string();
                if name.is_empty() || instruction.is_empty() {
                    return self.show_toast(
                        ToastTone::Warn,
                        tr(
                            is_vi,
                            "Hãy nhập cả tên Preset và câu lệnh hướng dẫn cho AI.",
                            "Please enter both a preset name and an AI instruction.",
                        ),
                    );
                }
                let id = format!("preset_{}", chrono::Local::now().timestamp_millis());
                self.store
                    .active_profile_mut()
                    .ai
                    .presets
                    .push(AiPromptPreset {
                        id,
                        name: name.clone(),
                        instruction,
                    });
                self.ai_preset_name_input.clear();
                self.ai_preset_instr_input.clear();
                self.persist_store();
                self.show_toast(
                    ToastTone::Ok,
                    if is_vi {
                        format!("Đã lưu Preset AI \"{name}\".")
                    } else {
                        format!("Saved AI preset \"{name}\".")
                    },
                )
            }
            Message::DeleteAiPreset(id) => {
                self.store
                    .active_profile_mut()
                    .ai
                    .presets
                    .retain(|p| p.id != id);
                self.persist_store();
                Task::none()
            }
            Message::RefreshCliStatus => Task::perform(
                async {
                    tokio::task::spawn_blocking(detect_cli_status)
                        .await
                        .unwrap_or_default()
                },
                Message::CliStatusLoaded,
            ),
            Message::CliStatusLoaded(status) => {
                self.cli_status = status;
                Task::none()
            }
            Message::LaunchCliLogin(provider) => {
                let is_vi = self.ui_is_vi();
                match launch_cli_login_terminal_localized(&provider, is_vi) {
                    Ok(()) => self.show_toast(
                        ToastTone::Ok,
                        tr(
                            is_vi,
                            "Đã mở cửa sổ Terminal (quyền Standard User) để đăng nhập CLI OAuth.",
                            "Opened Standard User terminal window for CLI OAuth sign-in.",
                        ),
                    ),
                    Err(e) => self.show_toast(ToastTone::Err, e),
                }
            }
            Message::OpenAiBar => self.open_ai_bar_with_capture(None),
            Message::AiBarCapturedAndOpen(cap) => self.open_ai_bar_with_capture(Some(cap)),
            Message::CloseAiBar => self.close_ai_bar_window_ex(true),
            Message::AiBarSourceAction(action) => {
                self.ai_bar_source_content.perform(action);
                Task::none()
            }
            Message::AiBarResultAction(action) => {
                self.ai_bar_result_content.perform(action);
                if self.ai_bar_result.is_some() {
                    self.ai_bar_result =
                        Some(editor_text_trimmed_end_nl(&self.ai_bar_result_content));
                }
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
            Message::AiBarStreamDelta(seq, delta) => {
                if seq != self.ai_bar_request_seq || !self.ai_bar_busy {
                    return Task::none();
                }
                // Append to lightweight String buffer during streaming (avoids O(N^2) text_editor rebuilds — `P2-08`)
                let buf = self.ai_bar_result.get_or_insert_with(String::new);
                buf.push_str(&delta);
                Task::none()
            }
            Message::AiBarStreamFinished(seq, res) => {
                if seq != self.ai_bar_request_seq {
                    return Task::none();
                }
                self.ai_bar_busy = false;
                self.ai_bar_cancel = None;
                let is_vi = self.ui_is_vi();
                match res {
                    Ok((text_out, ms)) => {
                        self.ai_bar_result_content = text_editor::Content::with_text(&text_out);
                        self.ai_bar_result = Some(text_out.clone());
                        self.ai_bar_elapsed_ms = Some(ms);
                        self.ai_bar_error = None;
                        let label = self
                            .ai_bar_last_action
                            .as_ref()
                            .map(|a| action_short_label(a, is_vi))
                            .unwrap_or_else(|| "AI".to_string());
                        self.ai_bar_history.insert(0, (label, text_out));
                        self.ai_bar_history.truncate(10);
                    }
                    Err(e) => {
                        self.ai_bar_error = Some(e);
                    }
                }
                Task::none()
            }
            Message::AiBarCancel => {
                if let Some(tok) = self.ai_bar_cancel.take() {
                    tok.cancel();
                }
                self.ai_bar_request_seq = self.ai_bar_request_seq.wrapping_add(1);
                self.ai_bar_busy = false;
                self.ai_bar_error = Some(
                    tr(self.ui_is_vi(), "Đã huỷ yêu cầu AI.", "AI request cancelled.").to_string(),
                );
                Task::none()
            }
            Message::AiBarRetry => {
                if let Some(action) = self.ai_bar_last_action.clone() {
                    return self.run_ai_bar_action(action);
                }
                Task::none()
            }
            Message::AiBarClearResult => {
                self.ai_bar_result = None;
                self.ai_bar_result_content = text_editor::Content::new();
                self.ai_bar_elapsed_ms = None;
                self.ai_bar_error = None;
                self.ai_bar_web_handoff = None;
                self.ai_bar_copied_feedback = false;
                Task::none()
            }
            Message::AiBarRestoreHistory(idx) => {
                if let Some((_, output)) = self.ai_bar_history.get(idx).cloned() {
                    self.ai_bar_result_content = text_editor::Content::with_text(&output);
                    self.ai_bar_result = Some(output);
                    self.ai_bar_error = None;
                    self.ai_bar_web_handoff = None;
                }
                Task::none()
            }
            Message::AiBarCommitResult => {
                let output = editor_text_trimmed_end_nl(&self.ai_bar_result_content);
                if output.is_empty() {
                    return Task::none();
                }
                let target = self.ai_bar_target_hwnd;
                // Pass `should_refocus = false` so `close_ai_bar_window_ex` doesn't race `commit_inline_replacement` (`BUG-19`).
                let close_task = self.close_ai_bar_window_ex(false);
                if target != 0 {
                    let fallback = output.clone();
                    let commit_task = Task::perform(
                        async move {
                            tokio::time::sleep(Duration::from_millis(60)).await;
                            let ok = tokio::task::spawn_blocking(move || {
                                commit_inline_replacement(target, &output)
                            })
                            .await
                            .unwrap_or(false);
                            (ok, fallback)
                        },
                        |(ok, fallback_text)| Message::AiBarCommitFinished { ok, fallback_text },
                    );
                    Task::batch([close_task, commit_task])
                } else {
                    let _ = write_clipboard_text(&output);
                    close_task
                }
            }
            Message::AiBarCommitFinished { ok, fallback_text } => {
                if !ok && !fallback_text.is_empty() {
                    let _ = write_clipboard_text(&fallback_text);
                    let is_vi = self.ui_is_vi();
                    return self.show_toast(
                        ToastTone::Warn,
                        tr(
                            is_vi,
                            "Không thể tự chèn vào ứng dụng đích (UIPI/cửa sổ đã đóng) — kết quả AI đã lưu sẵn vào Clipboard, hãy bấm Ctrl+V.",
                            "Could not auto-paste into target window (UIPI/closed) — AI result copied to Clipboard; press Ctrl+V to paste.",
                        ),
                    );
                }
                Task::none()
            }
            Message::AiBarCopyResult => {
                let output = editor_text_trimmed_end_nl(&self.ai_bar_result_content);
                if !output.is_empty() {
                    let _ = write_clipboard_text(&output);
                    self.ai_bar_copied_feedback = true;
                    return Task::perform(
                        async {
                            tokio::time::sleep(Duration::from_millis(1800)).await;
                        },
                        |()| Message::AiBarClearCopiedBadge,
                    );
                }
                Task::none()
            }
            Message::AiBarClearCopiedBadge => {
                self.ai_bar_copied_feedback = false;
                Task::none()
            }
            Message::AiBarCommitClipboardWeb => {
                let is_vi = self.ui_is_vi();
                let clip = read_clipboard_text().unwrap_or_default();
                if clip.trim().is_empty() {
                    self.ai_bar_error = Some(
                        tr(
                            is_vi,
                            "Clipboard đang trống — hãy nhấn Copy câu trả lời trên trình duyệt trước.",
                            "Clipboard is empty — copy the AI answer in your browser first.",
                        )
                        .to_string(),
                    );
                    return Task::none();
                }
                // Guard against pasting our own prompt back if user forgot to copy AI's answer (`BUG-19`).
                if self
                    .ai_bar_last_web_prompt
                    .as_deref()
                    .is_some_and(|p| p.trim() == clip.trim())
                {
                    self.ai_bar_error = Some(
                        tr(
                            is_vi,
                            "Clipboard vẫn đang chứa prompt gốc của MinKey — hãy sao chép câu trả lời từ AI trên trình duyệt trước khi dán!",
                            "Clipboard still contains MinKey's prompt — copy the AI's reply in your browser before pasting!",
                        )
                        .to_string(),
                    );
                    return Task::none();
                }
                let target = self.ai_bar_target_hwnd;
                let close_task = self.close_ai_bar_window_ex(false);
                if target != 0 {
                    let fallback = clip.clone();
                    let commit_task = Task::perform(
                        async move {
                            tokio::time::sleep(Duration::from_millis(60)).await;
                            let ok = tokio::task::spawn_blocking(move || {
                                commit_inline_replacement(target, &clip)
                            })
                            .await
                            .unwrap_or(false);
                            (ok, fallback)
                        },
                        |(ok, fallback_text)| Message::AiBarCommitFinished { ok, fallback_text },
                    );
                    Task::batch([close_task, commit_task])
                } else {
                    close_task
                }
            }

            /* ---------------- Theme, Accent, Performance ---------------- */
            Message::SetTheme(theme) => {
                self.store.ui_theme = normalize_ui_theme(&theme);
                self.windows_uses_light = query_windows_apps_use_light_theme();
                self.refresh_backdrop();
                self.sync_hud_prefs();
                self.persist_store();
                self.apply_dwm_style_all()
            }
            Message::ToggleTheme => {
                let next = match self.store.ui_theme.as_str() {
                    "dark" => "light",
                    "light" => "system",
                    _ => "dark",
                };
                self.update(Message::SetTheme(next.to_string()))
            }
            Message::SetLanguage(lang) => {
                self.store.ui_language = normalize_ui_language(&lang);
                let is_vi = self.ui_is_vi();
                self.new_app_rule.is_vi = is_vi;
                self.conv_source.is_vi = is_vi;
                self.conv_target.is_vi = is_vi;
                self.conv_case.is_vi = is_vi;
                self.shared.set_ui_is_vi(is_vi);
                set_startup_ui_is_vi(is_vi);
                crate::updater::set_updater_ui_is_vi(is_vi);
                self.diagnostics_log_text = diagnostics::read_recent_logs_localized(40, is_vi);
                self.persist_store();
                self.show_toast(
                    ToastTone::Ok,
                    tr(
                        is_vi,
                        "Đã chuyển ngôn ngữ sang Tiếng Việt.",
                        "Switched interface language to English.",
                    ),
                )
            }
            Message::ToggleLanguage => {
                let next = if self.ui_is_vi() { "en" } else { "vi" };
                self.update(Message::SetLanguage(next.to_string()))
            }
            Message::SetAccent(acc) => {
                self.store.ui_accent = normalize_ui_accent(acc.as_str());
                self.refresh_backdrop();
                self.sync_hud_prefs();
                self.persist_store();
                Task::none()
            }
            Message::SetPerformanceMode(mode) => {
                let is_vi = self.ui_is_vi();
                self.store.performance_mode = normalize_performance_mode(&mode);
                if self.store.performance_mode != "lite" {
                    diagnostics::clear_gpu_fallback_flag();
                }
                self.refresh_backdrop();
                self.sync_hud_prefs();
                self.persist_store();
                let dwm_task = self.apply_dwm_style_all();
                if self.renderer_restart_needed() {
                    let msg = if self.is_lite() {
                        tr(
                            is_vi,
                            "Đã chọn Siêu nhẹ — khởi động lại nhanh trong Hệ thống để chuyển hẳn sang CPU (0 MB VRAM).",
                            "Lite mode selected — restart from System to switch fully to CPU (0 MB VRAM).",
                        )
                    } else {
                        tr(
                            is_vi,
                            "Đã chọn Đẹp đầy đủ (GPU) — khởi động lại nhanh trong Hệ thống để bật tăng tốc GPU.",
                            "Full GPU mode selected — restart from System to enable GPU acceleration.",
                        )
                    };
                    let toast_task = self.show_toast(ToastTone::Info, msg);
                    return Task::batch([dwm_task, toast_task]);
                }
                dwm_task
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
                let is_vi = self.ui_is_vi();
                let Ok(exe) = std::env::current_exe() else {
                    return self.show_toast(
                        ToastTone::Err,
                        tr(
                            is_vi,
                            "Không xác định được đường dẫn thực thi của MinKey.",
                            "Cannot determine MinKey executable path.",
                        ),
                    );
                };
                if !self.is_lite() {
                    diagnostics::clear_gpu_fallback_flag();
                }
                self.persist_store();
                self.shutdown_platform_service();
                // Explicitly remove `ICED_BACKEND` so child inherits clean renderer selection (`BUG-03`).
                match std::process::Command::new(exe)
                    .env_remove("ICED_BACKEND")
                    .args(["--relaunch", "--no-elevate"])
                    .spawn()
                {
                    Ok(_) => iced::exit(),
                    Err(e) => {
                        diagnostics::log_line("ERROR", &format!("RelaunchForRenderer failed: {e}"));
                        self.ensure_platform_service_running();
                        self.show_toast(
                            ToastTone::Err,
                            if is_vi {
                                format!("Không thể khởi động lại MinKey: {e}")
                            } else {
                                format!("Failed to restart MinKey: {e}")
                            },
                        )
                    }
                }
            }

            /* ---------------- Charset Converter ---------------- */
            Message::ConvSourceChanged(cs) => {
                self.conv_source = cs;
                self.conv_detected_hint = None;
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
            Message::ConvInputAction(action) => {
                self.conv_input_content.perform(action);
                Task::none()
            }
            Message::ConvOutputAction(action) => {
                // Allow selection & copy inside output editor (`FEAT-13`).
                self.conv_output_content.perform(action);
                Task::none()
            }
            Message::ConvAutoDetect => {
                let is_vi = self.ui_is_vi();
                let raw = editor_text_trimmed_end_nl(&self.conv_input_content);
                if raw.trim().is_empty() {
                    return self.show_toast(
                        ToastTone::Warn,
                        tr(
                            is_vi,
                            "Hãy dán văn bản vào ô gốc trước khi nhận diện bảng mã.",
                            "Paste text into the source box before auto-detecting charset.",
                        ),
                    );
                }
                let detected = detect_charset(&raw);
                self.conv_source = CharsetOpt::new(detected, is_vi);
                if detected != Charset::Unicode {
                    self.conv_target = CharsetOpt::new(Charset::Unicode, is_vi);
                }
                let hint = if is_vi {
                    format!("Đã nhận diện bảng mã nguồn: {}", charset_label(detected, true))
                } else {
                    format!("Detected source charset: {}", charset_label(detected, false))
                };
                self.conv_detected_hint = Some(hint.clone());
                self.show_toast(ToastTone::Ok, hint)
            }
            Message::ConvRun => {
                let raw = editor_text_trimmed_end_nl(&self.conv_input_content);
                let out = convert_text(
                    &raw,
                    self.conv_source.value,
                    self.conv_target.value,
                    self.conv_strip_diacritics,
                    self.conv_case.value,
                );
                self.conv_output_content = text_editor::Content::with_text(&out);
                Task::none()
            }
            Message::ConvPasteAndRun => {
                let is_vi = self.ui_is_vi();
                let clip = read_clipboard_text().unwrap_or_default();
                if clip.trim().is_empty() {
                    return self.show_toast(
                        ToastTone::Warn,
                        tr(is_vi, "Clipboard đang trống.", "Clipboard is empty."),
                    );
                }
                let detected = detect_charset(&clip);
                if detected != Charset::Unicode {
                    self.conv_source = CharsetOpt::new(detected, is_vi);
                    self.conv_target = CharsetOpt::new(Charset::Unicode, is_vi);
                    self.conv_detected_hint = Some(format!(
                        "{}: {}",
                        tr(is_vi, "Tự nhận diện", "Auto-detected"),
                        charset_label(detected, is_vi)
                    ));
                }
                self.conv_input_content = text_editor::Content::with_text(&clip);
                let out = convert_text(
                    &clip,
                    self.conv_source.value,
                    self.conv_target.value,
                    self.conv_strip_diacritics,
                    self.conv_case.value,
                );
                self.conv_output_content = text_editor::Content::with_text(&out);
                if !out.is_empty() {
                    let _ = write_clipboard_text(&out);
                    return self.show_toast(
                        ToastTone::Ok,
                        tr(
                            is_vi,
                            "Đã tự nhận diện, chuyển mã Clipboard và sao chép lại kết quả.",
                            "Auto-detected, converted clipboard, and copied result.",
                        ),
                    );
                }
                Task::none()
            }
            Message::QuickConvertClipboardNow => self.perform_quick_convert_clipboard(),
            Message::SetPreserveRtfClipboard(v) => {
                self.store.preserve_rtf_clipboard = v;
                self.persist_store();
                Task::none()
            }
            Message::ConvCopyOutput => {
                let is_vi = self.ui_is_vi();
                let out = editor_text_trimmed_end_nl(&self.conv_output_content);
                if !out.is_empty() {
                    let _ = write_clipboard_text(&out);
                    return self.show_toast(
                        ToastTone::Ok,
                        tr(
                            is_vi,
                            "Đã sao chép kết quả chuyển mã.",
                            "Copied converted text to clipboard.",
                        ),
                    );
                }
                Task::none()
            }
            Message::ConvClear => {
                self.conv_input_content = text_editor::Content::new();
                self.conv_output_content = text_editor::Content::new();
                self.conv_detected_hint = None;
                Task::none()
            }

            /* ---------------- Profiles ---------------- */
            Message::SwitchProfile(id) => {
                let is_vi = self.ui_is_vi();
                if self.store.profiles.iter().any(|p| p.id == id) {
                    self.store.active_profile_id = id;
                    self.profile_confirm_delete = None;
                    let prof = self.store.active_profile().clone();
                    self.shared.update_engine_config(prof.engine);
                    self.shared.update_platform_settings(prof.platform);
                    self.shared.set_snippets(prof.snippets);
                    self.shared.set_ai_hotkey_enabled(prof.ai.enabled);
                    let has_key = has_api_key(&prof.ai.provider);
                    self.store.active_profile_mut().ai.has_api_key = has_key;
                    self.sync_tray_profiles();
                    self.persist_store();
                    return self.show_toast(
                        ToastTone::Ok,
                        if is_vi {
                            format!("Đã chuyển sang hồ sơ \"{}\".", prof.name)
                        } else {
                            format!("Switched to profile \"{}\".", prof.name)
                        },
                    );
                }
                Task::none()
            }
            Message::NewProfileNameChanged(n) => {
                self.new_profile_name = n;
                Task::none()
            }
            Message::CreateProfile => {
                let is_vi = self.ui_is_vi();
                let name = self.new_profile_name.trim().to_string();
                if name.is_empty() {
                    return self.show_toast(
                        ToastTone::Warn,
                        tr(is_vi, "Hãy nhập tên hồ sơ mới.", "Please enter a new profile name."),
                    );
                }
                let id = format!("profile_{}", chrono::Local::now().timestamp_millis());
                let mut cloned = self.store.active_profile().clone();
                cloned.id = id.clone();
                cloned.name = name.clone();
                self.store.profiles.push(cloned);
                self.store.active_profile_id = id;
                self.new_profile_name.clear();
                self.sync_tray_profiles();
                self.persist_store();
                self.show_toast(
                    ToastTone::Ok,
                    if is_vi {
                        format!("Đã tạo hồ sơ \"{name}\".")
                    } else {
                        format!("Created profile \"{name}\".")
                    },
                )
            }
            Message::RequestDeleteProfile(id) => {
                self.profile_confirm_delete = Some(id);
                Task::none()
            }
            Message::CancelDeleteProfile => {
                self.profile_confirm_delete = None;
                Task::none()
            }
            Message::DeleteProfile(id) => {
                let is_vi = self.ui_is_vi();
                self.profile_confirm_delete = None;
                if self.store.profiles.len() <= 1 {
                    return self.show_toast(
                        ToastTone::Warn,
                        tr(
                            is_vi,
                            "Phải giữ lại ít nhất 1 hồ sơ.",
                            "At least one profile must remain.",
                        ),
                    );
                }
                self.store.profiles.retain(|p| p.id != id);
                if self.store.active_profile_id == id {
                    let first_id = self.store.profiles[0].id.clone();
                    return self.update(Message::SwitchProfile(first_id));
                }
                self.sync_tray_profiles();
                self.persist_store();
                self.show_toast(
                    ToastTone::Info,
                    tr(is_vi, "Đã xoá hồ sơ thành công.", "Profile deleted."),
                )
            }
            Message::ExportProfileRequested => {
                let is_vi = self.ui_is_vi();
                let json = serde_json::to_string_pretty(&self.store).unwrap_or_default();
                Task::perform(
                    async move {
                        let handle = rfd::AsyncFileDialog::new()
                            .set_title(tr(
                                is_vi,
                                "Xuất bản sao lưu cấu hình MinKey",
                                "Export MinKey Configuration Backup",
                            ))
                            .set_file_name("minkey_backup.minkey.json")
                            .add_filter("MinKey Backup", &["json"])
                            .save_file()
                            .await;
                        let Some(file) = handle else {
                            return Err(String::new());
                        };
                        file.write(json.as_bytes()).await.map_err(|e| {
                            if is_vi {
                                format!("Lỗi ghi tệp sao lưu: {e}")
                            } else {
                                format!("Failed writing backup file: {e}")
                            }
                        })?;
                        Ok(tr(
                            is_vi,
                            "Đã xuất tệp sao lưu hồ sơ MinKey thành công.",
                            "Exported MinKey profile backup successfully.",
                        )
                        .to_string())
                    },
                    Message::ExportProfileFinished,
                )
            }
            Message::ExportProfileFinished(res) => match res {
                Ok(msg) => self.show_toast(ToastTone::Ok, msg),
                Err(e) if !e.is_empty() => self.show_toast(ToastTone::Err, e),
                Err(_) => Task::none(),
            },
            Message::ImportProfileRequested => {
                let is_vi = self.ui_is_vi();
                Task::perform(
                    async move {
                        let handle = rfd::AsyncFileDialog::new()
                            .set_title(tr(
                                is_vi,
                                "Nhập tệp cấu hình MinKey (.minkey.json)",
                                "Import MinKey Configuration (.minkey.json)",
                            ))
                            .add_filter("MinKey Backup", &["json"])
                            .pick_file()
                            .await;
                        let Some(file) = handle else {
                            return Err(String::new());
                        };
                        let bytes = file.read().await;
                        if bytes.len() > 5 * 1024 * 1024 {
                            return Err(tr(
                                is_vi,
                                "Tệp sao lưu vượt quá 5 MB.",
                                "Backup file exceeds 5 MB.",
                            )
                            .to_string());
                        }
                        String::from_utf8(bytes).map_err(|_| {
                            tr(
                                is_vi,
                                "Tệp sao lưu không phải UTF-8 hợp lệ.",
                                "Backup file is not valid UTF-8.",
                            )
                            .to_string()
                        })
                    },
                    Message::ImportProfileLoaded,
                )
            }
            Message::ImportProfileLoaded(res) => match res {
                Ok(raw) => match serde_json::from_str::<PersistentStore>(&raw) {
                    Ok(mut parsed) if !parsed.profiles.is_empty() => {
                        parsed.sanitize_and_deduplicate();
                        for prof in &mut parsed.profiles {
                            prof.ai.has_api_key = has_api_key(&prof.ai.provider);
                        }
                        self.store = parsed;
                        let active = self.store.active_profile().clone();
                        self.shared.update_engine_config(active.engine);
                        self.shared.update_platform_settings(active.platform);
                        self.shared.set_snippets(active.snippets);
                        self.shared.set_ai_hotkey_enabled(active.ai.enabled);
                        let is_vi = self.ui_is_vi();
                        self.new_app_rule.is_vi = is_vi;
                        self.conv_source.is_vi = is_vi;
                        self.conv_target.is_vi = is_vi;
                        self.conv_case.is_vi = is_vi;
                        self.shared.set_ui_is_vi(is_vi);
                        set_startup_ui_is_vi(is_vi);
                        crate::updater::set_updater_ui_is_vi(is_vi);
                        self.sync_tray_profiles();
                        self.refresh_backdrop();
                        self.sync_hud_prefs();
                        self.persist_store();
                        let toast_task = self.show_toast(
                            ToastTone::Ok,
                            tr(
                                is_vi,
                                "Đã khôi phục cấu hình MinKey thành công.",
                                "Restored MinKey configuration successfully.",
                            ),
                        );
                        Task::batch([toast_task, self.apply_dwm_style_all()])
                    }
                    _ => {
                        let is_vi = self.ui_is_vi();
                        self.show_toast(
                            ToastTone::Err,
                            tr(
                                is_vi,
                                "Tệp JSON không đúng định dạng cấu hình MinKey.",
                                "JSON file is not a valid MinKey configuration backup.",
                            ),
                        )
                    }
                },
                Err(e) if !e.is_empty() => self.show_toast(ToastTone::Err, e),
                Err(_) => Task::none(),
            },

            /* ---------------- Windows, Portable Config, Diagnostics & Updates ---------------- */
            Message::AutoStartStatusLoaded(status) => {
                self.autostart = status;
                self.autostart_busy = false;
                Task::none()
            }
            Message::AutoStartApplyFinished { ok_msg, result } => {
                self.autostart_busy = false;
                match result {
                    Ok(status) => {
                        self.autostart = status;
                        if !ok_msg.is_empty() {
                            return self.show_toast(ToastTone::Ok, ok_msg);
                        }
                        Task::none()
                    }
                    Err(e) => self.show_toast(ToastTone::Err, e),
                }
            }
            Message::ToggleAutoStart(enabled) => {
                let is_vi = self.ui_is_vi();
                let msg = if enabled {
                    tr(
                        is_vi,
                        "Đã bật tự khởi động cùng Windows.",
                        "Enabled launch at Windows startup.",
                    )
                } else {
                    tr(
                        is_vi,
                        "Đã tắt tự khởi động cùng Windows.",
                        "Disabled launch at Windows startup.",
                    )
                };
                self.apply_autostart_async(enabled, msg)
            }
            Message::SetStartMinimized(v) => {
                self.store.start_minimized_to_tray = v;
                self.persist_store();
                if self.autostart.enabled {
                    return self.apply_autostart_async(true, "");
                }
                Task::none()
            }
            Message::SetAutoElevate(v) => {
                let is_vi = self.ui_is_vi();
                self.store.auto_elevate_admin = v;
                self.persist_store();
                if v && !can_use_elevated_auto_start() {
                    return self.show_toast(
                        ToastTone::Warn,
                        tr(
                            is_vi,
                            "Chỉ hỗ trợ nâng quyền tự động khi cài đặt trong Program Files (bản Portable chạy quyền Standard để bảo mật).",
                            "Auto-elevation is only supported when installed in Program Files (Portable runs as Standard User for security).",
                        ),
                    );
                }
                if self.autostart.enabled {
                    return self.apply_autostart_async(
                        true,
                        tr(
                            is_vi,
                            "Đã cập nhật quyền tác vụ khởi động Windows.",
                            "Updated Windows startup task privilege level.",
                        ),
                    );
                }
                Task::none()
            }
            Message::SyncAutoStartNow => {
                let is_vi = self.ui_is_vi();
                self.apply_autostart_async(
                    true,
                    tr(
                        is_vi,
                        "Đã đồng bộ tác vụ khởi động Windows.",
                        "Synchronized Windows startup task.",
                    ),
                )
            }
            Message::RelaunchAsAdmin => {
                self.persist_store();
                self.shutdown_platform_service();
                match request_relaunch_as_admin() {
                    Ok(()) => iced::exit(),
                    Err(e) => {
                        // Recover cleanly if user cancelled UAC — zero zombie state (`BUG-02`)!
                        self.ensure_platform_service_running();
                        self.show_toast(ToastTone::Warn, e)
                    }
                }
            }
            Message::TogglePortableLocalConfig(enable) => {
                let is_vi = self.ui_is_vi();
                match set_portable_local_config_mode_localized(enable, &self.store, is_vi) {
                    Ok(path) => {
                        self.portable_local_config = enable;
                        self.show_toast(
                            ToastTone::Ok,
                            if enable {
                                if is_vi {
                                    format!("Đã bật lưu cấu hình Portable cạnh .exe ({})", path.display())
                                } else {
                                    format!("Enabled Portable config next to .exe ({})", path.display())
                                }
                            } else if is_vi {
                                format!("Đã chuyển lại lưu cấu hình trong AppData ({})", path.display())
                            } else {
                                format!("Switched config storage back to AppData ({})", path.display())
                            },
                        )
                    }
                    Err(e) => self.show_toast(ToastTone::Err, e),
                }
            }
            Message::RefreshDiagnosticLogs => {
                let is_vi = self.ui_is_vi();
                self.diagnostics_log_text = diagnostics::read_recent_logs_localized(60, is_vi);
                self.show_toast(
                    ToastTone::Info,
                    tr(is_vi, "Đã làm mới nhật ký chẩn đoán.", "Diagnostic log refreshed."),
                )
            }
            Message::ClearDiagnosticLogs => {
                let is_vi = self.ui_is_vi();
                diagnostics::clear_logs();
                self.diagnostics_log_text = diagnostics::read_recent_logs_localized(60, is_vi);
                self.show_toast(
                    ToastTone::Info,
                    tr(is_vi, "Đã xoá tệp nhật ký chẩn đoán.", "Cleared diagnostic logs."),
                )
            }
            Message::ExportDiagnosticReport => {
                let is_vi = self.ui_is_vi();
                let mut report = diagnostics::build_diagnostic_report(
                    &self.hw_profile,
                    self.is_admin,
                    self.is_portable,
                    self.portable_local_config,
                    self.launch_renderer_is_lite,
                    &self.autostart,
                    self.shared.hook_reinstall_count(),
                    self.shared.stuck_mod_recoveries(),
                    self.last_latency_us,
                );
                report.push_str(&format!(
                    "\n=== Typing Stats ===\nVietnamese words: {}\nEnglish restores: {}\nSnippet expansions: {}\nCharacters saved: {}\n",
                    self.store.typing_stats.vietnamese_words,
                    self.store.typing_stats.english_restores,
                    self.store.typing_stats.snippet_expansions,
                    self.store.typing_stats.chars_saved,
                ));
                Task::perform(
                    async move {
                        let handle = rfd::AsyncFileDialog::new()
                            .set_title(tr(
                                is_vi,
                                "Xuất báo cáo chẩn đoán MinKey",
                                "Export MinKey Diagnostic Report",
                            ))
                            .set_file_name("minkey_diagnostic_report.txt")
                            .add_filter("Text Report", &["txt"])
                            .save_file()
                            .await;
                        let Some(file) = handle else {
                            return Err(String::new());
                        };
                        file.write(report.as_bytes()).await.map_err(|e| {
                            if is_vi {
                                format!("Lỗi ghi báo cáo chẩn đoán: {e}")
                            } else {
                                format!("Failed writing diagnostic report: {e}")
                            }
                        })?;
                        Ok(tr(
                            is_vi,
                            "Đã xuất báo cáo chẩn đoán MinKey thành công.",
                            "Exported MinKey diagnostic report successfully.",
                        )
                        .to_string())
                    },
                    Message::DiagnosticReportExported,
                )
            }
            Message::DiagnosticReportExported(res) => match res {
                Ok(msg) => self.show_toast(ToastTone::Ok, msg),
                Err(e) if !e.is_empty() => self.show_toast(ToastTone::Err, e),
                Err(_) => Task::none(),
            },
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
                    self.update_status_msg = Some(
                        tr(
                            self.ui_is_vi(),
                            "Đang kiểm tra GitHub Releases...",
                            "Checking GitHub Releases...",
                        )
                        .to_string(),
                    );
                }
                let skipped = self.store.skipped_update_version.clone();
                Task::perform(
                    async move { check_for_updates(skipped, manual).await },
                    move |result| Message::UpdateCheckFinished { manual, result },
                )
            }
            Message::UpdateCheckFinished { manual, result } => {
                self.checking_update = false;
                let is_vi = self.ui_is_vi();
                match result {
                    Ok(Some(info)) => {
                        let summary = extract_short_summary(&info.release_notes);
                        self.shared.emit(PlatformEvent::UpdateAvailableNotification {
                            version: info.latest_version.clone(),
                            summary,
                            silent: manual,
                        });
                        self.available_update = Some(info.clone());
                        self.update_status_msg = Some(if is_vi {
                            format!("Có bản cập nhật mới v{}!", info.latest_version)
                        } else {
                            format!("Update available: v{}!", info.latest_version)
                        });
                        if manual {
                            self.update_modal_open = true;
                        }
                        Task::none()
                    }
                    Ok(None) => {
                        if manual {
                            self.update_status_msg = Some(if is_vi {
                                format!(
                                    "Bạn đang dùng phiên bản mới nhất (v{}).",
                                    env!("CARGO_PKG_VERSION")
                                )
                            } else {
                                format!(
                                    "You are on the latest version (v{}).",
                                    env!("CARGO_PKG_VERSION")
                                )
                            });
                            return self.show_toast(
                                ToastTone::Ok,
                                tr(
                                    is_vi,
                                    "MinKey đã là phiên bản mới nhất.",
                                    "MinKey is already up to date.",
                                ),
                            );
                        }
                        Task::none()
                    }
                    Err(e) => {
                        diagnostics::log_line("WARN", &format!("Update check failed: {e}"));
                        if manual {
                            self.update_status_msg = Some(e.clone());
                            return self.show_toast(ToastTone::Err, e);
                        }
                        Task::none()
                    }
                }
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
                let is_vi = self.ui_is_vi();
                self.update_installing = true;
                self.update_error = None;
                self.update_progress = Some(UpdateProgress {
                    downloaded_bytes: 0,
                    total_bytes: None,
                    percent: 0.0,
                    message: Some(
                        tr(
                            is_vi,
                            "Đang chuẩn bị tải gói cập nhật...",
                            "Preparing to download update package...",
                        )
                        .to_string(),
                    ),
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
                                        downloaded_bytes: 0,
                                        total_bytes: None,
                                        percent: 100.0,
                                        message: Some(
                                            tr(
                                                is_vi,
                                                "Chữ ký Ed25519 hợp lệ! Đang khởi chạy cập nhật...",
                                                "Ed25519 signature verified! Launching updater...",
                                            )
                                            .to_string(),
                                        ),
                                    }))
                                    .await;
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
                self.update_error = Some(e.clone());
                diagnostics::log_line("ERROR", &format!("Update install failed: {e}"));
                // Re-start keyboard hook/tray/mutex if `launch_staged_update` failed or UAC was cancelled (`BUG-02`)!
                self.ensure_platform_service_running();
                Task::none()
            }
            Message::OpenExternalUrl(url) => {
                if let Err(e) = open_url_unelevated(&url) {
                    return self.show_toast(ToastTone::Err, e);
                }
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
                        // Run clipboard capture asynchronously off the UI thread (`BUG-19`).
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
                PlatformEvent::QuickConvertClipboardRequested => {
                    self.perform_quick_convert_clipboard()
                }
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
                    if let Ok(mut snap) = self.sync_stats_snapshot.lock() {
                        *snap = stats.clone();
                    }
                    if self.last_stats_save.elapsed() >= Duration::from_secs(30) {
                        self.last_stats_save = Instant::now();
                        self.persist_store();
                    }
                    Task::none()
                }
                PlatformEvent::TrayQuickAction(action) => match action {
                    TrayQuickAction::QuickConvertClipboard => {
                        self.perform_quick_convert_clipboard()
                    }
                    TrayQuickAction::SwitchProfile { profile_id } => {
                        self.update(Message::SwitchProfile(profile_id))
                    }
                    TrayQuickAction::CheckForUpdates => {
                        let open_task = self.spawn_dashboard_window();
                        let check_task = self.update(Message::CheckUpdatesNow(true));
                        Task::batch([open_task, check_task])
                    }
                    TrayQuickAction::RelaunchAsAdmin => self.update(Message::RelaunchAsAdmin),
                    TrayQuickAction::SetCurrentAppRule { exe_name, rule } => {
                        let is_vi = self.ui_is_vi();
                        self.update(Message::SetPerAppRule(exe_name, AppRuleOpt::new(rule, is_vi)))
                    }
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
                    let is_vi = self.ui_is_vi();
                    diagnostics::log_line(
                        "WARN",
                        &format!("Hook watchdog recovered hook (#{reinstall_count})."),
                    );
                    self.show_toast(
                        ToastTone::Info,
                        if is_vi {
                            format!("Watchdog đã tự khôi phục Hook (lần #{reinstall_count}).")
                        } else {
                            format!("Watchdog automatically recovered keyboard hook (#{reinstall_count}).")
                        },
                    )
                }
                PlatformEvent::HookError { message } => {
                    diagnostics::log_line("ERROR", &format!("Hook error: {message}"));
                    self.show_toast(ToastTone::Err, message)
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
                        self.store.ui_language = "vi".to_string();
                        self.new_app_rule.is_vi = true;
                        self.conv_source.is_vi = true;
                        self.conv_target.is_vi = true;
                        self.conv_case.is_vi = true;
                        self.store.ui_theme = "dark".to_string();
                        self.store.ui_accent = "sapphire".to_string();
                        self.store.active_profile_mut().engine.input_method = InputMethod::Telex;
                        self.store.active_profile_mut().engine.charset = Charset::Unicode;
                        self.store
                            .active_profile_mut()
                            .platform
                            .game_fullscreen_bypass = false;
                        self.refresh_backdrop();
                        self.active_tab = NavTab::Control;
                        self.live_word = "tiếng".to_string();
                        self.live_breakdown = Some(SyllableBreakdown {
                            initial: "t".to_string(),
                            medial: String::new(),
                            nucleus: "iê".to_string(),
                            coda: "ng".to_string(),
                            tone: minkey_core::Tone::Sac,
                        });
                        self.sandbox_text = "Tiếng Việt mượt mà".to_string();
                        self.last_latency_us = 14;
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
                            Message::CapturePreviewSaved("crafted_studio_dark.png".to_string(), s)
                        })
                    }
                    2 => {
                        self.store.ui_theme = "light".to_string();
                        self.refresh_backdrop();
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
                            Message::CapturePreviewSaved("crafted_studio_light.png".to_string(), s)
                        })
                    }
                    4 => {
                        self.store.ui_theme = "dark".to_string();
                        self.store.performance_mode = "lite".to_string();
                        self.refresh_backdrop();
                        self.active_tab = NavTab::Control;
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
                            Message::CapturePreviewSaved("crafted_studio_lite.png".to_string(), s)
                        })
                    }
                    6 => {
                        self.store.ui_theme = "dark".to_string();
                        self.store.performance_mode = "quality".to_string();
                        self.refresh_backdrop();
                        self.active_tab = NavTab::System;
                        self.system_sub_tab = SystemSubTab::PerformanceTheme;
                        self.capture_step = 7;
                        Task::batch([
                            self.apply_dwm_style(dash_id),
                            Task::perform(
                                async { tokio::time::sleep(Duration::from_millis(700)).await },
                                |()| Message::CapturePreviewTick,
                            ),
                        ])
                    }
                    7 => {
                        self.capture_step = 8;
                        window::screenshot(dash_id).map(|s| {
                            Message::CapturePreviewSaved("crafted_studio_system.png".to_string(), s)
                        })
                    }
                    8 => {
                        self.store.ui_language = "en".to_string();
                        self.new_app_rule.is_vi = false;
                        self.conv_source.is_vi = false;
                        self.conv_target.is_vi = false;
                        self.conv_case.is_vi = false;
                        self.store.ui_theme = "dark".to_string();
                        self.store.performance_mode = "quality".to_string();
                        self.refresh_backdrop();
                        self.active_tab = NavTab::Engine;
                        self.capture_step = 9;
                        Task::batch([
                            self.apply_dwm_style(dash_id),
                            Task::perform(
                                async { tokio::time::sleep(Duration::from_millis(350)).await },
                                |()| Message::CapturePreviewTick,
                            ),
                        ])
                    }
                    9 => {
                        self.capture_step = 10;
                        window::screenshot(dash_id).map(|s| {
                            Message::CapturePreviewSaved(
                                "crafted_studio_en_engine.png".to_string(),
                                s,
                            )
                        })
                    }
                    10 => {
                        self.capture_step = 11;
                        Task::batch([
                            operation::snap_to(
                                iced::widget::Id::new(ENGINE_SCROLL_ID),
                                iced::widget::scrollable::RelativeOffset::END,
                            ),
                            Task::perform(
                                async { tokio::time::sleep(Duration::from_millis(250)).await },
                                |()| Message::CapturePreviewTick,
                            ),
                        ])
                    }
                    11 => {
                        self.capture_step = 12;
                        window::screenshot(dash_id).map(|s| {
                            Message::CapturePreviewSaved(
                                "crafted_studio_en_hotkeys.png".to_string(),
                                s,
                            )
                        })
                    }
                    _ => self.update(Message::QuitApp),
                }
            }
            Message::CapturePreviewSaved(filename, shot) => {
                if let Some(dir) = &self.capture_preview_dir {
                    let _ = std::fs::create_dir_all(dir);
                    let path = dir.join(&filename);
                    let _ = save_rgba_screenshot_png(&path, &shot, self.is_dark());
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
        self.dashboard_maximized = false;
        self.recording_hotkey = None;
        self.shared.set_hotkey_recording_active(false);
        if let Some(id) = self.dashboard_id.take() {
            self.windows.remove(&id);
            self.sync_telemetry_flag();
            return window::close(id);
        }
        Task::none()
    }

    fn close_ai_bar_window_ex(&mut self, should_refocus: bool) -> Task<Message> {
        let target = self.ai_bar_target_hwnd;
        self.ai_bar_target_hwnd = 0;
        self.ai_bar_busy = false;
        if let Some(tok) = self.ai_bar_cancel.take() {
            tok.cancel();
        }
        self.ai_bar_request_seq = self.ai_bar_request_seq.wrapping_add(1);
        if let Some(id) = self.ai_bar_id.take() {
            self.windows.remove(&id);
            if should_refocus && target != 0 {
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
        let is_vi = self.ui_is_vi();
        let ai = self.active_profile().ai.clone();
        let source = editor_text_trimmed_end_nl(&self.ai_bar_source_content);
        let is_custom = matches!(action, AiQuickAction::Custom { .. });
        if source.trim().is_empty() && !is_custom {
            self.ai_bar_error = Some(
                tr(
                    is_vi,
                    "Hãy bôi đen văn bản trước khi nhấn phím tắt AI hoặc nhập nội dung vào ô trên.",
                    "Select text before pressing the AI shortcut, or enter text above.",
                )
                .to_string(),
            );
            return Task::none();
        }
        self.ai_bar_last_action = Some(action.clone());

        // Cancel any previously in-flight request immediately (HTTP SSE or CLI process tree)
        if let Some(prev) = self.ai_bar_cancel.take() {
            prev.cancel();
        }

        // Web Companion mode: zero WebView — copy prompt & open default browser (de-elevated)!
        if matches!(ai.provider.as_str(), "gemini_web" | "chatgpt_web") {
            let prompt = build_web_companion_prompt_localized(&action, &source, is_vi);
            let _ = write_clipboard_text(&prompt);
            let url = build_web_companion_url_with_options(
                &ai.provider,
                &prompt,
                ai.chatgpt_web_url_prefill,
            );
            match open_url_unelevated(&url) {
                Ok(()) => {
                    let label = if ai.provider == "chatgpt_web" {
                        "ChatGPT Web"
                    } else {
                        "Gemini Web"
                    };
                    self.ai_bar_web_handoff = Some(label.to_string());
                    self.ai_bar_last_web_prompt = Some(prompt);
                    self.ai_bar_result = None;
                    self.ai_bar_result_content = text_editor::Content::new();
                    self.ai_bar_error = None;
                }
                Err(e) => {
                    self.ai_bar_error = Some(if is_vi {
                        format!("Không thể mở trình duyệt mặc định: {e}")
                    } else {
                        format!("Failed to open default browser: {e}")
                    });
                }
            }
            return Task::none();
        }

        // Headless CLI or API/Ollama execution with cooperative CancelToken + live SSE streaming!
        self.ai_bar_request_seq = self.ai_bar_request_seq.wrapping_add(1);
        let seq = self.ai_bar_request_seq;
        let cancel = CancelToken::new();
        self.ai_bar_cancel = Some(cancel.clone());
        self.ai_bar_busy = true;
        self.ai_bar_result = None;
        self.ai_bar_result_content = text_editor::Content::new();
        self.ai_bar_elapsed_ms = None;
        self.ai_bar_error = None;
        self.ai_bar_web_handoff = None;
        self.ai_bar_copied_feedback = false;

        let runtime_cfg = AiRuntimeConfig {
            provider: ai.provider.clone(),
            model: ai.model,
            endpoint_url: ai.endpoint_url,
        };

        let supports_streaming = matches!(ai.provider.as_str(), "gemini" | "openai" | "ollama");
        if supports_streaming {
            Task::run(
                iced::stream::channel(64, async move |mut sender| {
                    // Lossless 30 FPS (~33ms) delta batcher: prevents `try_send` token drops and UI thrashing (`P2-08`).
                    let (chunk_tx, mut chunk_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
                    let mut ui_tx = sender.clone();
                    let flusher = tokio::spawn(async move {
                        let mut pending = String::new();
                        let mut ticker = tokio::time::interval(Duration::from_millis(33));
                        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                        loop {
                            tokio::select! {
                                maybe_chunk = chunk_rx.recv() => {
                                    match maybe_chunk {
                                        Some(c) => pending.push_str(&c),
                                        None => {
                                            if !pending.is_empty() {
                                                let _ = ui_tx
                                                    .send(Message::AiBarStreamDelta(seq, std::mem::take(&mut pending)))
                                                    .await;
                                            }
                                            break;
                                        }
                                    }
                                }
                                _ = ticker.tick() => {
                                    if !pending.is_empty() {
                                        let _ = ui_tx
                                            .send(Message::AiBarStreamDelta(seq, std::mem::take(&mut pending)))
                                            .await;
                                    }
                                }
                            }
                        }
                    });

                    let res = run_inline_action_streaming_cancellable(
                        &runtime_cfg,
                        &action,
                        &source,
                        Some(&cancel),
                        |chunk| {
                            let _ = chunk_tx.send(chunk.to_string());
                        },
                    )
                    .await
                    .map(|r| (r.output_text, r.elapsed_ms))
                    .map_err(|e| e.to_localized_string(is_vi));

                    drop(chunk_tx);
                    let _ = flusher.await;
                    let _ = sender.send(Message::AiBarStreamFinished(seq, res)).await;
                }),
                |m| m,
            )
        } else {
            Task::perform(
                async move {
                    run_inline_action_cancellable(&runtime_cfg, &action, &source, Some(&cancel))
                        .await
                        .map(|r| (r.output_text, r.elapsed_ms))
                        .map_err(|e| e.to_localized_string(is_vi))
                },
                move |res| Message::AiBarStreamFinished(seq, res),
            )
        }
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
        let is_vi = self.ui_is_vi();
        let perf_icon = if self.is_lite() {
            IconKind::Feather
        } else {
            IconKind::Sparkles
        };

        // 1. Compact Precision Utility Top Chrome Bar (MinLogo v2.0 + Top Segmented Tabs + Window Controls)
        let brand_drag = mouse_area(
            row![
                brand_emblem(p, 22.0),
                iced::widget::text("MinKey")
                    .size(14.0)
                    .font(bold_font())
                    .color(p.text_primary),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .on_press(Message::TitlebarPress(id));

        let tab_items = NavTab::tabs(is_vi);
        let nav_tabs = top_nav_tabs(p, &tab_items, self.active_tab, Message::SelectTab);

        let left_drag = mouse_area(
            container(space::horizontal())
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .on_press(Message::TitlebarPress(id));

        let right_drag = mouse_area(
            container(space::horizontal())
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .on_press(Message::TitlebarPress(id));

        let mut right_controls = row![].spacing(2).align_y(Alignment::Center);

        if let Some(upd) = &self.available_update {
            right_controls = right_controls.push(
                button(status_pill(
                    p,
                    PillTone::Ok,
                    format!("↑ v{}", upd.latest_version),
                ))
                .padding(0)
                .on_press(Message::OpenUpdateModal)
                .style(ghost_button_style(p, 6.0)),
            );
        }

        let subtle_icon_color = p.text_muted;
        let perf_tip = match self.store.performance_mode.as_str() {
            "lite" => tr(
                is_vi,
                "Hiệu năng: Siêu nhẹ CPU (Nhấn để đổi)",
                "Performance: Lite CPU (Click to cycle)",
            ),
            "quality" => tr(
                is_vi,
                "Hiệu năng: Đẹp đầy đủ GPU (Nhấn để đổi)",
                "Performance: Full GPU (Click to cycle)",
            ),
            _ => tr(
                is_vi,
                "Hiệu năng: Tự động (Nhấn để đổi)",
                "Performance: Auto (Click to cycle)",
            ),
        };
        let perf_btn = tip(
            button(icon(
                perf_icon,
                13.0,
                if self.is_lite() { p.ok } else { subtle_icon_color },
            ))
            .padding(Padding::from([5, 6]))
            .on_press(Message::CyclePerformanceMode)
            .style(ghost_button_style(p, 6.0)),
            perf_tip,
            p,
        );

        let hook_btn = tip(
            button(icon(IconKind::Refresh, 12.5, subtle_icon_color))
                .padding(Padding::from([5, 6]))
                .on_press(Message::ReinstallHook)
                .style(ghost_button_style(p, 6.0)),
            tr(
                is_vi,
                "Làm mới Keyboard Hook (Khắc phục kẹt phím)",
                "Refresh Keyboard Hook (Fix stuck keys)",
            ),
            p,
        );

        let cmd_btn = tip(
            button(icon(IconKind::Search, 13.0, subtle_icon_color))
                .padding(Padding::from([5, 6]))
                .on_press(Message::ToggleCommandPalette)
                .style(ghost_button_style(p, 6.0)),
            tr(is_vi, "Bảng lệnh nhanh (Ctrl+K)", "Command Palette (Ctrl+K)"),
            p,
        );

        let (theme_icon, theme_tip) = match self.store.ui_theme.as_str() {
            "light" => (
                IconKind::Sun,
                tr(
                    is_vi,
                    "Giao diện: Sáng (Nhấn chuyển Theo Windows)",
                    "Theme: Light (Click for System)",
                ),
            ),
            "system" => (
                IconKind::Monitor,
                tr(
                    is_vi,
                    "Giao diện: Theo Windows (Nhấn chuyển Tối)",
                    "Theme: System (Click for Dark)",
                ),
            ),
            _ => (
                IconKind::Moon,
                tr(
                    is_vi,
                    "Giao diện: Tối (Nhấn chuyển Sáng)",
                    "Theme: Dark (Click for Light)",
                ),
            ),
        };
        let theme_btn = tip(
            button(icon(theme_icon, 13.5, subtle_icon_color))
                .padding(Padding::from([5, 6]))
                .on_press(Message::ToggleTheme)
                .style(ghost_button_style(p, 6.0)),
            theme_tip,
            p,
        );

        let win_icon_color = p.text_secondary;
        let min_btn = tip(
            button(icon(IconKind::Minimize, 12.0, win_icon_color))
                .padding(Padding::from([5, 7]))
                .on_press(Message::MinimizeWindow(id))
                .style(ghost_button_style(p, 6.0)),
            tr(is_vi, "Thu nhỏ", "Minimize"),
            p,
        );

        let max_btn = tip(
            button(icon(
                if self.dashboard_maximized {
                    IconKind::Restore
                } else {
                    IconKind::Maximize
                },
                11.5,
                win_icon_color,
            ))
            .padding(Padding::from([5, 7]))
            .on_press(Message::ToggleMaximizeWindow(id))
            .style(ghost_button_style(p, 6.0)),
            if self.dashboard_maximized {
                tr(is_vi, "Khôi phục kích thước", "Restore window")
            } else {
                tr(is_vi, "Phóng to", "Maximize")
            },
            p,
        );

        let close_btn = tip(
            button(icon(IconKind::Close, 12.5, win_icon_color))
                .padding(Padding::from([5, 7]))
                .on_press(Message::CloseDashboardToTray)
                .style(close_window_button_style(p)),
            tr(is_vi, "Ẩn xuống khay hệ thống", "Hide to system tray"),
            p,
        );

        right_controls = right_controls
            .push(perf_btn)
            .push(hook_btn)
            .push(cmd_btn)
            .push(theme_btn)
            .push(space::horizontal().width(Length::Fixed(4.0)))
            .push(min_btn)
            .push(max_btn)
            .push(close_btn);

        let top_bar = container(
            row![brand_drag, left_drag, nav_tabs, right_drag, right_controls]
                .spacing(6)
                .align_y(Alignment::Center)
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fixed(48.0))
        .padding(Padding::from([0, 14]))
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(p.bg_topbar)),
            ..container::Style::default()
        });

        let top_divider = container(space::horizontal())
            .width(Length::Fill)
            .height(Length::Fixed(1.0))
            .style(move |_| container::Style {
                background: Some(iced::Background::Color(p.border_subtle)),
                ..container::Style::default()
            });

        // 2. Main Tab Page Stage (generous crafted whitespace, clean solid Warm Porcelain / Neutral Graphite canvas)
        let page: Element<'_, Message> = match self.active_tab {
            NavTab::Control => views::control_view::view(self, p),
            NavTab::Engine => views::engine_view::view(self, p),
            NavTab::Apps => views::apps_view::view(self, p),
            NavTab::Snippets => views::snippets_view::view(self, p),
            NavTab::Ai => views::ai_view::view(self, p),
            NavTab::System => views::system_view::view(self, p),
        };

        let body_stage = container(page)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding::from([16, 20]));

        let render_lite = self.render_lite();
        let root_shell = container(
            column![top_bar, top_divider, body_stage]
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: if render_lite {
                Some(iced::Background::Color(p.bg_window))
            } else {
                None
            },
            text_color: Some(p.text_primary),
            border: Border {
                color: p.border_subtle,
                width: 1.0,
                radius: 0.0.into(),
            },
            ..container::Style::default()
        });

        let mut layers: Vec<Element<'_, Message>> = Vec::with_capacity(4);
        if !render_lite {
            layers.push(ambient_wash_backdrop(self.backdrop_handle.clone()));
        }
        layers.push(root_shell.into());

        if let Some((tone, msg)) = &self.toast
            && !self.command_palette_open
            && !self.update_modal_open
        {
            layers.push(views::overlays::floating_toast_overlay(*tone, msg, p));
        }

        if self.command_palette_open {
            layers.push(views::overlays::command_palette_modal(self, p));
        } else if self.update_modal_open {
            layers.push(views::overlays::update_modal(self, p));
        }

        stack(layers)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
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

fn breakdown_utf8_word(word: &str) -> Option<SyllableBreakdown> {
    let mut letters = Vec::with_capacity(word.chars().count());
    let mut active_tone = Tone::Ngang;
    for ch in word.chars() {
        let letter = VnLetter::from_unicode(ch)?;
        if let VnLetter::Vowel { tone, .. } = letter
            && tone != Tone::Ngang
        {
            active_tone = tone;
        }
        letters.push(letter);
    }
    if letters.is_empty() {
        return None;
    }
    Some(breakdown_syllable(&letters, active_tone))
}

/// Strips the single trailing `\n` appended by `iced::widget::text_editor::Content::text()`.
pub fn editor_text_trimmed_end_nl(content: &text_editor::Content) -> String {
    let raw = content.text();
    raw.strip_suffix('\n')
        .map(|s| s.strip_suffix('\r').unwrap_or(s))
        .unwrap_or(&raw)
        .to_string()
}

/// Converts an Iced `KeyPressed` event into a Windows Virtual-Key code for the Hotkey Recorder.
/// Returns `None` for pure modifier keys or unsupported keys.
pub fn iced_key_to_win_vk(key: &keyboard::Key, physical: &keyboard::key::Physical) -> Option<u32> {
    use keyboard::key::{Code, Named, Physical};
    if let Physical::Code(code) = physical {
        let vk = match code {
            Code::KeyA => 0x41,
            Code::KeyB => 0x42,
            Code::KeyC => 0x43,
            Code::KeyD => 0x44,
            Code::KeyE => 0x45,
            Code::KeyF => 0x46,
            Code::KeyG => 0x47,
            Code::KeyH => 0x48,
            Code::KeyI => 0x49,
            Code::KeyJ => 0x4A,
            Code::KeyK => 0x4B,
            Code::KeyL => 0x4C,
            Code::KeyM => 0x4D,
            Code::KeyN => 0x4E,
            Code::KeyO => 0x4F,
            Code::KeyP => 0x50,
            Code::KeyQ => 0x51,
            Code::KeyR => 0x52,
            Code::KeyS => 0x53,
            Code::KeyT => 0x54,
            Code::KeyU => 0x55,
            Code::KeyV => 0x56,
            Code::KeyW => 0x57,
            Code::KeyX => 0x58,
            Code::KeyY => 0x59,
            Code::KeyZ => 0x5A,
            Code::Digit0 => 0x30,
            Code::Digit1 => 0x31,
            Code::Digit2 => 0x32,
            Code::Digit3 => 0x33,
            Code::Digit4 => 0x34,
            Code::Digit5 => 0x35,
            Code::Digit6 => 0x36,
            Code::Digit7 => 0x37,
            Code::Digit8 => 0x38,
            Code::Digit9 => 0x39,
            Code::F1 => 0x70,
            Code::F2 => 0x71,
            Code::F3 => 0x72,
            Code::F4 => 0x73,
            Code::F5 => 0x74,
            Code::F6 => 0x75,
            Code::F7 => 0x76,
            Code::F8 => 0x77,
            Code::F9 => 0x78,
            Code::F10 => 0x79,
            Code::F11 => 0x7A,
            Code::F12 => 0x7B,
            Code::Space => 0x20,
            Code::Tab => 0x09,
            Code::Backquote => 0xC0,
            Code::Minus => 0xBD,
            Code::Equal => 0xBB,
            Code::BracketLeft => 0xDB,
            Code::BracketRight => 0xDD,
            Code::Backslash => 0xDC,
            Code::Semicolon => 0xBA,
            Code::Quote => 0xDE,
            Code::Comma => 0xBC,
            Code::Period => 0xBE,
            Code::Slash => 0xBF,
            Code::Insert => 0x2D,
            Code::Delete => 0x2E,
            Code::Home => 0x24,
            Code::End => 0x23,
            Code::PageUp => 0x21,
            Code::PageDown => 0x22,
            Code::Numpad0 => 0x60,
            Code::Numpad1 => 0x61,
            Code::Numpad2 => 0x62,
            Code::Numpad3 => 0x63,
            Code::Numpad4 => 0x64,
            Code::Numpad5 => 0x65,
            Code::Numpad6 => 0x66,
            Code::Numpad7 => 0x67,
            Code::Numpad8 => 0x68,
            Code::Numpad9 => 0x69,
            _ => 0,
        };
        if vk != 0 {
            return Some(vk);
        }
    }
    match key.as_ref() {
        keyboard::Key::Named(Named::Space) => Some(0x20),
        keyboard::Key::Named(Named::Tab) => Some(0x09),
        keyboard::Key::Named(Named::Insert) => Some(0x2D),
        keyboard::Key::Named(Named::Delete) => Some(0x2E),
        keyboard::Key::Named(Named::Home) => Some(0x24),
        keyboard::Key::Named(Named::End) => Some(0x23),
        keyboard::Key::Named(Named::PageUp) => Some(0x21),
        keyboard::Key::Named(Named::PageDown) => Some(0x22),
        _ => None,
    }
}

/// Validates and constructs a `CustomHotkey` from a recorded key event.
/// Requires `Ctrl`/`Alt`/`Win`, OR a function key (`F1`–`F12`), OR `Shift` + function/navigation key
/// (`Insert`/`Delete`/`Home`/`End`/`PageUp`/`PageDown`) so `Shift+<letter/digit/Space>` can NEVER hijack typing (`P1-02`).
pub fn build_recorded_hotkey(modifiers: keyboard::Modifiers, vk: u32) -> Option<CustomHotkey> {
    let has_cmd_mod = modifiers.control() || modifiers.alt() || modifiers.logo();
    let is_fn_key = (0x70..=0x7B).contains(&vk);
    let is_nav_special = matches!(vk, 0x21..=0x24 | 0x2D | 0x2E);
    let valid = has_cmd_mod || is_fn_key || (modifiers.shift() && is_nav_special);
    if !valid {
        return None;
    }
    Some(CustomHotkey {
        enabled: true,
        ctrl: modifiers.control(),
        shift: modifiers.shift(),
        alt: modifiers.alt(),
        win: modifiers.logo(),
        vk,
    })
}

/// Normalizes pasted paths or quoted `.exe` names into lowercase basename (`code.exe`) (`BUG-20`).
pub fn normalize_exe_input(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"').trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let leaf = trimmed
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(trimmed)
        .trim()
        .to_ascii_lowercase();
    if leaf.is_empty() {
        return String::new();
    }
    if leaf.ends_with(".exe") {
        leaf
    } else {
        format!("{leaf}.exe")
    }
}

/// Picks the newly typed ASCII graphic char whether inserted before or after `prev` (`BUG-20`).
pub fn pick_changed_ascii_char(raw: &str, prev: char) -> Option<char> {
    let chars: Vec<char> = raw.chars().filter(|c| c.is_ascii_graphic()).collect();
    match chars.as_slice() {
        [] => None,
        [single] => Some(*single),
        many => many
            .iter()
            .copied()
            .find(|&c| !c.eq_ignore_ascii_case(&prev))
            .or_else(|| many.last().copied()),
    }
}

fn prune_empty_override(map: &mut HashMap<String, PerAppOverride>, key: &str) {
    let is_empty = map
        .get(key)
        .is_some_and(|ov| ov.charset.is_none() && ov.input_method.is_none() && ov.snippets_enabled.is_none());
    if is_empty {
        map.remove(key);
    }
}

/// Decodes UTF-8 (with optional BOM) or UTF-16 LE/BE BOM UniKey macro `.txt` files (`BUG-26`).
#[cfg(test)]
pub fn decode_text_bytes_utf8_or_utf16(bytes: &[u8]) -> Result<String, String> {
    decode_text_bytes_utf8_or_utf16_localized(bytes, true)
}

/// Localized variant of [`decode_text_bytes_utf8_or_utf16`] (`P1-04`).
pub fn decode_text_bytes_utf8_or_utf16_localized(
    bytes: &[u8],
    is_vi: bool,
) -> Result<String, String> {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let body = &bytes[2..];
        if !body.len().is_multiple_of(2) {
            return Err(tr(
                is_vi,
                "Tệp UTF-16 LE có độ dài byte lẻ không hợp lệ.",
                "Invalid UTF-16 LE file with odd byte length.",
            )
            .to_string());
        }
        let u16s: Vec<u16> = body
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16(&u16s).map_err(|_| {
            tr(
                is_vi,
                "Không thể giải mã tệp UTF-16 LE.",
                "Failed to decode UTF-16 LE file.",
            )
            .to_string()
        });
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let body = &bytes[2..];
        if !body.len().is_multiple_of(2) {
            return Err(tr(
                is_vi,
                "Tệp UTF-16 BE có độ dài byte lẻ không hợp lệ.",
                "Invalid UTF-16 BE file with odd byte length.",
            )
            .to_string());
        }
        let u16s: Vec<u16> = body
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16(&u16s).map_err(|_| {
            tr(
                is_vi,
                "Không thể giải mã tệp UTF-16 BE.",
                "Failed to decode UTF-16 BE file.",
            )
            .to_string()
        });
    }
    let slice = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    String::from_utf8(slice.to_vec()).map_err(|_| {
        tr(
            is_vi,
            "Tệp không phải định dạng UTF-8 hoặc UTF-16 (UniKey) hợp lệ.",
            "File is not a valid UTF-8 or UTF-16 (UniKey) text file.",
        )
        .to_string()
    })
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

/// Validates a snippet trigger before saving (`P2-15`):
/// rejects whitespace (which never matches word boundaries in `Engine`) and `:` / CR / LF
/// (which UniKey `.txt` export silently drops or breaks).
pub fn validate_snippet_trigger(trigger: &str, is_vi: bool) -> Result<(), String> {
    if trigger.chars().any(char::is_whitespace) {
        return Err(tr(
            is_vi,
            "Từ viết tắt không được chứa khoảng trắng hoặc xuống dòng.",
            "Snippet trigger must not contain spaces or line breaks.",
        )
        .to_string());
    }
    if trigger.contains(':') {
        return Err(tr(
            is_vi,
            "Từ viết tắt không được chứa dấu hai chấm (':') để tương thích tệp UniKey.",
            "Snippet trigger must not contain ':' (reserved delimiter in UniKey format).",
        )
        .to_string());
    }
    Ok(())
}

fn save_rgba_screenshot_png(
    path: &std::path::Path,
    shot: &iced::window::Screenshot,
    is_dark: bool,
) -> Result<(), String> {
    let w = shot.size.width;
    let h = shot.size.height;
    let rgba = &shot.rgba;
    let stride = (w as usize) * 4;
    if rgba.len() < stride * (h as usize) {
        return Err("Screenshot buffer too small".to_string());
    }

    // Matte semi-transparent DirectComposition pixels over a realistic Windows 11 desktop backdrop
    // so captured preview PNGs accurately reflect the visual look without checkerboard holes.
    let (bg_r, bg_g, bg_b): (f32, f32, f32) = if is_dark {
        (16.0, 20.0, 30.0)
    } else {
        (232.0, 236.0, 245.0)
    };

    let mut raw = Vec::with_capacity((stride + 1) * (h as usize));
    for y in 0..h as usize {
        raw.push(0u8);
        let row_slice = &rgba[y * stride..(y + 1) * stride];
        for px in row_slice.as_chunks::<4>().0 {
            let a = f32::from(px[3]) / 255.0;
            if px[3] == 255 {
                raw.extend_from_slice(px);
            } else {
                let r = (f32::from(px[0]) * a + bg_r * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
                let g = (f32::from(px[1]) * a + bg_g * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
                let b = (f32::from(px[2]) * a + bg_b * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
                raw.extend_from_slice(&[r, g, b, 255]);
            }
        }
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
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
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

fn should_render_lite(configured_lite: bool, launch_renderer_is_lite: bool) -> bool {
    configured_lite || launch_renderer_is_lite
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
    }

    #[test]
    fn test_v060_ui_input_helpers_and_utf16_import() {
        assert_eq!(
            normalize_exe_input(r#""C:\Program Files\Microsoft VS Code\Code.exe""#),
            "code.exe"
        );
        assert_eq!(normalize_exe_input("notepad"), "notepad.exe");
        assert_eq!(normalize_exe_input("   "), "");

        // Cursor-prepend & append both pick the newly typed character (`BUG-20`)
        assert_eq!(pick_changed_ascii_char("fs", 's'), Some('f'));
        assert_eq!(pick_changed_ascii_char("sf", 's'), Some('f'));
        assert_eq!(pick_changed_ascii_char("z", 's'), Some('z'));

        // UTF-16 LE BOM UniKey macro file decoding (`BUG-26`)
        let sample = "ko:không\r\ndc:được";
        let mut le_bytes = vec![0xFFu8, 0xFEu8];
        for u in sample.encode_utf16() {
            le_bytes.extend_from_slice(&u.to_le_bytes());
        }
        assert_eq!(decode_text_bytes_utf8_or_utf16(&le_bytes).unwrap(), sample);

        // UTF-8 BOM decoding
        let mut utf8_bom = vec![0xEF, 0xBB, 0xBF];
        utf8_bom.extend_from_slice(sample.as_bytes());
        assert_eq!(decode_text_bytes_utf8_or_utf16(&utf8_bom).unwrap(), sample);

        // Interactive Hotkey Recorder VK mapping & validation
        use keyboard::key::{Code, Physical};
        assert_eq!(
            iced_key_to_win_vk(&keyboard::Key::Character("k".into()), &Physical::Code(Code::KeyK)),
            Some(0x4B)
        );
        assert_eq!(
            iced_key_to_win_vk(&keyboard::Key::Named(keyboard::key::Named::F8), &Physical::Code(Code::F8)),
            Some(0x77)
        );
        // Plain letter and Shift-only letter/digit/Space must be rejected (`P1-02`);
        // Ctrl+Alt+K, standalone F8, and Shift+Insert must succeed.
        assert!(build_recorded_hotkey(keyboard::Modifiers::empty(), 0x4B).is_none());
        assert!(build_recorded_hotkey(keyboard::Modifiers::SHIFT, 0x41).is_none());
        assert!(build_recorded_hotkey(keyboard::Modifiers::SHIFT, 0x31).is_none());
        assert!(build_recorded_hotkey(keyboard::Modifiers::SHIFT, 0x20).is_none());
        assert!(build_recorded_hotkey(keyboard::Modifiers::SHIFT, 0x2D).is_some());
        let recorded = build_recorded_hotkey(
            keyboard::Modifiers::CTRL | keyboard::Modifiers::ALT,
            0x4B,
        )
        .unwrap();
        assert_eq!(recorded.display_label(), "Ctrl+Alt+K");
        let f8 = build_recorded_hotkey(keyboard::Modifiers::empty(), 0x77).unwrap();
        assert_eq!(f8.display_label(), "F8");

        // Snippet trigger validation (`P2-15`)
        assert!(validate_snippet_trigger("ko", true).is_ok());
        assert!(validate_snippet_trigger("vn_2026", false).is_ok());
        assert!(validate_snippet_trigger("xin chao", true).is_err());
        assert!(validate_snippet_trigger("a:b", false).is_err());
        assert!(validate_snippet_trigger("line1\nline2", true).is_err());
    }
}
