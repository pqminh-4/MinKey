use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;

use iced::keyboard;
use iced::widget::text_editor;
use iced::{Point, Size, window};
use minkey_ai::{AiQuickAction, CliLoginStatus};
use minkey_core::{
    Charset, InputMethod, SyllableBreakdown, TextCaseTransform, Tone, ToneStyle, VnLetter,
    breakdown_syllable,
};
use minkey_platform_win::{
    AppInputRule, AutoStartStatus, CapturedSelection, CustomHotkey, InjectionMode, PerAppOverride,
    PlatformEvent,
};
use minstudio_ui::{BackdropBlurMode, BackdropStatus, GlassSettings, ThemeMode};

use crate::i18n::{app_rule_label, case_transform_label, charset_label, input_method_name, tr};
use crate::theme::AccentId;
use crate::updater::{UpdateInfo, UpdateProgress};

pub const COMMAND_PALETTE_INPUT_ID: &str = "minkey-command-palette-input";
pub const COMMAND_PALETTE_SCROLL_ID: &str = "minkey-command-palette-scroll";
pub const MAX_SNIPPET_IMPORT_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_APP_ICON_CACHE: usize = 64;

/* ============================================================================
UI Navigation & Bilingual Selectable Wrapper Enums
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

/// Target slot for the interactive global Hotkey Recorder in Engine settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyRecordTarget {
    ViToggle,
    AiBar,
    QuickConvert,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CharsetOpt {
    pub value: Charset,
    pub is_vi: bool,
}

impl CharsetOpt {
    pub const fn new(value: Charset, is_vi: bool) -> Self {
        Self { value, is_vi }
    }

    pub const ALL_VI: [CharsetOpt; 5] = [
        Self::new(Charset::Unicode, true),
        Self::new(Charset::UnicodeComposite, true),
        Self::new(Charset::VniWindows, true),
        Self::new(Charset::Tcvn3, true),
        Self::new(Charset::Cp1258, true),
    ];

    pub const ALL_EN: [CharsetOpt; 5] = [
        Self::new(Charset::Unicode, false),
        Self::new(Charset::UnicodeComposite, false),
        Self::new(Charset::VniWindows, false),
        Self::new(Charset::Tcvn3, false),
        Self::new(Charset::Cp1258, false),
    ];

    pub const fn all(is_vi: bool) -> &'static [CharsetOpt; 5] {
        if is_vi { &Self::ALL_VI } else { &Self::ALL_EN }
    }
}

impl fmt::Display for CharsetOpt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(charset_label(self.value, self.is_vi))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptionalCharsetOpt {
    pub value: Option<Charset>,
    pub is_vi: bool,
}

impl OptionalCharsetOpt {
    pub const fn new(value: Option<Charset>, is_vi: bool) -> Self {
        Self { value, is_vi }
    }

    pub const ALL_VI: [OptionalCharsetOpt; 6] = [
        Self::new(None, true),
        Self::new(Some(Charset::Unicode), true),
        Self::new(Some(Charset::UnicodeComposite), true),
        Self::new(Some(Charset::VniWindows), true),
        Self::new(Some(Charset::Tcvn3), true),
        Self::new(Some(Charset::Cp1258), true),
    ];

    pub const ALL_EN: [OptionalCharsetOpt; 6] = [
        Self::new(None, false),
        Self::new(Some(Charset::Unicode), false),
        Self::new(Some(Charset::UnicodeComposite), false),
        Self::new(Some(Charset::VniWindows), false),
        Self::new(Some(Charset::Tcvn3), false),
        Self::new(Some(Charset::Cp1258), false),
    ];

    pub const fn all(is_vi: bool) -> &'static [OptionalCharsetOpt; 6] {
        if is_vi { &Self::ALL_VI } else { &Self::ALL_EN }
    }
}

impl fmt::Display for OptionalCharsetOpt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.value {
            None => f.write_str(tr(self.is_vi, "Mã: Theo hồ sơ", "Charset: Profile default")),
            Some(c) => write!(
                f,
                "{}: {}",
                tr(self.is_vi, "Mã", "Charset"),
                charset_label(c, self.is_vi)
            ),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptionalMethodOpt {
    pub value: Option<InputMethod>,
    pub is_vi: bool,
}

impl OptionalMethodOpt {
    pub const fn new(value: Option<InputMethod>, is_vi: bool) -> Self {
        Self { value, is_vi }
    }

    pub const ALL_VI: [OptionalMethodOpt; 6] = [
        Self::new(None, true),
        Self::new(Some(InputMethod::Telex), true),
        Self::new(Some(InputMethod::SimpleTelex), true),
        Self::new(Some(InputMethod::Vni), true),
        Self::new(Some(InputMethod::Viqr), true),
        Self::new(Some(InputMethod::Custom), true),
    ];

    pub const ALL_EN: [OptionalMethodOpt; 6] = [
        Self::new(None, false),
        Self::new(Some(InputMethod::Telex), false),
        Self::new(Some(InputMethod::SimpleTelex), false),
        Self::new(Some(InputMethod::Vni), false),
        Self::new(Some(InputMethod::Viqr), false),
        Self::new(Some(InputMethod::Custom), false),
    ];

    pub const fn all(is_vi: bool) -> &'static [OptionalMethodOpt; 6] {
        if is_vi { &Self::ALL_VI } else { &Self::ALL_EN }
    }
}

impl fmt::Display for OptionalMethodOpt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.value {
            None => f.write_str(tr(
                self.is_vi,
                "Kiểu: Theo hồ sơ",
                "Method: Profile default",
            )),
            Some(m) => write!(
                f,
                "{}: {}",
                tr(self.is_vi, "Kiểu", "Method"),
                input_method_name(m, self.is_vi)
            ),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptionalSnippetsOpt {
    pub value: Option<bool>,
    pub is_vi: bool,
}

impl OptionalSnippetsOpt {
    pub const fn new(value: Option<bool>, is_vi: bool) -> Self {
        Self { value, is_vi }
    }

    pub const ALL_VI: [OptionalSnippetsOpt; 3] = [
        Self::new(None, true),
        Self::new(Some(true), true),
        Self::new(Some(false), true),
    ];

    pub const ALL_EN: [OptionalSnippetsOpt; 3] = [
        Self::new(None, false),
        Self::new(Some(true), false),
        Self::new(Some(false), false),
    ];

    pub const fn all(is_vi: bool) -> &'static [OptionalSnippetsOpt; 3] {
        if is_vi { &Self::ALL_VI } else { &Self::ALL_EN }
    }
}

impl fmt::Display for OptionalSnippetsOpt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self.value {
            None => tr(self.is_vi, "Gõ tắt: Theo hồ sơ", "Macros: Profile default"),
            Some(true) => tr(self.is_vi, "Gõ tắt: Luôn bật", "Macros: Always on"),
            Some(false) => tr(
                self.is_vi,
                "Gõ tắt: Tắt riêng app",
                "Macros: Disabled for app",
            ),
        };
        f.write_str(s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaseOpt {
    pub value: TextCaseTransform,
    pub is_vi: bool,
}

impl CaseOpt {
    pub const fn new(value: TextCaseTransform, is_vi: bool) -> Self {
        Self { value, is_vi }
    }

    pub const ALL_VI: [CaseOpt; 5] = [
        Self::new(TextCaseTransform::Keep, true),
        Self::new(TextCaseTransform::UpperCase, true),
        Self::new(TextCaseTransform::LowerCase, true),
        Self::new(TextCaseTransform::TitleCase, true),
        Self::new(TextCaseTransform::SentenceCase, true),
    ];

    pub const ALL_EN: [CaseOpt; 5] = [
        Self::new(TextCaseTransform::Keep, false),
        Self::new(TextCaseTransform::UpperCase, false),
        Self::new(TextCaseTransform::LowerCase, false),
        Self::new(TextCaseTransform::TitleCase, false),
        Self::new(TextCaseTransform::SentenceCase, false),
    ];

    pub const fn all(is_vi: bool) -> &'static [CaseOpt; 5] {
        if is_vi { &Self::ALL_VI } else { &Self::ALL_EN }
    }
}

impl fmt::Display for CaseOpt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(case_transform_label(self.value, self.is_vi))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppRuleOpt {
    pub value: AppInputRule,
    pub is_vi: bool,
}

impl AppRuleOpt {
    pub const fn new(value: AppInputRule, is_vi: bool) -> Self {
        Self { value, is_vi }
    }

    pub const ALL_VI: [AppRuleOpt; 4] = [
        Self::new(AppInputRule::RememberLast, true),
        Self::new(AppInputRule::ForceVietnamese, true),
        Self::new(AppInputRule::ForceEnglish, true),
        Self::new(AppInputRule::BypassHook, true),
    ];

    pub const ALL_EN: [AppRuleOpt; 4] = [
        Self::new(AppInputRule::RememberLast, false),
        Self::new(AppInputRule::ForceVietnamese, false),
        Self::new(AppInputRule::ForceEnglish, false),
        Self::new(AppInputRule::BypassHook, false),
    ];

    pub const fn all(is_vi: bool) -> &'static [AppRuleOpt; 4] {
        if is_vi { &Self::ALL_VI } else { &Self::ALL_EN }
    }
}

impl fmt::Display for AppRuleOpt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(app_rule_label(self.value, self.is_vi))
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
Application Message Enum
============================================================================ */

