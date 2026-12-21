use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use iced::futures::SinkExt;
use iced::keyboard;
use iced::widget::{button, image as iced_image, operation, row, text_editor};
use iced::{
    Alignment, Element, Event, Point, Size, Subscription, Task, Theme, mouse, time, window,
};
use minkey_ai::{
    AiQuickAction, AiRuntimeConfig, CliLoginStatus, build_web_companion_prompt,
    build_web_companion_url, delete_api_key, detect_cli_status, has_api_key,
    launch_cli_login_terminal, list_ollama_models, run_inline_action,
    run_inline_action_streaming, save_api_key, test_provider_connection, validate_ai_endpoint_url,
};
use minkey_core::{
    Charset, CustomKeymap, EngineConfig, InputMethod, SnippetEntry, SnippetStore,
    SyllableBreakdown, TextCaseTransform, Tone, ToneStyle, VnLetter, breakdown_syllable,
    convert_text, detect_charset,
};
use minkey_platform_win::{
    AppInputRule, AutoStartStatus, CapturedSelection, CustomHotkey, ForegroundAppInfo,
    HardwareProfile, InjectionMode, PerAppOverride, PlatformEvent, PlatformService,
    PlatformSettings, SharedState, SingleInstanceGuard, TrayProfileSummary, TrayQuickAction,
    accent_name_to_id, apply_window_backdrop_hwnd, can_use_elevated_auto_start,
    capture_inline_selection, clamp_hud_to_monitor_sized, commit_inline_replacement,
    get_app_icon_data_url, get_monitor_dpi_at_point, is_running_as_admin, open_url_unelevated,
    query_auto_start_status, query_caret_or_cursor_point, query_windows_apps_use_light_theme,
    read_clipboard_text, recheck_foreground_app, refocus_window, request_relaunch_as_admin,
    resolve_effective_performance_mode, set_auto_start_configured, set_window_position_physical,
    style_native_frameless_window, write_clipboard_text,
};
use minstudio_ui::chrome::{TitlebarProps, spatial_header};
use minstudio_ui::theme::ghost_btn_style;
use minstudio_ui::{
    AppId, BackdropBlurMode, BackdropStatus, DockItem, FloatingDockState, GlassSettings,
    LayoutPreset, SpatialShellProps, StudioTheme, ThemeMode, apply_window_backdrop_with_blur,
    bottom_action_dock, left_floating_dock, spatial_shell,
};

use crate::config_store::{
    AiPromptPreset, PersistedGlassSettings, PersistentStore, TypingStats, UserProfile,
    is_portable_local_config_active, normalize_performance_mode, normalize_ui_accent,
    normalize_ui_theme, resolve_is_dark_theme, resolve_theme_mode, set_portable_local_config_mode,
    theme_mode_to_id,
};
use crate::diagnostics;
use crate::theme::{AccentId, PaletteTokens, generate_liquid_glass_backdrop};
use crate::updater::{
    UpdateInfo, UpdateProgress, check_for_updates, download_and_verify_update,
    extract_short_summary, is_portable_runtime, launch_staged_update,
};
use crate::views;
use crate::widgets::bento::{PillTone, status_pill};