#[derive(Debug, Clone)]
pub enum Message {
    NoOp,
    // Window & Chrome
    WindowOpened(window::Id),
    WindowCloseRequested(window::Id),
    WindowClosed(window::Id),
    WindowMaximizedQueried(bool),
    WindowFocusChanged(window::Id, bool),
    FileDropped(PathBuf),
    FileDroppedLoaded(String, Result<String, String>),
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
    SetSnippetMultilineShiftEnter(bool),
    UpdateCustomKey(CustomKeyField, String),
    ResetCustomKeymap,
    ResetEngineDefaults,
    UserEnWordInputChanged(String),
    AddUserEnWord,
    RemoveUserEnWord(String),
    UserVnWordInputChanged(String),
    AddUserVnWord,
    RemoveUserVnWord(String),

    // Platform controls & Interactive Hotkey Recorder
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

    // AI tab & Floating AI Bar
    SetAiEnabled(bool),
    SetAiProvider(String),
    SetAiModel(String),
    SetAiEndpoint(String),
    AiDebouncedSave(u64),
    AiApiKeyInputChanged(String),
    SaveAiApiKey,
    VaultKeySaved(String, Result<(), String>),
    DeleteAiApiKey,
    VaultKeyDeleted(String),
    VaultKeyStatesLoaded(HashMap<String, bool>),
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

    // Profiles (Switch, Create, Rename, Delete, Full Backup & Single-Profile Merge)
    SwitchProfile(String),
    NewProfileNameChanged(String),
    CreateProfile,
    StartRenameProfile(String),
    RenameProfileInputChanged(String),
    CommitRenameProfile,
    CancelRenameProfile,
    RequestDeleteProfile(String),
    CancelDeleteProfile,
    DeleteProfile(String),
    ExportProfileRequested,
    ExportActiveProfileRequested,
    ExportProfileFinished(Result<String, String>),
    ImportProfileRequested,
    ImportProfileLoaded(Result<String, String>),
    ImportSingleProfileRequested,
    ImportSingleProfileLoaded(Result<String, String>),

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
    DiagnosticLogsLoaded(String),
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
    CancelUpdateDownload,
    UpdateDownloadProgress(UpdateProgress),
    UpdateInstallCancelled,
    UpdateInstallFailed(String),
    OpenExternalUrl(String),

    // Background platform events
    PlatformEventReceived(PlatformEvent),

    // Optional automated preview capture sequence (`--features dev-preview`)
    #[cfg(feature = "dev-preview")]
    CapturePreviewTick,
    #[cfg(feature = "dev-preview")]
    CapturePreviewSaved(String, iced::window::Screenshot),
}

/* ============================================================================
Shared Pure Helpers
============================================================================ */

pub fn breakdown_utf8_word(word: &str) -> Option<SyllableBreakdown> {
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

pub fn prune_empty_override(map: &mut HashMap<String, PerAppOverride>, key: &str) {
    let is_empty = map.get(key).is_some_and(|ov| {
        ov.charset.is_none() && ov.input_method.is_none() && ov.snippets_enabled.is_none()
    });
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
/// Requires at least one modifier OR a function key (`F1`–`F12`) so single letters cannot hijack typing.
pub fn build_recorded_hotkey(modifiers: keyboard::Modifiers, vk: u32) -> Option<CustomHotkey> {
    let has_mod = modifiers.control() || modifiers.shift() || modifiers.alt() || modifiers.logo();
    let is_fn_key = (0x70..=0x7B).contains(&vk);
    if !has_mod && !is_fn_key {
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