const APP_ICON_PNG: &[u8] = include_bytes!("../../../packaging/icons/32x32.png");
pub const COMMAND_PALETTE_INPUT_ID: &str = "minkey-command-palette-input";
const MAX_SNIPPET_IMPORT_BYTES: usize = 2 * 1024 * 1024;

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
    pub const ALL: [NavTab; 6] = [
        NavTab::Control,
        NavTab::Engine,
        NavTab::Apps,
        NavTab::Snippets,
        NavTab::Ai,
        NavTab::System,
    ];

    pub const fn label_for(self, is_vi: bool) -> &'static str {
        if is_vi {
            match self {
                NavTab::Control => "Tập trung",
                NavTab::Engine => "Bộ gõ",
                NavTab::Apps => "Ứng dụng",
                NavTab::Snippets => "Gõ tắt",
                NavTab::Ai => "Trợ lý AI",
                NavTab::System => "Hệ thống",
            }
        } else {
            match self {
                NavTab::Control => "Focus",
                NavTab::Engine => "Engine",
                NavTab::Apps => "App Rules",
                NavTab::Snippets => "Macros",
                NavTab::Ai => "AI Bar",
                NavTab::System => "Settings",
            }
        }
    }

    pub const fn sublabel_for(self, is_vi: bool) -> &'static str {
        if is_vi {
            match self {
                NavTab::Control => "V/E · Sandbox",
                NavTab::Engine => "Telex · VNI · Phím",
                NavTab::Apps => "Smart Per-App",
                NavTab::Snippets => "Biến động · Macro",
                NavTab::Ai => "AI Command Bar",
                NavTab::System => "Kính mờ · Hồ sơ",
            }
        } else {
            match self {
                NavTab::Control => "V/E · Sandbox",
                NavTab::Engine => "Telex · VNI · Keys",
                NavTab::Apps => "Smart Per-App",
                NavTab::Snippets => "Dynamic Snippets",
                NavTab::Ai => "Inline Assistant",
                NavTab::System => "Glass · Profiles",
            }
        }
    }

    pub const fn monogram_for(self, is_vi: bool) -> &'static str {
        if is_vi {
            match self {
                NavTab::Control => "TT",
                NavTab::Engine => "BG",
                NavTab::Apps => "ƯD",
                NavTab::Snippets => "GT",
                NavTab::Ai => "AI",
                NavTab::System => "HT",
            }
        } else {
            match self {
                NavTab::Control => "FC",
                NavTab::Engine => "EN",
                NavTab::Apps => "AP",
                NavTab::Snippets => "MC",
                NavTab::Ai => "AI",
                NavTab::System => "ST",
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemSubTab {
    PerformanceTheme,
    ConvertProfiles,
    WindowsUpdates,
}

impl SystemSubTab {
    pub const ITEMS_VI: [(SystemSubTab, &'static str); 3] = [
        (SystemSubTab::PerformanceTheme, "Hiệu năng & Giao diện"),
        (SystemSubTab::ConvertProfiles, "Chuyển mã & Hồ sơ"),
        (SystemSubTab::WindowsUpdates, "Windows & Cập nhật"),
    ];

    pub const ITEMS_EN: [(SystemSubTab, &'static str); 3] = [
        (SystemSubTab::PerformanceTheme, "Performance & Glass"),
        (SystemSubTab::ConvertProfiles, "Converter & Profiles"),
        (SystemSubTab::WindowsUpdates, "Windows & Updates"),
    ];

    pub const fn items_for(is_vi: bool) -> &'static [(SystemSubTab, &'static str); 3] {
        if is_vi {
            &Self::ITEMS_VI
        } else {
            &Self::ITEMS_EN
        }
    }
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
pub struct OptionalCharsetOpt(pub Option<Charset>);

impl OptionalCharsetOpt {
    pub const ALL: [OptionalCharsetOpt; 6] = [
        OptionalCharsetOpt(None),
        OptionalCharsetOpt(Some(Charset::Unicode)),
        OptionalCharsetOpt(Some(Charset::UnicodeComposite)),
        OptionalCharsetOpt(Some(Charset::VniWindows)),
        OptionalCharsetOpt(Some(Charset::Tcvn3)),
        OptionalCharsetOpt(Some(Charset::Cp1258)),
    ];
}

impl fmt::Display for OptionalCharsetOpt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            None => f.write_str("Mã: Theo hồ sơ"),
            Some(c) => write!(f, "Mã: {}", CharsetOpt(c)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptionalMethodOpt(pub Option<InputMethod>);

impl OptionalMethodOpt {
    pub const ALL: [OptionalMethodOpt; 6] = [
        OptionalMethodOpt(None),
        OptionalMethodOpt(Some(InputMethod::Telex)),
        OptionalMethodOpt(Some(InputMethod::SimpleTelex)),
        OptionalMethodOpt(Some(InputMethod::Vni)),
        OptionalMethodOpt(Some(InputMethod::Viqr)),
        OptionalMethodOpt(Some(InputMethod::Custom)),
    ];
}

impl fmt::Display for OptionalMethodOpt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self.0 {
            None => "Kiểu: Theo hồ sơ",
            Some(InputMethod::Telex) => "Kiểu: Telex",
            Some(InputMethod::SimpleTelex) => "Kiểu: Simple Telex",
            Some(InputMethod::Vni) => "Kiểu: VNI",
            Some(InputMethod::Viqr) => "Kiểu: VIQR",
            Some(InputMethod::Custom) => "Kiểu: Tuỳ chỉnh",
        };
        f.write_str(s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptionalSnippetsOpt(pub Option<bool>);

impl OptionalSnippetsOpt {
    pub const ALL: [OptionalSnippetsOpt; 3] = [
        OptionalSnippetsOpt(None),
        OptionalSnippetsOpt(Some(true)),
        OptionalSnippetsOpt(Some(false)),
    ];
}

impl fmt::Display for OptionalSnippetsOpt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self.0 {
            None => "Gõ tắt: Theo hồ sơ",
            Some(true) => "Gõ tắt: Luôn bật",
            Some(false) => "Gõ tắt: Tắt riêng app",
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
pub struct HotkeyPresetOpt {
    pub idx: usize,
    pub label: &'static str,
}

impl fmt::Display for HotkeyPresetOpt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label)
    }
}

pub const AI_HOTKEY_PRESETS: [HotkeyPresetOpt; 5] = [
    HotkeyPresetOpt { idx: 0, label: "Ctrl + Shift + Space (Mặc định)" },
    HotkeyPresetOpt { idx: 1, label: "Ctrl + Alt + Space" },
    HotkeyPresetOpt { idx: 2, label: "Alt + Space" },
    HotkeyPresetOpt { idx: 3, label: "Ctrl + Shift + A" },
    HotkeyPresetOpt { idx: 4, label: "Tắt phím tắt toàn cục" },
];

pub const QUICK_CONVERT_PRESETS: [HotkeyPresetOpt; 5] = [
    HotkeyPresetOpt { idx: 0, label: "Ctrl + Shift + F6 (UniKey)" },
    HotkeyPresetOpt { idx: 1, label: "Ctrl + Alt + F6" },
    HotkeyPresetOpt { idx: 2, label: "Ctrl + Shift + F9" },
    HotkeyPresetOpt { idx: 3, label: "Ctrl + Alt + C" },
    HotkeyPresetOpt { idx: 4, label: "Tắt phím tắt toàn cục" },
];

pub fn ai_hotkey_from_preset(idx: usize) -> CustomHotkey {
    match idx {
        1 => CustomHotkey { enabled: true, ctrl: true, shift: false, alt: true, win: false, vk: 0x20 },
        2 => CustomHotkey { enabled: true, ctrl: false, shift: false, alt: true, win: false, vk: 0x20 },
        3 => CustomHotkey { enabled: true, ctrl: true, shift: true, alt: false, win: false, vk: 0x41 },
        4 => CustomHotkey { enabled: false, ..CustomHotkey::default_ai_bar() },
        _ => CustomHotkey::default_ai_bar(),
    }
}

pub fn ai_hotkey_to_preset(hk: &CustomHotkey) -> HotkeyPresetOpt {
    if !hk.enabled {
        return AI_HOTKEY_PRESETS[4];
    }
    for preset in &AI_HOTKEY_PRESETS[..4] {
        if ai_hotkey_from_preset(preset.idx) == *hk {
            return *preset;
        }
    }
    AI_HOTKEY_PRESETS[0]
}

pub fn quick_convert_from_preset(idx: usize) -> CustomHotkey {
    match idx {
        1 => CustomHotkey { enabled: true, ctrl: true, shift: false, alt: true, win: false, vk: 0x75 },
        2 => CustomHotkey { enabled: true, ctrl: true, shift: true, alt: false, win: false, vk: 0x78 },
        3 => CustomHotkey { enabled: true, ctrl: true, shift: false, alt: true, win: false, vk: 0x43 },
        4 => CustomHotkey { enabled: false, ..CustomHotkey::default_quick_convert() },
        _ => CustomHotkey::default_quick_convert(),
    }
}

pub fn quick_convert_to_preset(hk: &CustomHotkey) -> HotkeyPresetOpt {
    if !hk.enabled {
        return QUICK_CONVERT_PRESETS[4];
    }
    for preset in &QUICK_CONVERT_PRESETS[..4] {
        if quick_convert_from_preset(preset.idx) == *hk {
            return *preset;
        }
    }
    QUICK_CONVERT_PRESETS[0]
}

pub fn input_method_vn_name(m: InputMethod) -> &'static str {
    match m {
        InputMethod::Telex => "Telex",
        InputMethod::SimpleTelex => "Simple Telex",
        InputMethod::Vni => "VNI",
        InputMethod::Viqr => "VIQR",
        InputMethod::Custom => "Tuỳ chỉnh",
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
    pub gpu_fallback_active: bool,
    pub wgpu_boot_verified: bool,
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
    pub ai_bar_id: Option<window::Id>,
    pub window_open_seq: u64,
    pub dashboard_open_seq: u64,
    pub ai_bar_open_seq: u64,

    // MinDesign v3.2 Option 2 — Ultra-Minimal Focus, VisionOS Floating Dock & Live Glass state
    pub layout_preset: LayoutPreset,
    pub backdrop_status: BackdropStatus,
    pub glass: GlassSettings,
    pub glass_save_seq: u64,
    pub dock: FloatingDockState,
    pub glass_panel_open: bool,
    pub shader_phase: f32,
    pub cursor_norm: [f32; 2],
    pub dashboard_size: Size,

    // Cached Liquid Glass atmospheric mesh backdrop (used by Floating AI Bar; rebuilt on Theme/Accent change)
    pub backdrop_handle: iced_image::Handle,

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
    WindowMaximizedQueried(bool),
    FileDropped(PathBuf),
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
    SetAiHotkeyPreset(HotkeyPresetOpt),
    SetQuickConvertHotkeyPreset(HotkeyPresetOpt),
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
    AppIconLoaded(String, Option<Vec<u8>>),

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
    AiBarCopyResult,
    AiBarClearCopiedBadge,
    AiBarCommitClipboardWeb,

    // Theme, Language, Accent, VisionOS Glass, Floating Dock & Performance
    BackdropUpdated(BackdropStatus),
    ToggleUiLanguage,
    SetThemeMode(ThemeMode),
    CycleThemeMode,
    SetTheme(String),
    ToggleTheme,
    SetAccent(AccentId),
    DockHover(bool),
    ToggleDockPin,
    ToggleGlassPanel,
    SetGlassPreset(GlassSettings),
    SetBackdropFrost(f32),
    SetMenuExpandedFrost(f32),
    SetBlurMode(BackdropBlurMode),
    GlassDebouncedSave(u64),
    DashboardCursorMoved(window::Id, Point),
    DashboardCursorLeft(window::Id),
    DashboardResized(window::Id, Size),
    UiTick(f32),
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
            hw_profile: bridge.hw_profile,
            launch_renderer_is_lite: bridge.launch_renderer_is_lite,
            gpu_fallback_active: bridge.gpu_fallback_active,
            wgpu_boot_verified: bridge.launch_renderer_is_lite,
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
            ai_bar_id: None,
            window_open_seq: 0,
            dashboard_open_seq: 0,
            ai_bar_open_seq: 0,
            layout_preset,
            backdrop_status: BackdropStatus::Disabled,
            glass: initial_glass,
            glass_save_seq: 0,
            dock: initial_dock,
            glass_panel_open: false,
            shader_phase: 0.0,
            cursor_norm: [-1.0, -1.0],
            dashboard_size: Size::new(1040.0, 660.0),
            backdrop_handle: initial_backdrop,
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
            new_app_rule: AppRuleOpt(AppInputRule::ForceEnglish),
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
            ai_bar_last_action: None,
            ai_bar_result: None,
            ai_bar_result_content: text_editor::Content::new(),
            ai_bar_elapsed_ms: None,
            ai_bar_error: None,
            ai_bar_web_handoff: None,
            ai_bar_last_web_prompt: None,
            ai_bar_copied_feedback: false,
            ai_bar_history: Vec::new(),
            conv_source: CharsetOpt(Charset::Unicode),
            conv_target: CharsetOpt(Charset::VniWindows),
            conv_case: CaseOpt(TextCaseTransform::Keep),
            conv_strip_diacritics: false,
            conv_input_content: text_editor::Content::new(),
            conv_output_content: text_editor::Content::new(),
            conv_detected_hint: None,
            new_profile_name: String::new(),
            profile_confirm_delete: None,
            diagnostics_log_text: diagnostics::read_recent_logs(40),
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
        self.backdrop_handle = generate_liquid_glass_backdrop(self.is_dark(), self.accent_id());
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
            self.is_lite(),
            !self.is_dark(),
            accent_name_to_id(self.accent_id().hud_accent_name()),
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
        let elev = self.effective_auto_elevate();
        let min = self.store.start_minimized_to_tray;
        let ok_msg = ok_msg.into();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || set_auto_start_configured(enabled, elev, min))
                    .await
                    .unwrap_or_else(|e| Err(format!("Lỗi tác vụ nền Auto-Start: {e}")))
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

    /// Marks `wgpu_booting.flag` immediately before opening the first GPU window in this session
    /// (never during headless `--minimized` tray startup) so only genuine GPU window-init crashes
    /// trigger `wgpu_fallback.flag`.
    fn note_gpu_window_opening(&self) {
        if !self.launch_renderer_is_lite && !self.wgpu_boot_verified {
            diagnostics::mark_wgpu_boot_starting();
        }
    }

    fn spawn_dashboard_window(&mut self) -> Task<Message> {
        if let Some(id) = self.dashboard_id {
            self.sync_telemetry_flag();
            return Task::batch([window::minimize(id, false), window::gain_focus(id)]);
        }

        let icon = window::icon::from_file_data(APP_ICON_PNG, None).ok();
        let settings = window::Settings {
            size: Size::new(1040.0, 660.0),
            min_size: Some(Size::new(900.0, 580.0)),
            position: window::Position::Centered,
            resizable: true,
            decorations: false,
            // Enable true per-pixel transparency on wgpu GPU renderer; keep opaque on tiny-skia CPU fallback (`0 MB VRAM`).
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
        self.window_open_seq = self.window_open_seq.wrapping_add(1);
        self.dashboard_open_seq = self.window_open_seq;
        self.dashboard_size = Size::new(1040.0, 660.0);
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

        self.note_gpu_window_opening();
        let (id, open_task) = window::open(settings);
        self.window_open_seq = self.window_open_seq.wrapping_add(1);
        self.ai_bar_open_seq = self.window_open_seq;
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

    /// Applies Windows 11 DWM Acrylic / ClearGlass (0-Blur) / Opaque backdrop specifically to the
    /// Dashboard window, protecting `AiBar` and `tiny-skia` software fallback (`0 MB VRAM`).
    fn apply_dashboard_backdrop(&self) -> Task<Message> {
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

        // Only invoke `minstudio_ui::apply_window_backdrop_with_blur` (which targets `window::oldest()`)
        // when Dashboard is guaranteed to be the oldest live window so `AiBar` is NEVER altered.
        let dash_is_oldest =
            self.ai_bar_id.is_none() || self.dashboard_open_seq < self.ai_bar_open_seq;
        if dash_is_oldest {
            apply_window_backdrop_with_blur(mode, self.glass.blur_mode, Message::BackdropUpdated)
        } else {
            let is_translucent = mode.is_translucent();
            let is_dark = mode.is_dark();
            let clear_glass = self.glass.blur_mode == BackdropBlurMode::ClearGlass;
            window::run(dash_id, move |w| {
                use iced::window::raw_window_handle::RawWindowHandle;
                let code = if let Ok(handle) = w.window_handle()
                    && let RawWindowHandle::Win32(win32) = handle.as_raw()
                {
                    apply_window_backdrop_hwnd(
                        win32.hwnd.get(),
                        is_translucent,
                        is_dark,
                        clear_glass,
                    )
                } else if is_translucent {
                    4
                } else {
                    0
                };
                let status = match code {
                    1 => BackdropStatus::AcrylicActive,
                    2 => BackdropStatus::ClearGlassActive,
                    3 => BackdropStatus::MicaFallback,
                    4 => BackdropStatus::OpaqueFallback,
                    _ => BackdropStatus::Disabled,
                };
                Message::BackdropUpdated(status)
            })
        }
    }

    fn apply_dwm_style_all(&self) -> Task<Message> {
        let mut tasks: Vec<Task<Message>> = Vec::new();
        if self.dashboard_id.is_some() {
            tasks.push(self.apply_dashboard_backdrop());
        }
        if let Some(ai_id) = self.ai_bar_id {
            tasks.push(self.apply_dwm_style(ai_id));
        }
        Task::batch(tasks)
    }

    fn schedule_glass_debounced_save(&mut self) -> Task<Message> {
        self.glass_save_seq = self.glass_save_seq.wrapping_add(1);
        let seq = self.glass_save_seq;
        Task::perform(
            async move {
                tokio::time::sleep(Duration::from_millis(250)).await;
                seq
            },
            Message::GlassDebouncedSave,
        )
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
        // Intentional shutdown / relaunch / update must never leave `wgpu_booting.flag` behind.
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

    fn perform_quick_convert_clipboard(&mut self) -> Task<Message> {
        let clip = read_clipboard_text().unwrap_or_default();
        if clip.trim().is_empty() {
            return self.show_toast(ToastTone::Warn, "Clipboard đang trống — hãy sao chép văn bản trước.");
        }
        let detected = detect_charset(&clip);
        // If detected legacy charset, convert -> Unicode; if already Unicode, convert -> user's chosen conv_target (or VNI Windows if target==Unicode).
        let (src, dst) = if detected != Charset::Unicode {
            (detected, Charset::Unicode)
        } else {
            let dst = if self.conv_target.0 == Charset::Unicode {
                Charset::VniWindows
            } else {
                self.conv_target.0
            };
            (Charset::Unicode, dst)
        };
        let converted = convert_text(&clip, src, dst, false, TextCaseTransform::Keep);
        if write_clipboard_text(&converted) {
            self.conv_source = CharsetOpt(src);
            self.conv_target = CharsetOpt(dst);
            self.conv_input_content = text_editor::Content::with_text(&clip);
            self.conv_output_content = text_editor::Content::with_text(&converted);
            self.conv_detected_hint = Some(format!(
                "Tự nhận diện: {} → {}",
                CharsetOpt(src),
                CharsetOpt(dst)
            ));
            self.show_toast(
                ToastTone::Ok,
                format!(
                    "Đã chuyển mã nhanh Clipboard ({} → {}).",
                    CharsetOpt(src),
                    CharsetOpt(dst)
                ),
            )
        } else {
            self.show_toast(ToastTone::Err, "Không thể ghi kết quả chuyển mã vào Clipboard.")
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
        let mut tmp = SnippetStore::new();
        tmp.set_entries(self.store.active_profile().snippets.clone());
        let count = tmp.import_unikey_format(content);
        self.store.active_profile_mut().snippets = tmp.entries().to_vec();
        self.sync_snippets_and_save();
        self.show_toast(
            ToastTone::Ok,
            format!("Đã nhập {count} mục gõ tắt từ {source_label}."),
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

    pub fn theme(&self, id: window::Id) -> Theme {
        match self.windows.get(&id).copied() {
            Some(WindowKind::AiBar) => self.palette().iced_theme_ai_bar(),
            _ => self.studio_theme().iced_theme(),
        }
    }

    pub fn style(&self, theme: &Theme) -> iced::theme::Style {
        if matches!(theme, Theme::Custom(c) if c.to_string().starts_with("MinKey AI Bar")) {
            let p = self.palette();
            iced::theme::Style {
                background_color: p.bg_window,
                text_color: p.text_primary,
            }
        } else {
            self.studio_theme().application_style()
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let platform_sub = Subscription::run(platform_event_stream);
        let close_req_sub = window::close_requests().map(Message::WindowCloseRequested);
        let close_done_sub = window::close_events().map(Message::WindowClosed);

        let track_cursor = self.dashboard_id.is_some() && !self.effective_studio_is_lite();
        let event_sub = if track_cursor {
            iced::event::listen_with(listen_events_full)
        } else {
            iced::event::listen_with(listen_events_lite)
        };

        // 0% CPU when minimized to tray; 60fps spring animation only during dock hover/expand,
        // 30fps gentle aurora veil shimmer only while Dashboard is open in non-Lite mode.
        let ui_timer = if self.dashboard_id.is_some() {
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

        let update_timer = if self.store.auto_check_updates && self.capture_preview_dir.is_none() {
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
                // Clean up stale window references even when closed via OS Taskbar (`BUG-28`).
                self.windows.remove(&id);
                if self.dashboard_id == Some(id) {
                    self.dashboard_id = None;
                    self.dashboard_maximized = false;
                    self.command_palette_open = false;
                    self.glass_panel_open = false;
                    self.update_modal_open = false;
                    self.dock.set_hovered(false);
                    self.cursor_norm = [-1.0, -1.0];
                    self.sync_telemetry_flag();
                }
                if self.ai_bar_id == Some(id) {
                    self.ai_bar_id = None;
                    self.ai_bar_target_hwnd = 0;
                    self.ai_bar_busy = false;
                }
                Task::none()
            }
            Message::WindowMaximizedQueried(is_max) => {
                self.dashboard_maximized = is_max;
                Task::none()
            }
            Message::FileDropped(path) => {
                // Drag-and-drop `.txt` UniKey macro file anywhere on Dashboard (`FEAT-07`).
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if ext != "txt" {
                    return self.show_toast(
                        ToastTone::Warn,
                        "Chỉ hỗ trợ kéo-thả tệp gõ tắt UniKey / EVKey định dạng `.txt`.",
                    );
                }
                let fname = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("tệp .txt")
                    .to_string();
                match std::fs::metadata(&path) {
                    Ok(meta) if meta.len() > MAX_SNIPPET_IMPORT_BYTES as u64 => {
                        return self.show_toast(
                            ToastTone::Err,
                            "Tệp kéo-thả vượt quá giới hạn an toàn 2 MB.",
                        );
                    }
                    Err(e) => {
                        return self.show_toast(ToastTone::Err, format!("Không thể đọc tệp: {e}"));
                    }
                    Ok(_) => {}
                }
                match std::fs::read(&path) {
                    Ok(bytes) => match decode_text_bytes_utf8_or_utf16(&bytes) {
                        Ok(content) => {
                            self.active_tab = NavTab::Snippets;
                            self.import_unikey_content(&content, &fname)
                        }
                        Err(e) => self.show_toast(ToastTone::Err, e),
                    },
                    Err(e) => self.show_toast(ToastTone::Err, format!("Không thể đọc tệp: {e}")),
                }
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

                    if matches!(key, keyboard::Key::Named(keyboard::key::Named::Escape)) {
                        if self.ai_bar_id == Some(win_id) {
                            return self.close_ai_bar_window_ex(true);
                        }
                        if self.command_palette_open
                            || self.glass_panel_open
                            || self.update_modal_open
                        {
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
                self.sync_telemetry_flag();
                if sub == SystemSubTab::WindowsUpdates {
                    self.diagnostics_log_text = diagnostics::read_recent_logs(40);
                    return Self::refresh_autostart_async();
                }
                Task::none()
            }
            Message::ToggleCommandPalette => {
                self.command_palette_open = !self.command_palette_open;
                if self.command_palette_open {
                    self.glass_panel_open = false;
                }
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
                self.glass_panel_open = false;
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
            Message::SetCharset(CharsetOpt(cs)) => {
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
                self.store.active_profile_mut().engine.custom_keymap = CustomKeymap::default();
                self.sync_engine_and_save();
                self.show_toast(ToastTone::Ok, "Đã khôi phục bảng phím tuỳ chỉnh mặc định.")
            }
            Message::ResetEngineDefaults => {
                let keep_vi = self.engine().vietnamese_enabled;
                self.store.active_profile_mut().engine = EngineConfig {
                    vietnamese_enabled: keep_vi,
                    ..Default::default()
                };
                self.sync_engine_and_save();
                self.show_toast(ToastTone::Ok, "Đã khôi phục toàn bộ cài đặt bộ gõ về mặc định.")
            }
            Message::UserEnWordInputChanged(s) => {
                self.user_en_word_input = s;
                Task::none()
            }
            Message::AddUserEnWord => {
                let word = self.user_en_word_input.trim().to_ascii_lowercase();
                if word.is_empty() || word.contains(char::is_whitespace) {
                    return self.show_toast(
                        ToastTone::Warn,
                        "Hãy nhập 1 từ tiếng Anh/thuật ngữ không có khoảng trắng (vd: kubectl).",
                    );
                }
                let list = &mut self.store.active_profile_mut().engine.user_english_whitelist;
                if !list.iter().any(|w| w.eq_ignore_ascii_case(&word)) {
                    list.push(word.clone());
                    list.sort();
                }
                self.user_en_word_input.clear();
                self.sync_engine_and_save();
                self.show_toast(ToastTone::Ok, format!("Đã thêm \"{word}\" vào từ điển Tiếng Anh giữ nguyên."))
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
                let word = self.user_vn_word_input.trim().to_lowercase();
                if word.is_empty() || word.contains(char::is_whitespace) {
                    return self.show_toast(
                        ToastTone::Warn,
                        "Hãy nhập 1 từ tiếng Việt không có khoảng trắng (vd: bùng, xoã).",
                    );
                }
                let list = &mut self.store.active_profile_mut().engine.user_vietnamese_words;
                if !list.iter().any(|w| w.eq_ignore_ascii_case(&word)) {
                    list.push(word.clone());
                    list.sort();
                }
                self.user_vn_word_input.clear();
                self.sync_engine_and_save();
                self.show_toast(ToastTone::Ok, format!("Đã thêm \"{word}\" vào từ điển Tiếng Việt ngoại lệ."))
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
            Message::SetAiHotkeyPreset(preset) => {
                let hk = ai_hotkey_from_preset(preset.idx);
                let label = hk.display_label();
                let prof = self.store.active_profile_mut();
                prof.platform.ai_hotkey = hk;
                prof.ai.hotkey_label = label;
                self.sync_platform_and_save();
                Task::none()
            }
            Message::SetQuickConvertHotkeyPreset(preset) => {
                self.store
                    .active_profile_mut()
                    .platform
                    .quick_convert_hotkey = quick_convert_from_preset(preset.idx);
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
                self.show_toast(ToastTone::Ok, "Đã làm mới bàn phím Hook thành công.")
            }
            Message::PreviewFloatingHud => {
                if !self.platform().show_floating_hud {
                    return self.show_toast(
                        ToastTone::Warn,
                        "Floating Caret HUD đang tắt — hãy bật trước để xem thử nhãn nổi.",
                    );
                }
                let vi = self.engine().vietnamese_enabled;
                self.shared.emit(PlatformEvent::ModeChanged {
                    vietnamese_enabled: vi,
                    app_exe: "minkey-preview".to_string(),
                    hud_point: None,
                });
                self.show_toast(ToastTone::Info, "Đã hiển thị nhãn Floating HUD gần con trỏ.")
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
                self.store.typing_stats = TypingStats::default();
                self.persist_store();
                self.show_toast(ToastTone::Info, "Đã đặt lại thống kê gõ phím.")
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
            Message::PickAppExeRequested => Task::perform(
                async {
                    let handle = rfd::AsyncFileDialog::new()
                        .set_title("Chọn tệp ứng dụng (.exe)")
                        .add_filter("Ứng dụng Windows", &["exe"])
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
            ),
            Message::AppExePicked(opt) => {
                if let Some(exe) = opt {
                    self.new_app_exe = exe;
                }
                Task::none()
            }
            Message::AddPerAppRule => {
                let exe = normalize_exe_input(&self.new_app_exe);
                if exe.is_empty() {
                    return self.show_toast(
                        ToastTone::Warn,
                        "Hãy nhập tên tệp .exe (ví dụ: code.exe) hoặc chọn từ nút Duyệt.",
                    );
                }
                self.store
                    .active_profile_mut()
                    .platform
                    .per_app_rules
                    .insert(exe.clone(), self.new_app_rule.0);
                self.new_app_exe.clear();
                self.sync_platform_and_save();
                self.show_toast(ToastTone::Ok, format!("Đã lưu quy tắc cho {exe}."))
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
            Message::SetPerAppCharset(exe, OptionalCharsetOpt(cs)) => {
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
            Message::SetPerAppMethod(exe, OptionalMethodOpt(m)) => {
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
            Message::SetPerAppSnippets(exe, OptionalSnippetsOpt(sn)) => {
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
                let mut current = editor_text_trimmed_end_nl(&self.snippet_expansion_content);
                current.push_str(var);
                self.snippet_expansion_content = text_editor::Content::with_text(&current);
                Task::none()
            }
            Message::SnippetSave => {
                let trigger = self.snippet_trigger.trim().to_string();
                let expansion = editor_text_trimmed_end_nl(&self.snippet_expansion_content);
                if trigger.is_empty() || expansion.trim().is_empty() {
                    return self.show_toast(
                        ToastTone::Warn,
                        "Cần nhập cả từ viết tắt và nội dung thay thế.",
                    );
                }
                let category = if self.snippet_category.trim().is_empty() {
                    "Tuỳ chỉnh".to_string()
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
                self.show_toast(ToastTone::Ok, format!("Đã lưu gõ tắt \"{trigger}\"."))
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
                self.sync_snippets_and_save();
                self.show_toast(ToastTone::Info, format!("Đã xoá gõ tắt \"{trigger}\"."))
            }
            Message::SnippetResetDefaults => {
                self.store.active_profile_mut().snippets =
                    SnippetStore::with_defaults().entries().to_vec();
                self.snippet_category_filter = None;
                self.sync_snippets_and_save();
                self.show_toast(ToastTone::Ok, "Đã khôi phục bộ gõ tắt mặc định.")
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
                let raw = self.snippet_paste_content.text();
                if raw.trim().is_empty() {
                    return self.show_toast(
                        ToastTone::Warn,
                        "Hãy dán ít nhất 1 dòng `từ_tắt:nội dung` trước khi nhập.",
                    );
                }
                self.snippet_paste_content = text_editor::Content::new();
                self.snippet_paste_open = false;
                self.import_unikey_content(&raw, "khung dán UniKey")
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
                    if bytes.len() > MAX_SNIPPET_IMPORT_BYTES {
                        return Err("Tệp vượt quá giới hạn an toàn 2 MB.".to_string());
                    }
                    decode_text_bytes_utf8_or_utf16(&bytes)
                },
                Message::SnippetImportFileLoaded,
            ),
            Message::SnippetImportFileLoaded(res) => match res {
                Ok(content) => self.import_unikey_content(&content, "tệp UniKey"),
                Err(e) if !e.is_empty() => self.show_toast(ToastTone::Err, e),
                Err(_) => Task::none(),
            },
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
            Message::SnippetExportCompleted(res) => match res {
                Ok(msg) => self.show_toast(ToastTone::Ok, msg),
                Err(e) if !e.is_empty() => self.show_toast(ToastTone::Err, e),
                Err(_) => Task::none(),
            },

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
                let provider = self.active_profile().ai.provider.clone();
                let secret = self.ai_api_key_input.trim().to_string();
                if secret.is_empty() {
                    return self.show_toast(ToastTone::Warn, "Vui lòng nhập API Key trước khi lưu.");
                }
                match save_api_key(&provider, &secret) {
                    Ok(()) => {
                        self.store.active_profile_mut().ai.has_api_key = true;
                        self.ai_api_key_input.clear();
                        self.persist_store();
                        self.show_toast(
                            ToastTone::Ok,
                            "Đã mã hoá và lưu API Key vào Windows Credential Manager.",
                        )
                    }
                    Err(e) => self.show_toast(ToastTone::Err, e.to_string()),
                }
            }
            Message::DeleteAiApiKey => {
                let provider = self.active_profile().ai.provider.clone();
                let _ = delete_api_key(&provider);
                self.store.active_profile_mut().ai.has_api_key = false;
                self.persist_store();
                self.show_toast(ToastTone::Info, "Đã xoá API Key khỏi Windows Vault.")
            }
            Message::TestAiConnection => {
                let ai = self.active_profile().ai.clone();
                if matches!(ai.provider.as_str(), "openai" | "ollama" | "gemini")
                    && !ai.endpoint_url.trim().is_empty()
                    && let Err(e) =
                        validate_ai_endpoint_url(&ai.endpoint_url, ai.provider == "ollama")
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
                            .map(|r| {
                                format!("Kết nối thành công ({} ms) · {}", r.elapsed_ms, r.model)
                            })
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
            Message::RefreshOllamaModels => {
                if self.ollama_scanning {
                    return Task::none();
                }
                self.ollama_scanning = true;
                let ep = self.active_profile().ai.endpoint_url.clone();
                Task::perform(
                    async move { list_ollama_models(&ep).await.map_err(|e| e.to_string()) },
                    Message::OllamaModelsLoaded,
                )
            }
            Message::OllamaModelsLoaded(res) => {
                self.ollama_scanning = false;
                match res {
                    Ok(models) => {
                        let count = models.len();
                        self.ollama_models = models;
                        if count == 0 {
                            return self.show_toast(
                                ToastTone::Warn,
                                "Ollama đang chạy nhưng chưa kéo model nào (chạy `ollama pull qwen2.5:7b`).",
                            );
                        }
                        self.show_toast(
                            ToastTone::Ok,
                            format!("Đã quét thấy {count} model Ollama đang có sẵn."),
                        )
                    }
                    Err(e) => self.show_toast(ToastTone::Warn, e),
                }
            }
            Message::SelectOllamaModel(model) => {
                let ai = &mut self.store.active_profile_mut().ai;
                ai.model = model.clone();
                ai.sync_active_slot();
                self.persist_store();
                self.show_toast(ToastTone::Ok, format!("Đã chọn model Ollama: {model}"))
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
                let name = self.ai_preset_name_input.trim().to_string();
                let instruction = self.ai_preset_instr_input.trim().to_string();
                if name.is_empty() || instruction.is_empty() {
                    return self.show_toast(
                        ToastTone::Warn,
                        "Hãy nhập cả tên Preset và câu lệnh hướng dẫn cho AI.",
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
                self.show_toast(ToastTone::Ok, format!("Đã lưu Preset AI \"{name}\"."))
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
            Message::LaunchCliLogin(provider) => match launch_cli_login_terminal(&provider) {
                Ok(()) => self.show_toast(
                    ToastTone::Ok,
                    "Đã mở cửa sổ Terminal (quyền Standard User) để đăng nhập CLI OAuth.",
                ),
                Err(e) => self.show_toast(ToastTone::Err, e),
            },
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
                let buf = self.ai_bar_result.get_or_insert_with(String::new);
                buf.push_str(&delta);
                self.ai_bar_result_content = text_editor::Content::with_text(buf);
                Task::none()
            }
            Message::AiBarStreamFinished(seq, res) => {
                if seq != self.ai_bar_request_seq {
                    return Task::none();
                }
                self.ai_bar_busy = false;
                match res {
                    Ok((text_out, ms)) => {
                        self.ai_bar_result_content = text_editor::Content::with_text(&text_out);
                        self.ai_bar_result = Some(text_out.clone());
                        self.ai_bar_elapsed_ms = Some(ms);
                        self.ai_bar_error = None;
                        let label = self
                            .ai_bar_last_action
                            .as_ref()
                            .map(action_short_label)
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
                self.ai_bar_request_seq = self.ai_bar_request_seq.wrapping_add(1);
                self.ai_bar_busy = false;
                self.ai_bar_error = Some("Đã huỷ yêu cầu AI.".to_string());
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
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(60));
                        let _ = commit_inline_replacement(target, &output);
                    });
                } else {
                    let _ = write_clipboard_text(&output);
                }
                close_task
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
                let clip = read_clipboard_text().unwrap_or_default();
                if clip.trim().is_empty() {
                    self.ai_bar_error = Some(
                        "Clipboard đang trống — hãy nhấn Copy câu trả lời trên trình duyệt trước."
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
                        "Clipboard vẫn đang chứa prompt gốc của MinKey — hãy sao chép câu trả lời từ AI trên trình duyệt trước khi dán!"
                            .to_string(),
                    );
                    return Task::none();
                }
                let target = self.ai_bar_target_hwnd;
                let close_task = self.close_ai_bar_window_ex(false);
                if target != 0 {
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(60));
                        let _ = commit_inline_replacement(target, &clip);
                    });
                }
                close_task
            }

            /* ---------------- Theme, Language, Accent, VisionOS Glass, Floating Dock & Performance ---------------- */
            Message::BackdropUpdated(status) => {
                self.backdrop_status = status;
                Task::none()
            }
            Message::ToggleUiLanguage => {
                self.store.ui_lang_vi = !self.store.ui_lang_vi;
                self.persist_store();
                Task::none()
            }
            Message::SetThemeMode(mode) => {
                self.store.ui_theme = theme_mode_to_id(mode).to_string();
                self.refresh_backdrop();
                self.sync_hud_prefs();
                self.persist_store();
                self.apply_dwm_style_all()
            }
            Message::CycleThemeMode => {
                let next = self.effective_theme_mode().next();
                self.update(Message::SetThemeMode(next))
            }
            Message::SetTheme(theme) => {
                self.store.ui_theme = normalize_ui_theme(&theme);
                self.windows_uses_light = query_windows_apps_use_light_theme();
                self.refresh_backdrop();
                self.sync_hud_prefs();
                self.persist_store();
                self.apply_dwm_style_all()
            }
            Message::ToggleTheme => self.update(Message::CycleThemeMode),
            Message::SetAccent(acc) => {
                self.store.ui_accent = normalize_ui_accent(acc.as_str());
                self.refresh_backdrop();
                self.sync_hud_prefs();
                self.persist_store();
                Task::none()
            }
            Message::DockHover(hovered) => {
                self.dock.set_hovered(hovered);
                Task::none()
            }
            Message::ToggleDockPin => {
                self.dock.toggle_pin();
                self.store.dock_pinned = self.dock.pinned;
                self.persist_store();
                Task::none()
            }
            Message::ToggleGlassPanel => {
                // Appearance & Glass Effects live exclusively inside System Settings
                self.glass_panel_open = false;
                self.command_palette_open = false;
                self.active_tab = NavTab::System;
                Task::none()
            }
            Message::SetGlassPreset(preset) => {
                self.glass = preset;
                self.store.glass = PersistedGlassSettings::from_glass_settings(self.glass);
                self.persist_store();
                self.apply_dashboard_backdrop()
            }
            Message::SetBackdropFrost(val) => {
                self.glass = self.glass.with_backdrop_frost(val);
                self.store.glass = PersistedGlassSettings::from_glass_settings(self.glass);
                self.schedule_glass_debounced_save()
            }
            Message::SetMenuExpandedFrost(val) => {
                self.glass = self.glass.with_menu_expanded_frost(val);
                self.store.glass = PersistedGlassSettings::from_glass_settings(self.glass);
                self.schedule_glass_debounced_save()
            }
            Message::SetBlurMode(blur_mode) => {
                self.glass.blur_mode = blur_mode;
                self.store.glass = PersistedGlassSettings::from_glass_settings(self.glass);
                self.persist_store();
                self.apply_dashboard_backdrop()
            }
            Message::GlassDebouncedSave(seq) => {
                if self.glass_save_seq == seq {
                    self.persist_store();
                }
                Task::none()
            }
            Message::DashboardCursorMoved(win_id, pos) => {
                if self.dashboard_id == Some(win_id) {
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
                    self.dashboard_size = size;
                }
                Task::none()
            }
            Message::UiTick(dt) => {
                self.dock.tick(dt);
                if !self.effective_studio_is_lite() {
                    self.shader_phase += dt;
                }
                Task::none()
            }
            Message::SetPerformanceMode(mode) => {
                self.store.performance_mode = normalize_performance_mode(&mode);
                if !self.is_lite() {
                    diagnostics::clear_gpu_fallback_flag();
                }
                self.sync_hud_prefs();
                self.persist_store();
                if self.renderer_restart_needed() {
                    let msg = if self.is_lite() {
                        "Đã chọn Siêu nhẹ — khởi động lại nhanh trong Hệ thống để chuyển hẳn sang CPU (0 MB VRAM)."
                    } else {
                        "Đã chọn Đẹp đầy đủ (GPU) — khởi động lại nhanh trong Hệ thống để bật tăng tốc GPU."
                    };
                    return self.show_toast(ToastTone::Info, msg);
                }
                Task::none()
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
                let Ok(exe) = std::env::current_exe() else {
                    return self.show_toast(
                        ToastTone::Err,
                        "Không xác định được đường dẫn thực thi của MinKey.",
                    );
                };
                // Clear persistent `wgpu_fallback.flag` whenever the user intentionally relaunches
                // into GPU mode (`quality` or `auto` on GPU-capable hardware) so it never loops back!
                if !self.is_lite() {
                    diagnostics::clear_gpu_fallback_flag();
                } else {
                    diagnostics::mark_wgpu_boot_succeeded();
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
                            format!("Không thể khởi động lại MinKey: {e}"),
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
                let raw = editor_text_trimmed_end_nl(&self.conv_input_content);
                if raw.trim().is_empty() {
                    return self.show_toast(
                        ToastTone::Warn,
                        "Hãy dán văn bản vào ô gốc trước khi nhận diện bảng mã.",
                    );
                }
                let detected = detect_charset(&raw);
                self.conv_source = CharsetOpt(detected);
                if detected != Charset::Unicode {
                    self.conv_target = CharsetOpt(Charset::Unicode);
                }
                let hint = format!("Đã nhận diện bảng mã nguồn: {}", CharsetOpt(detected));
                self.conv_detected_hint = Some(hint.clone());
                self.show_toast(ToastTone::Ok, hint)
            }
            Message::ConvRun => {
                let raw = editor_text_trimmed_end_nl(&self.conv_input_content);
                let out = convert_text(
                    &raw,
                    self.conv_source.0,
                    self.conv_target.0,
                    self.conv_strip_diacritics,
                    self.conv_case.0,
                );
                self.conv_output_content = text_editor::Content::with_text(&out);
                Task::none()
            }
            Message::ConvPasteAndRun => {
                let clip = read_clipboard_text().unwrap_or_default();
                if clip.trim().is_empty() {
                    return self.show_toast(ToastTone::Warn, "Clipboard đang trống.");
                }
                let detected = detect_charset(&clip);
                if detected != Charset::Unicode {
                    self.conv_source = CharsetOpt(detected);
                    self.conv_target = CharsetOpt(Charset::Unicode);
                    self.conv_detected_hint =
                        Some(format!("Tự nhận diện: {}", CharsetOpt(detected)));
                }
                self.conv_input_content = text_editor::Content::with_text(&clip);
                let out = convert_text(
                    &clip,
                    self.conv_source.0,
                    self.conv_target.0,
                    self.conv_strip_diacritics,
                    self.conv_case.0,
                );
                self.conv_output_content = text_editor::Content::with_text(&out);
                if !out.is_empty() {
                    let _ = write_clipboard_text(&out);
                    return self.show_toast(
                        ToastTone::Ok,
                        "Đã tự nhận diện, chuyển mã Clipboard và sao chép lại kết quả.",
                    );
                }
                Task::none()
            }
            Message::QuickConvertClipboardNow => self.perform_quick_convert_clipboard(),
            Message::ConvCopyOutput => {
                let out = editor_text_trimmed_end_nl(&self.conv_output_content);
                if !out.is_empty() {
                    let _ = write_clipboard_text(&out);
                    return self.show_toast(ToastTone::Ok, "Đã sao chép kết quả chuyển mã.");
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
                        format!("Đã chuyển sang hồ sơ \"{}\".", prof.name),
                    );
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
                    return self.show_toast(ToastTone::Warn, "Hãy nhập tên hồ sơ mới.");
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
                self.show_toast(ToastTone::Ok, format!("Đã tạo hồ sơ \"{name}\"."))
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
                self.profile_confirm_delete = None;
                if self.store.profiles.len() <= 1 {
                    return self.show_toast(ToastTone::Warn, "Phải giữ lại ít nhất 1 hồ sơ.");
                }
                self.store.profiles.retain(|p| p.id != id);
                if self.store.active_profile_id == id {
                    let first_id = self.store.profiles[0].id.clone();
                    return self.update(Message::SwitchProfile(first_id));
                }
                self.sync_tray_profiles();
                self.persist_store();
                self.show_toast(ToastTone::Info, "Đã xoá hồ sơ thành công.")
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
            Message::ExportProfileFinished(res) => match res {
                Ok(msg) => self.show_toast(ToastTone::Ok, msg),
                Err(e) if !e.is_empty() => self.show_toast(ToastTone::Err, e),
                Err(_) => Task::none(),
            },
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
                    if bytes.len() > 5 * 1024 * 1024 {
                        return Err("Tệp sao lưu vượt quá 5 MB.".to_string());
                    }
                    String::from_utf8(bytes)
                        .map_err(|_| "Tệp sao lưu không phải UTF-8 hợp lệ.".to_string())
                },
                Message::ImportProfileLoaded,
            ),
            Message::ImportProfileLoaded(res) => match res {
                Ok(raw) => match serde_json::from_str::<PersistentStore>(&raw) {
                    Ok(mut parsed) if !parsed.profiles.is_empty() => {
                        parsed.sanitize_and_deduplicate();
                        for prof in &mut parsed.profiles {
                            prof.ai.has_api_key = has_api_key(&prof.ai.provider);
                        }
                        self.store = parsed;
                        self.glass = self.store.glass.to_glass_settings();
                        self.dock = if self.store.dock_pinned {
                            FloatingDockState::pinned_expanded()
                        } else {
                            FloatingDockState::compact_minimal()
                        };
                        let active = self.store.active_profile().clone();
                        self.shared.update_engine_config(active.engine);
                        self.shared.update_platform_settings(active.platform);
                        self.shared.set_snippets(active.snippets);
                        self.shared.set_ai_hotkey_enabled(active.ai.enabled);
                        self.sync_tray_profiles();
                        self.refresh_backdrop();
                        self.sync_hud_prefs();
                        self.persist_store();
                        let toast_task = self.show_toast(
                            ToastTone::Ok,
                            "Đã khôi phục cấu hình MinKey thành công.",
                        );
                        Task::batch([toast_task, self.apply_dwm_style_all()])
                    }
                    _ => self.show_toast(
                        ToastTone::Err,
                        "Tệp JSON không đúng định dạng cấu hình MinKey.",
                    ),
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
                let msg = if enabled {
                    "Đã bật tự khởi động cùng Windows."
                } else {
                    "Đã tắt tự khởi động cùng Windows."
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
                self.store.auto_elevate_admin = v;
                self.persist_store();
                if v && !can_use_elevated_auto_start() {
                    return self.show_toast(
                        ToastTone::Warn,
                        "Chỉ hỗ trợ nâng quyền tự động khi cài đặt trong Program Files (bản Portable chạy quyền Standard để bảo mật).",
                    );
                }
                if self.autostart.enabled {
                    return self.apply_autostart_async(true, "Đã cập nhật quyền tác vụ khởi động Windows.");
                }
                Task::none()
            }
            Message::SyncAutoStartNow => {
                self.apply_autostart_async(true, "Đã đồng bộ tác vụ khởi động Windows.")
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
                match set_portable_local_config_mode(enable, &self.store) {
                    Ok(path) => {
                        self.portable_local_config = enable;
                        self.show_toast(
                            ToastTone::Ok,
                            if enable {
                                format!("Đã bật lưu cấu hình Portable cạnh .exe ({})", path.display())
                            } else {
                                format!("Đã chuyển lại lưu cấu hình trong AppData ({})", path.display())
                            },
                        )
                    }
                    Err(e) => self.show_toast(ToastTone::Err, e),
                }
            }
            Message::RefreshDiagnosticLogs => {
                self.diagnostics_log_text = diagnostics::read_recent_logs(60);
                self.show_toast(ToastTone::Info, "Đã làm mới nhật ký chẩn đoán.")
            }
            Message::ClearDiagnosticLogs => {
                diagnostics::clear_logs();
                self.diagnostics_log_text = diagnostics::read_recent_logs(60);
                self.show_toast(ToastTone::Info, "Đã xoá tệp nhật ký chẩn đoán.")
            }
            Message::ExportDiagnosticReport => {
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
                            .set_title("Xuất báo cáo chẩn đoán MinKey")
                            .set_file_name("minkey_diagnostic_report.txt")
                            .add_filter("Text Report", &["txt"])
                            .save_file()
                            .await;
                        let Some(file) = handle else {
                            return Err(String::new());
                        };
                        file.write(report.as_bytes())
                            .await
                            .map_err(|e| format!("Lỗi ghi báo cáo chẩn đoán: {e}"))?;
                        Ok("Đã xuất báo cáo chẩn đoán MinKey thành công.".to_string())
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
                        Task::none()
                    }
                    Ok(None) => {
                        if manual {
                            self.update_status_msg = Some(format!(
                                "Bạn đang dùng phiên bản mới nhất (v{}).",
                                env!("CARGO_PKG_VERSION")
                            ));
                            return self
                                .show_toast(ToastTone::Ok, "MinKey đã là phiên bản mới nhất.");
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
                        self.update(Message::SetPerAppRule(exe_name, AppRuleOpt(rule)))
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
                    diagnostics::log_line(
                        "WARN",
                        &format!("Hook watchdog recovered hook (#{reinstall_count})."),
                    );
                    self.show_toast(
                        ToastTone::Info,
                        format!("Watchdog đã tự khôi phục Hook (lần #{reinstall_count})."),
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
                        self.store.ui_theme = "vision_glass".to_string();
                        self.store.ui_accent = "indigo".to_string();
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
                            self.apply_dashboard_backdrop(),
                            Task::perform(
                                async { tokio::time::sleep(Duration::from_millis(350)).await },
                                |()| Message::CapturePreviewTick,
                            ),
                        ])
                    }
                    1 => {
                        self.capture_step = 2;
                        window::screenshot(dash_id).map(|s| {
                            Message::CapturePreviewSaved("vision_glass_dark.png".to_string(), s)
                        })
                    }
                    2 => {
                        self.store.ui_theme = "vision_glass_light".to_string();
                        self.refresh_backdrop();
                        self.active_tab = NavTab::Control;
                        self.capture_step = 3;
                        Task::batch([
                            self.apply_dashboard_backdrop(),
                            Task::perform(
                                async { tokio::time::sleep(Duration::from_millis(350)).await },
                                |()| Message::CapturePreviewTick,
                            ),
                        ])
                    }
                    3 => {
                        self.capture_step = 4;
                        window::screenshot(dash_id).map(|s| {
                            Message::CapturePreviewSaved("vision_glass_light.png".to_string(), s)
                        })
                    }
                    4 => {
                        self.store.ui_theme = "vision_glass".to_string();
                        self.refresh_backdrop();
                        self.active_tab = NavTab::System;
                        self.system_sub_tab = SystemSubTab::PerformanceTheme;
                        self.capture_step = 5;
                        Task::batch([
                            self.apply_dashboard_backdrop(),
                            Task::perform(
                                async { tokio::time::sleep(Duration::from_millis(350)).await },
                                |()| Message::CapturePreviewTick,
                            ),
                        ])
                    }
                    5 => {
                        self.capture_step = 6;
                        window::screenshot(dash_id).map(|s| {
                            Message::CapturePreviewSaved("vision_glass_system.png".to_string(), s)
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
        self.glass_panel_open = false;
        self.update_modal_open = false;
        self.dashboard_maximized = false;
        self.dock.set_hovered(false);
        self.cursor_norm = [-1.0, -1.0];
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
        let ai = self.active_profile().ai.clone();
        let source = editor_text_trimmed_end_nl(&self.ai_bar_source_content);
        let is_custom = matches!(action, AiQuickAction::Custom { .. });
        if source.trim().is_empty() && !is_custom {
            self.ai_bar_error = Some(
                "Hãy bôi đen văn bản trước khi nhấn phím tắt AI hoặc nhập nội dung vào ô trên."
                    .to_string(),
            );
            return Task::none();
        }
        self.ai_bar_last_action = Some(action.clone());

        // Web Companion mode: zero WebView — copy prompt & open default browser (de-elevated)!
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
                    self.ai_bar_last_web_prompt = Some(prompt);
                    self.ai_bar_result = None;
                    self.ai_bar_result_content = text_editor::Content::new();
                    self.ai_bar_error = None;
                }
                Err(e) => {
                    self.ai_bar_error = Some(format!("Không thể mở trình duyệt mặc định: {e}"));
                }
            }
            return Task::none();
        }

        // Headless CLI or API/Ollama execution with live SSE streaming (`FEAT-10`)!
        self.ai_bar_request_seq = self.ai_bar_request_seq.wrapping_add(1);
        let seq = self.ai_bar_request_seq;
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
                    let mut delta_tx = sender.clone();
                    let res = run_inline_action_streaming(&runtime_cfg, &action, &source, |chunk| {
                        let _ = delta_tx
                            .try_send(Message::AiBarStreamDelta(seq, chunk.to_string()));
                    })
                    .await
                    .map(|r| (r.output_text, r.elapsed_ms))
                    .map_err(|e| e.to_string());
                    let _ = sender.send(Message::AiBarStreamFinished(seq, res)).await;
                }),
                |m| m,
            )
        } else {
            Task::perform(
                async move {
                    run_inline_action(&runtime_cfg, &action, &source)
                        .await
                        .map(|r| (r.output_text, r.elapsed_ms))
                        .map_err(|e| e.to_string())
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
        let t = p.to_studio_theme();
        let is_vi = self.ui_is_vi();

        // 1. MinDesign v3.2 Borderless Spatial Floating Header (Brand · Ctrl+K · Mode / VI-EN UI / Win controls)
        let subtitle = if self.render_lite() {
            "Lite CPU · 0 MB VRAM"
        } else if is_vi {
            "Royal Iris · Tối giản Tập trung"
        } else {
            "Royal Iris · Ultra-Minimal Focus"
        };
        let header = spatial_header(TitlebarProps {
            theme: t,
            subtitle,
            version: concat!("v", env!("CARGO_PKG_VERSION")),
            is_vi,
            on_toggle_mode: None,
            on_toggle_lang: Message::ToggleUiLanguage,
            on_open_palette: Some(Message::ToggleCommandPalette),
            on_minimize: Some(Message::MinimizeWindow(id)),
            on_maximize: Some(Message::ToggleMaximizeWindow(id)),
            on_close: Some(Message::CloseDashboardToTray),
            on_drag: Some(Message::DragWindow(id)),
        });

        // 2. Slim Collapsed Left Hover-Expand Pill Dock (`compact_minimal`: 60px -> 208px high-frost Z-overlay)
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

        // 3. Main Tab Page Stage (Option 2 Ultra-Minimal Focus on Control; harmonized frosted glass on secondary pages)
        let page: Element<'_, Message> = match self.active_tab {
            NavTab::Control => views::control_view::view(self, p),
            NavTab::Engine => views::engine_view::view(self, p),
            NavTab::Apps => views::apps_view::view(self, p),
            NavTab::Snippets => views::snippets_view::view(self, p),
            NavTab::Ai => views::ai_view::view(self, p),
            NavTab::System => views::system_view::view(self, p),
        };

        // 4. Clean Bottom Floating Dock (Theme, Shared Moods & Glass live inside System Settings)
        let bottom_dock = self.available_update.as_ref().map(|upd| {
            let upd_row = row![button(status_pill(
                p,
                PillTone::Ok,
                format!("↑ v{}", upd.latest_version),
            ))
            .padding(0)
            .style(ghost_btn_style(t, false, 999.0))
            .on_press(Message::OpenUpdateModal)]
            .align_y(Alignment::Center);
            bottom_action_dock(t, upd_row)
        });

        // 5. Elevated Modal / Toast Layer (Z3)
        let modal_overlay = if self.command_palette_open {
            Some(views::overlays::command_palette_modal(self, p))
        } else if self.update_modal_open {
            Some(views::overlays::update_modal(self, p))
        } else {
            self.toast
                .as_ref()
                .map(|(tone, msg)| views::overlays::floating_toast_overlay(*tone, msg, p))
        };

        // 6. Compose 4-Layer VisionOS Spatial Shell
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

fn map_shared_event(ev: Event, status: iced::event::Status, win_id: window::Id) -> Option<Message> {
    match ev {
        Event::Window(window::Event::FileDropped(path)) => Some(Message::FileDropped(path)),
        Event::Window(window::Event::Resized(size)) => {
            Some(Message::DashboardResized(win_id, size))
        }
        Event::Keyboard(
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
        other => map_shared_event(other, status, win_id),
    }
}

fn listen_events_lite(
    ev: Event,
    status: iced::event::Status,
    win_id: window::Id,
) -> Option<Message> {
    map_shared_event(ev, status, win_id)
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

fn action_short_label(action: &AiQuickAction) -> String {
    match action {
        AiQuickAction::RestoreAccentsAndFix => "Sửa dấu".to_string(),
        AiQuickAction::TranslateBilingual => "Dịch song ngữ".to_string(),
        AiQuickAction::RewriteProfessional => "Chuyên nghiệp".to_string(),
        AiQuickAction::RewriteConcise => "Viết gọn".to_string(),
        AiQuickAction::Custom { instruction } => {
            let short: String = instruction.chars().take(18).collect();
            if instruction.chars().count() > 18 {
                format!("{short}…")
            } else {
                short
            }
        }
    }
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
pub fn decode_text_bytes_utf8_or_utf16(bytes: &[u8]) -> Result<String, String> {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let body = &bytes[2..];
        if !body.len().is_multiple_of(2) {
            return Err("Tệp UTF-16 LE có độ dài byte lẻ không hợp lệ.".to_string());
        }
        let u16s: Vec<u16> = body
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16(&u16s)
            .map_err(|_| "Không thể giải mã tệp UTF-16 LE.".to_string());
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let body = &bytes[2..];
        if !body.len().is_multiple_of(2) {
            return Err("Tệp UTF-16 BE có độ dài byte lẻ không hợp lệ.".to_string());
        }
        let u16s: Vec<u16> = body
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16(&u16s)
            .map_err(|_| "Không thể giải mã tệp UTF-16 BE.".to_string());
    }
    let slice = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    String::from_utf8(slice.to_vec())
        .map_err(|_| "Tệp không phải định dạng UTF-8 hoặc UTF-16 (UniKey) hợp lệ.".to_string())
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
    let w = shot.size.width;
    let h = shot.size.height;
    let rgba = &shot.rgba;
    let stride = (w as usize) * 4;
    if rgba.len() < stride * (h as usize) {
        return Err("Screenshot buffer too small".to_string());
    }

    let mut raw = Vec::with_capacity((stride + 1) * (h as usize));
    for y in 0..h as usize {
        raw.push(0u8);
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

        // Verify VisionOS v3.1 5-mode & software-renderer fallback safety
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

            // In tiny-skia CPU fallback (`force_lite = true`), never claim translucent/GPU shader active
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

        // Verify Royal Iris default & all Shared Moods resolve cleanly across ThemeModes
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
        // On a capable machine, "auto" resolves to "quality" (configured_lite = false).
        let eff_auto = resolve_effective_performance_mode("auto", &capable_hw);
        assert_eq!(eff_auto, "quality");
        let configured_lite = eff_auto == "lite";
        assert!(!configured_lite);

        // When launched under `wgpu_fallback.flag` (`launch_renderer_is_lite = true`),
        // runtime renders Lite CPU AND signals restart needed until fallback flag is cleared.
        let launch_fallback_lite = true;
        assert!(should_render_lite(configured_lite, launch_fallback_lite));
        assert!(configured_lite != launch_fallback_lite);

        // After `RelaunchForRenderer` clears `wgpu_fallback.flag`, next launch boots wgpu (`launch_renderer_is_lite = false`)
        // -> restart banner disappears cleanly!
        let launch_gpu_ok = false;
        assert!(!should_render_lite(configured_lite, launch_gpu_ok));
        assert!(configured_lite == launch_gpu_ok);
    }
}
