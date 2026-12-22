use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

use minkey_core::{EngineConfig, InputMethod, SnippetEntry, SnippetStore, ToneStyle};
use minkey_platform_win::PlatformSettings;
use minstudio_ui::{BackdropBlurMode, GlassSettings, ThemeMode};
use serde::{Deserialize, Serialize};

use crate::diagnostics;
use crate::updater::is_portable_runtime;

static SAVE_TMP_SEQ: AtomicU64 = AtomicU64::new(1);
pub const MAX_REMEMBERED_APP_MODES: usize = 200;

/// Per-provider saved model & endpoint slot (`FEAT-10`) so switching providers NEVER wipes custom settings!
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(default)]
pub struct ProviderSlot {
    pub model: String,
    pub endpoint_url: String,
}

/// Custom user-defined AI prompt preset (`FEAT-10`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AiPromptPreset {
    pub id: String,
    pub name: String,
    pub instruction: String,
}

impl Default for AiPromptPreset {
    fn default() -> Self {
        Self {
            id: "preset_default".to_string(),
            name: "Tóm tắt gạch đầu dòng".to_string(),
            instruction: "Hãy tóm tắt ngắn gọn văn bản sau thành các gạch đầu dòng súc tích."
                .to_string(),
        }
    }
}

/// Persistent typing productivity statistics (`FEAT-11`).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(default)]
pub struct TypingStats {
    pub vietnamese_words: u64,
    pub english_restores: u64,
    pub snippet_expansions: u64,
    pub chars_saved: u64,
}

/// AI Inline Assistant configuration stored inside each profile.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiAssistantConfig {
    pub enabled: bool,
    /// `"gemini_web"`, `"chatgpt_web"`, `"gemini_cli"`, `"codex_cli"`, `"gemini"`, `"openai"`, or `"ollama"`
    pub provider: String,
    pub model: String,
    pub endpoint_url: String,
    /// Masked indicator whether an API key is stored in Credential Manager
    pub has_api_key: bool,
    /// Per-provider remembered `(model, endpoint_url)` slots (`FEAT-10`).
    pub provider_slots: HashMap<String, ProviderSlot>,
    /// User-defined reusable AI prompt presets (`FEAT-10`).
    pub presets: Vec<AiPromptPreset>,
}

impl Default for AiAssistantConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            provider: "gemini_web".to_string(),
            model: "default".to_string(),
            endpoint_url: String::new(),
            has_api_key: false,
            provider_slots: HashMap::new(),
            presets: vec![
                AiPromptPreset {
                    id: "bullet_summary".to_string(),
                    name: "Tóm tắt ý chính".to_string(),
                    instruction:
                        "Tóm tắt đoạn văn sau thành 3-5 gạch đầu dòng ngắn gọn, rõ ý.".to_string(),
                },
                AiPromptPreset {
                    id: "polite_email".to_string(),
                    name: "Email lịch sự".to_string(),
                    instruction:
                        "Chuyển nội dung sau thành email công việc lịch sự, tự nhiên, giữ nguyên ngôn ngữ."
                            .to_string(),
                },
            ],
        }
    }
}

impl AiAssistantConfig {
    /// Saves current `(model, endpoint_url)` into `provider_slots` before switching to `next_provider`,
    /// then restores `next_provider`'s saved slot (or falls back to defaults).
    pub fn switch_provider(
        &mut self,
        next_provider: String,
        default_model: &str,
        default_endpoint: &str,
    ) {
        if !self.provider.is_empty() {
            self.provider_slots.insert(
                self.provider.clone(),
                ProviderSlot {
                    model: self.model.clone(),
                    endpoint_url: self.endpoint_url.clone(),
                },
            );
        }
        if let Some(saved) = self.provider_slots.get(&next_provider).cloned() {
            self.model = if saved.model.trim().is_empty() {
                default_model.to_string()
            } else {
                saved.model
            };
            self.endpoint_url = if saved.endpoint_url.trim().is_empty() {
                default_endpoint.to_string()
            } else {
                saved.endpoint_url
            };
        } else {
            self.model = default_model.to_string();
            self.endpoint_url = default_endpoint.to_string();
        }
        self.provider = next_provider;
    }

    /// Mirrors current `model` / `endpoint_url` into the active provider slot.
    pub fn sync_active_slot(&mut self) {
        if !self.provider.is_empty() {
            self.provider_slots.insert(
                self.provider.clone(),
                ProviderSlot {
                    model: self.model.clone(),
                    endpoint_url: self.endpoint_url.clone(),
                },
            );
        }
    }
}

/// A named user configuration profile (e.g. Default, Coding, Content Writing).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UserProfile {
    pub id: String,
    pub name: String,
    pub engine: EngineConfig,
    pub platform: PlatformSettings,
    pub snippets: Vec<SnippetEntry>,
    pub ai: AiAssistantConfig,
}

impl Default for UserProfile {
    fn default() -> Self {
        Self {
            id: "default".to_string(),
            name: "Mặc định (Đa năng)".to_string(),
            engine: EngineConfig::default(),
            platform: PlatformSettings::default(),
            snippets: SnippetStore::with_defaults().entries().to_vec(),
            ai: AiAssistantConfig::default(),
        }
    }
}

/// Exportable single-profile bundle (`.minkey-profile.json`) allowing profile sharing & merging
/// without overwriting global theme/updater settings or other profiles.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SingleProfileBundle {
    pub version: u32,
    pub profile: UserProfile,
}

fn default_true() -> bool {
    true
}

fn default_ui_theme() -> String {
    "vision_glass".to_string()
}

fn default_ui_accent() -> String {
    "indigo".to_string()
}

fn default_performance_mode() -> String {
    "auto".to_string()
}

fn default_backdrop_frost() -> f32 {
    GlassSettings::balanced().backdrop_frost
}

fn default_menu_expanded_frost() -> f32 {
    GlassSettings::balanced().menu_expanded_frost
}

fn default_blur_mode() -> String {
    "win11_acrylic".to_string()
}

/// Persisted VisionOS Glass clarity & expanded menu frost settings (MinDesign v3.1).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PersistedGlassSettings {
    /// Backdrop frost/tint density (`0.0..=1.0`, default `0.24`).
    #[serde(default = "default_backdrop_frost")]
    pub backdrop_frost: f32,
    /// Opacity/frost density of the expanded Left Floating Dock (`0.65..=0.98`, default `0.90`).
    #[serde(default = "default_menu_expanded_frost")]
    pub menu_expanded_frost: f32,
    /// Native Windows 11 OS blur mode (`"win11_acrylic"` | `"clear_glass"`).
    #[serde(default = "default_blur_mode")]
    pub blur_mode: String,
}

impl Default for PersistedGlassSettings {
    fn default() -> Self {
        Self::from_glass_settings(GlassSettings::balanced())
    }
}

impl PersistedGlassSettings {
    pub fn sanitize(&mut self) {
        if !self.backdrop_frost.is_finite() {
            self.backdrop_frost = default_backdrop_frost();
        }
        self.backdrop_frost = self.backdrop_frost.clamp(0.0, 1.0);

        if !self.menu_expanded_frost.is_finite() {
            self.menu_expanded_frost = default_menu_expanded_frost();
        }
        self.menu_expanded_frost = self.menu_expanded_frost.clamp(0.65, 0.98);

        self.blur_mode = normalize_blur_mode(&self.blur_mode);
    }

    pub fn to_glass_settings(&self) -> GlassSettings {
        let backdrop_frost = if self.backdrop_frost.is_finite() {
            self.backdrop_frost.clamp(0.0, 1.0)
        } else {
            default_backdrop_frost()
        };
        let menu_expanded_frost = if self.menu_expanded_frost.is_finite() {
            self.menu_expanded_frost.clamp(0.65, 0.98)
        } else {
            default_menu_expanded_frost()
        };
        let blur_mode = match normalize_blur_mode(&self.blur_mode).as_str() {
            "clear_glass" => BackdropBlurMode::ClearGlass,
            _ => BackdropBlurMode::Win11Acrylic,
        };
        GlassSettings {
            backdrop_frost,
            menu_expanded_frost,
            blur_mode,
        }
    }

    pub fn from_glass_settings(glass: GlassSettings) -> Self {
        Self {
            backdrop_frost: glass.backdrop_frost.clamp(0.0, 1.0),
            menu_expanded_frost: glass.menu_expanded_frost.clamp(0.65, 0.98),
            blur_mode: match glass.blur_mode {
                BackdropBlurMode::Win11Acrylic => "win11_acrylic".to_string(),
                BackdropBlurMode::ClearGlass => "clear_glass".to_string(),
            },
        }
    }
}

pub fn normalize_blur_mode(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "clear_glass" | "clearglass" | "clear" | "0-blur" | "zero_blur" => {
            "clear_glass".to_string()
        }
        _ => "win11_acrylic".to_string(),
    }
}

pub fn theme_mode_to_id(mode: ThemeMode) -> &'static str {
    match mode {
        ThemeMode::VisionGlass => "vision_glass",
        ThemeMode::VisionGlassLight => "vision_glass_light",
        ThemeMode::ObsidianAurora => "obsidian_aurora",
        ThemeMode::LuminousPearl => "luminous_pearl",
        ThemeMode::OpticalLite => "optical_lite",
    }
}

/// Normalizes persisted theme identifiers across all 5 `ThemeMode` variants + `"system"`,
/// keeping legacy v0.6.x `"dark"` / `"light"` config files seamlessly backward-compatible.
pub fn normalize_ui_theme(theme: &str) -> String {
    match theme.trim().to_ascii_lowercase().as_str() {
        "vision_glass" | "visionglass" | "vision_dark" | "vision" | "dark" => {
            "vision_glass".to_string()
        }
        "vision_glass_light" | "visionglasslight" | "vision_light" | "light" => {
            "vision_glass_light".to_string()
        }
        "obsidian_aurora" | "obsidianaurora" | "obsidian" => "obsidian_aurora".to_string(),
        "luminous_pearl" | "luminouspearl" | "pearl" => "luminous_pearl".to_string(),
        "optical_lite" | "opticallite" | "lite" => "optical_lite".to_string(),
        "system" => "system".to_string(),
        _ => "vision_glass".to_string(),
    }
}

pub fn resolve_theme_mode(ui_theme: &str, windows_uses_light: bool) -> ThemeMode {
    match normalize_ui_theme(ui_theme).as_str() {
        "vision_glass" => ThemeMode::VisionGlass,
        "vision_glass_light" => ThemeMode::VisionGlassLight,
        "obsidian_aurora" => ThemeMode::ObsidianAurora,
        "luminous_pearl" => ThemeMode::LuminousPearl,
        "optical_lite" => ThemeMode::OpticalLite,
        "system" => {
            if windows_uses_light {
                ThemeMode::VisionGlassLight
            } else {
                ThemeMode::VisionGlass
            }
        }
        _ => ThemeMode::VisionGlass,
    }
}

pub fn resolve_is_dark_theme(ui_theme: &str, windows_uses_light: bool) -> bool {
    resolve_theme_mode(ui_theme, windows_uses_light).is_dark()
}

pub fn normalize_ui_accent(accent: &str) -> String {
    match accent.trim().to_ascii_lowercase().as_str() {
        "indigo" | "royal_iris" | "signature" => "indigo".to_string(),
        "sapphire" | "borealis" => "sapphire".to_string(),
        "violet" | "nebula" => "violet".to_string(),
        "emerald" => "emerald".to_string(),
        "amber" | "gold" => "amber".to_string(),
        "rose" | "solar_rose" => "rose".to_string(),
        _ => "indigo".to_string(),
    }
}

pub fn normalize_performance_mode(mode: &str) -> String {
    match mode {
        "auto" | "quality" | "lite" => mode.to_string(),
        _ => "auto".to_string(),
    }
}

/// Root persistent store written atomically to `%APPDATA%\MinKey\minkey_profiles.json`
/// (or adjacent `<exe_dir>\minkey_profiles.json` when Portable Local Config mode is active — `FEAT-05`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PersistentStore {
    pub version: u32,
    pub active_profile_id: String,
    /// Legacy compatibility flag kept for seamless v0.4.x JSON migration.
    pub eco_ram_mode: bool,
    /// Whether UI chrome & labels use Vietnamese (`true`) or English (`false`).
    #[serde(default = "default_true")]
    pub ui_lang_vi: bool,
    /// UI theme (`"vision_glass"` | `"vision_glass_light"` | `"obsidian_aurora"` | `"luminous_pearl"` | `"optical_lite"` | `"system"`).
    #[serde(default = "default_ui_theme")]
    pub ui_theme: String,
    /// UI accent palette (`"indigo"` Royal Iris default | `"sapphire"` | `"violet"` | `"emerald"` | `"amber"` | `"rose"`).
    #[serde(default = "default_ui_accent")]
    pub ui_accent: String,
    /// Live VisionOS Glass clarity & menu frost preferences (MinDesign v3.1).
    #[serde(default)]
    pub glass: PersistedGlassSettings,
    /// Whether the VisionOS Left Floating Pill Dock stays pinned expanded (`208px`).
    #[serde(default)]
    pub dock_pinned: bool,
    /// Visual & runtime performance profile (`"auto"` | `"quality"` | `"lite"`).
    #[serde(default = "default_performance_mode")]
    pub performance_mode: String,
    /// When Windows auto-starts MinKey (`--minimized`), keep Dashboard hidden in System Tray.
    #[serde(default = "default_true")]
    pub start_minimized_to_tray: bool,
    /// Automatically elevate to Administrator (via Task Scheduler on logon and UAC on manual cold launch).
    #[serde(default = "default_true")]
    pub auto_elevate_admin: bool,
    /// Automatically check GitHub Releases for signed updates in the background.
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    /// Optional version string the user chose to skip from background update notifications.
    #[serde(default)]
    pub skipped_update_version: Option<String>,
    /// Cumulative typing productivity counters (`FEAT-11`).
    #[serde(default)]
    pub typing_stats: TypingStats,
    /// Bounded persisted per-app last VI/EN states across restarts (<= `MAX_REMEMBERED_APP_MODES`).
    #[serde(default)]
    pub remembered_app_modes: HashMap<String, bool>,
    pub profiles: Vec<UserProfile>,
    /// Non-serialized guard set if disk load hit a transient I/O lock so we never clobber real settings (`BUG-26`).
    #[serde(skip)]
    pub transient_load_error: bool,
}

impl Default for PersistentStore {
    fn default() -> Self {
        let default_snippets = SnippetStore::with_defaults().entries().to_vec();

        let default_profile = UserProfile {
            id: "default".to_string(),
            name: "Mặc định (Đa năng)".to_string(),
            engine: EngineConfig::default(),
            platform: PlatformSettings::default(),
            snippets: default_snippets.clone(),
            ai: AiAssistantConfig::default(),
        };

        let coding_engine = EngineConfig {
            input_method: InputMethod::Telex,
            tone_style: ToneStyle::Modern,
            smart_english_restore: true,
            telex_bracket_vowels: false,
            ..Default::default()
        };
        let coding_profile = UserProfile {
            id: "coding".to_string(),
            name: "Lập trình (Dev Mode)".to_string(),
            engine: coding_engine,
            platform: PlatformSettings::default(),
            snippets: default_snippets,
            ai: AiAssistantConfig::default(),
        };

        Self {
            version: 1,
            active_profile_id: "default".to_string(),
            eco_ram_mode: false,
            ui_lang_vi: true,
            ui_theme: default_ui_theme(),
            ui_accent: default_ui_accent(),
            glass: PersistedGlassSettings::default(),
            dock_pinned: false,
            performance_mode: default_performance_mode(),
            start_minimized_to_tray: true,
            auto_elevate_admin: true,
            auto_check_updates: true,
            skipped_update_version: None,
            typing_stats: TypingStats::default(),
            remembered_app_modes: HashMap::new(),
            profiles: vec![default_profile, coding_profile],
            transient_load_error: false,
        }
    }
}

fn portable_exe_dir() -> Option<PathBuf> {
    if !is_portable_runtime() {
        return None;
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
}

/// Returns `true` when running as Portable AND local config mode is active
/// (`minkey.portable` marker or adjacent `minkey_profiles.json` next to `.exe` — `FEAT-05`).
pub fn is_portable_local_config_active() -> bool {
    let Some(dir) = portable_exe_dir() else {
        return false;
    };
    dir.join("minkey.portable").exists() || dir.join("minkey_profiles.json").exists()
}

pub fn appdata_config_file_path() -> PathBuf {
    let mut base = dirs::config_dir().unwrap_or_else(std::env::temp_dir);
    base.push("MinKey");
    let _ = fs::create_dir_all(&base);
    base.push("minkey_profiles.json");
    base
}

/// Atomically toggles Portable Local Config mode within explicit paths (save target FIRST, only then remove old files).
pub fn set_portable_local_config_mode_in(
    portable_dir: &Path,
    appdata_path: &Path,
    enable: bool,
    store: &PersistentStore,
) -> Result<PathBuf, String> {
    let marker = portable_dir.join("minkey.portable");
    let local_cfg = portable_dir.join("minkey_profiles.json");
    if enable {
        // Save local config FIRST; only create marker once data is safely on disk!
        store.save_to_path(&local_cfg)?;
        if let Err(e) = fs::write(&marker, "MinKey Portable Local Config Mode\n") {
            let _ = fs::remove_file(&local_cfg);
            return Err(format!("Không thể tạo tệp minkey.portable cạnh .exe: {e}"));
        }
        Ok(local_cfg)
    } else {
        // Save to AppData FIRST; NEVER delete local config before AppData succeeds!
        store.save_to_path(appdata_path)?;
        let _ = fs::remove_file(&marker);
        let _ = fs::remove_file(&local_cfg);
        Ok(appdata_path.to_path_buf())
    }
}

/// Toggles Portable Local Config mode (`FEAT-05`), safely writing the destination config before modifying markers.
pub fn set_portable_local_config_mode(
    enable: bool,
    store: &PersistentStore,
) -> Result<PathBuf, String> {
    let Some(dir) = portable_exe_dir() else {
        return Err("Chế độ lưu cấu hình cục bộ chỉ hỗ trợ trên bản Portable.".to_string());
    };
    let appdata = appdata_config_file_path();
    set_portable_local_config_mode_in(&dir, &appdata, enable, store)
}

impl PersistentStore {
    pub fn config_file_path() -> PathBuf {
        if let Some(dir) = portable_exe_dir()
            && (dir.join("minkey.portable").exists() || dir.join("minkey_profiles.json").exists())
        {
            return dir.join("minkey_profiles.json");
        }
        appdata_config_file_path()
    }

    pub fn load_or_default() -> Self {
        let path = Self::config_file_path();
        Self::load_from_path(&path)
    }

    /// Normalizes fields, migrates legacy `eco_ram_mode` unconditionally, bounds `remembered_app_modes`,
    /// and deduplicates `profile.id` so duplicate profile IDs from backups can NEVER panic on deletion!
    pub fn sanitize_and_deduplicate(&mut self) {
        if self.profiles.is_empty() {
            self.profiles = Self::default().profiles;
        }
        let mut seen = HashSet::new();
        for (idx, prof) in self.profiles.iter_mut().enumerate() {
            let trimmed = prof.id.trim().to_string();
            let base = if trimmed.is_empty() {
                format!("profile_{}", idx + 1)
            } else {
                trimmed
            };
            let mut candidate = base.clone();
            let mut suffix = 2usize;
            while !seen.insert(candidate.clone()) {
                candidate = format!("{base}_{suffix}");
                suffix += 1;
            }
            prof.id = candidate;
            if prof.name.trim().is_empty() {
                prof.name = format!("Hồ sơ {}", idx + 1);
            }
            prof.ai.sync_active_slot();
        }
        if !self.profiles.iter().any(|p| p.id == self.active_profile_id) {
            self.active_profile_id = self.profiles[0].id.clone();
        }
        self.ui_theme = normalize_ui_theme(&self.ui_theme);
        self.ui_accent = normalize_ui_accent(&self.ui_accent);
        self.glass.sanitize();
        self.performance_mode = normalize_performance_mode(&self.performance_mode);

        // Unconditionally clear legacy `eco_ram_mode` once migrated so future switches back to `"auto"`
        // never accidentally re-trigger `"lite"`!
        if self.eco_ram_mode {
            if self.performance_mode == "auto" {
                self.performance_mode = "lite".to_string();
            }
            self.eco_ram_mode = false;
        }

        // Normalize & bound persisted per-app remembered VI/EN states.
        let mut normalized_modes: Vec<(String, bool)> = self
            .remembered_app_modes
            .drain()
            .filter_map(|(k, v)| {
                let norm = k.trim().to_ascii_lowercase();
                if norm.is_empty() {
                    None
                } else {
                    Some((norm, v))
                }
            })
            .collect();
        normalized_modes.sort_by(|a, b| a.0.cmp(&b.0));
        normalized_modes.dedup_by(|a, b| a.0 == b.0);
        normalized_modes.truncate(MAX_REMEMBERED_APP_MODES);
        self.remembered_app_modes = normalized_modes.into_iter().collect();
    }

    /// Exports a single profile as a shareable `.minkey-profile.json` bundle.
    pub fn export_single_profile(&self, profile_id: &str) -> Result<String, String> {
        let profile = self
            .profiles
            .iter()
            .find(|p| p.id == profile_id)
            .cloned()
            .ok_or_else(|| "Không tìm thấy hồ sơ cần xuất.".to_string())?;
        let bundle = SingleProfileBundle {
            version: 1,
            profile,
        };
        serde_json::to_string_pretty(&bundle).map_err(|e| e.to_string())
    }

    /// Merges an imported single `UserProfile` into this store without overwriting global settings
    /// or any existing profiles. Returns the unique assigned profile ID.
    pub fn merge_imported_profile(&mut self, mut profile: UserProfile) -> String {
        let existing: HashSet<String> = self.profiles.iter().map(|p| p.id.clone()).collect();
        let trimmed = profile.id.trim().to_string();
        let base = if trimmed.is_empty() {
            "imported_profile".to_string()
        } else {
            trimmed
        };
        let mut candidate = base.clone();
        let mut suffix = 2usize;
        while existing.contains(&candidate) {
            candidate = format!("{base}_{suffix}");
            suffix += 1;
        }
        profile.id = candidate.clone();
        if profile.name.trim().is_empty() {
            profile.name = "Imported Profile".to_string();
        } else {
            profile.name = profile.name.trim().to_string();
        }
        profile.ai.has_api_key = false;
        profile.ai.sync_active_slot();
        self.profiles.push(profile);
        candidate
    }

    /// Renames a profile by ID after validating the trimmed name is non-empty.
    pub fn rename_profile(&mut self, profile_id: &str, new_name: &str) -> Result<String, String> {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return Err("Tên hồ sơ không được để trống.".to_string());
        }
        let Some(prof) = self.profiles.iter_mut().find(|p| p.id == profile_id) else {
            return Err("Không tìm thấy hồ sơ cần đổi tên.".to_string());
        };
        prof.name = trimmed.to_string();
        Ok(prof.name.clone())
    }

    pub fn load_from_path(path: &Path) -> Self {
        // Retry transient AV/filesystem locks up to 3 times before giving up (`BUG-26`)
        let mut read_res = fs::read_to_string(path);
        for _ in 0..2 {
            match &read_res {
                Ok(_) => break,
                Err(e) if e.kind() == ErrorKind::NotFound => break,
                Err(_) => {
                    thread::sleep(Duration::from_millis(30));
                    read_res = fs::read_to_string(path);
                }
            }
        }

        match read_res {
            Ok(raw) => {
                // Preserve global settings (`ui_theme`, `typing_stats`, etc.) even if `profiles: []`!
                if let Ok(mut parsed) = serde_json::from_str::<Self>(&raw) {
                    parsed.sanitize_and_deduplicate();
                    return parsed;
                }
                let ts = chrono::Local::now().timestamp();
                let backup_name = format!("minkey_profiles.corrupt.{ts}.bak");
                let backup_path = path.with_file_name(backup_name);
                if let Err(e) = fs::copy(path, &backup_path) {
                    diagnostics::log_line(
                        "WARN",
                        &format!(
                            "Failed to back up corrupt config '{}' -> '{}': {e}",
                            path.display(),
                            backup_path.display()
                        ),
                    );
                }
                let store = Self::default();
                let _ = store.save_to_path(path);
                store
            }
            Err(err) if err.kind() == ErrorKind::NotFound => {
                let store = Self::default();
                let _ = store.save_to_path(path);
                store
            }
            Err(_) => {
                // Transient I/O failure: do NOT overwrite user's existing file on disk (`BUG-26`)!
                Self {
                    transient_load_error: true,
                    ..Self::default()
                }
            }
        }
    }

    pub fn save(&self) -> Result<(), String> {
        if self.transient_load_error {
            return Err(
                "Tệp cấu hình trước đó bị khoá lúc khởi động — tạm ngăn ghi đè để bảo toàn dữ liệu gốc."
                    .to_string(),
            );
        }
        let path = Self::config_file_path();
        self.save_to_path(&path)
    }

    pub fn save_to_path(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let seq = SAVE_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp_name = format!(
            "{}.{}.{}.tmp",
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("minkey_profiles.json"),
            std::process::id(),
            seq
        );
        let tmp_path = path.with_file_name(tmp_name);

        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        {
            let mut file = File::create(&tmp_path).map_err(|e| e.to_string())?;
            file.write_all(json.as_bytes()).map_err(|e| e.to_string())?;
            file.sync_all().map_err(|e| e.to_string())?;
        }

        let mut last_err = None;
        for attempt in 0..4 {
            match fs::rename(&tmp_path, path) {
                Ok(()) => return Ok(()),
                Err(e) => {
                    last_err = Some(e);
                    if attempt < 3 {
                        thread::sleep(Duration::from_millis(25));
                    }
                }
            }
        }

        let _ = fs::remove_file(&tmp_path);
        Err(last_err
            .map(|e| format!("Không thể lưu tệp cấu hình: {e}"))
            .unwrap_or_else(|| "Không thể lưu tệp cấu hình.".to_string()))
    }

    pub fn active_profile(&self) -> &UserProfile {
        self.profiles
            .iter()
            .find(|p| p.id == self.active_profile_id)
            .unwrap_or(&self.profiles[0])
    }

    pub fn active_profile_mut(&mut self) -> &mut UserProfile {
        let id = self.active_profile_id.clone();
        if let Some(idx) = self.profiles.iter().position(|p| p.id == id) {
            &mut self.profiles[idx]
        } else {
            &mut self.profiles[0]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_serde_default_forward_compat_and_corrupt_backup() {
        let tmp_dir =
            std::env::temp_dir().join(format!("minkey_native_cfg_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp_dir);

        let partial_path = tmp_dir.join("partial.json");
        let partial_json = r#"{
            "active_profile_id": "custom_1",
            "profiles": [
                {
                    "id": "custom_1",
                    "name": "Hồ sơ cũ",
                    "engine": { "input_method": "vni" },
                    "ai": { "hotkey_label": "legacy ignored field" }
                }
            ]
        }"#;
        fs::write(&partial_path, partial_json).unwrap();
        let loaded = PersistentStore::load_from_path(&partial_path);
        assert_eq!(loaded.active_profile_id, "custom_1");
        assert_eq!(
            loaded.active_profile().engine.input_method,
            InputMethod::Vni
        );
        assert!(loaded.active_profile().engine.smart_english_restore);
        assert!(loaded.start_minimized_to_tray);
        assert!(loaded.auto_elevate_admin);
        assert!(loaded.auto_check_updates);
        assert!(loaded.ui_lang_vi);
        assert_eq!(loaded.ui_theme, "vision_glass");
        assert_eq!(loaded.ui_accent, "indigo");
        assert!((loaded.glass.backdrop_frost - 0.24).abs() < 0.001);
        assert!((loaded.glass.menu_expanded_frost - 0.90).abs() < 0.001);
        assert_eq!(loaded.glass.blur_mode, "win11_acrylic");
        assert!(!loaded.dock_pinned);
        assert_eq!(loaded.performance_mode, "auto");
        assert_eq!(loaded.skipped_update_version, None);

        // Legacy v0.6.x dark/light/sapphire + new 5-mode & GlassSettings compatibility
        let legacy_path = tmp_dir.join("legacy.json");
        let legacy_json = r#"{
            "ui_theme": "light",
            "ui_accent": "sapphire",
            "glass": { "backdrop_frost": 1.8, "menu_expanded_frost": 0.2, "blur_mode": "ClearGlass" },
            "dock_pinned": true,
            "profiles": [ { "id": "default", "name": "Mặc định" } ]
        }"#;
        fs::write(&legacy_path, legacy_json).unwrap();
        let legacy = PersistentStore::load_from_path(&legacy_path);
        assert_eq!(legacy.ui_theme, "vision_glass_light");
        assert_eq!(legacy.ui_accent, "sapphire");
        assert!(legacy.dock_pinned);
        let g = legacy.glass.to_glass_settings();
        assert!((g.backdrop_frost - 1.0).abs() < 0.001);
        assert!((g.menu_expanded_frost - 0.65).abs() < 0.001);
        assert_eq!(g.blur_mode, BackdropBlurMode::ClearGlass);

        for mode in ThemeMode::ALL {
            let id = theme_mode_to_id(mode);
            assert_eq!(resolve_theme_mode(id, false), mode);
        }
        assert_eq!(resolve_theme_mode("system", false), ThemeMode::VisionGlass);
        assert_eq!(
            resolve_theme_mode("system", true),
            ThemeMode::VisionGlassLight
        );

        let corrupt_path = tmp_dir.join("corrupt.json");
        fs::write(&corrupt_path, "{ invalid json !!!").unwrap();
        let recovered = PersistentStore::load_from_path(&corrupt_path);
        assert!(!recovered.profiles.is_empty());
        let has_bak = fs::read_dir(&tmp_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .any(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("minkey_profiles.corrupt.")
            });
        assert!(has_bak, "Corrupted config must produce a .bak backup");

        // Duplicate profile IDs and legacy `eco_ram_mode: true` migration (`BUG-26`)
        let dup_path = tmp_dir.join("dup.json");
        let dup_json = r#"{
            "eco_ram_mode": true,
            "ui_theme": "system",
            "profiles": [
                { "id": "same", "name": "Hồ sơ A" },
                { "id": "same", "name": "Hồ sơ B" }
            ]
        }"#;
        fs::write(&dup_path, dup_json).unwrap();
        let dup_loaded = PersistentStore::load_from_path(&dup_path);
        assert_eq!(dup_loaded.ui_theme, "system");
        assert_eq!(dup_loaded.performance_mode, "lite");
        assert!(!dup_loaded.eco_ram_mode);
        assert_eq!(dup_loaded.profiles.len(), 2);
        assert_ne!(dup_loaded.profiles[0].id, dup_loaded.profiles[1].id);

        // Per-provider AI config slot preservation (`FEAT-10`)
        let mut ai = AiAssistantConfig::default();
        ai.switch_provider("ollama".to_string(), "qwen2.5:7b", "http://localhost:11434");
        ai.model = "llama3.2:3b".to_string();
        ai.endpoint_url = "http://127.0.0.1:11434".to_string();
        ai.switch_provider("gemini".to_string(), "gemini-2.5-flash", "");
        assert_eq!(ai.model, "gemini-2.5-flash");
        ai.switch_provider("ollama".to_string(), "qwen2.5:7b", "http://localhost:11434");
        assert_eq!(ai.model, "llama3.2:3b");
        assert_eq!(ai.endpoint_url, "http://127.0.0.1:11434");

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_v073_empty_profiles_preserves_globals_and_eco_ram_clear() {
        let tmp_dir =
            std::env::temp_dir().join(format!("minkey_cfg_empty_prof_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp_dir);
        let p = tmp_dir.join("empty_profiles.json");
        let json = r#"{
            "ui_theme": "obsidian_aurora",
            "ui_accent": "violet",
            "ui_lang_vi": false,
            "eco_ram_mode": true,
            "performance_mode": "quality",
            "typing_stats": { "vietnamese_words": 420 },
            "profiles": []
        }"#;
        fs::write(&p, json).unwrap();
        let loaded = PersistentStore::load_from_path(&p);
        assert_eq!(loaded.ui_theme, "obsidian_aurora");
        assert_eq!(loaded.ui_accent, "violet");
        assert!(!loaded.ui_lang_vi);
        assert_eq!(loaded.typing_stats.vietnamese_words, 420);
        // `eco_ram_mode` cleared unconditionally even when performance_mode was `"quality"`!
        assert_eq!(loaded.performance_mode, "quality");
        assert!(!loaded.eco_ram_mode);
        assert!(!loaded.profiles.is_empty());

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_v073_portable_atomic_toggle_remembered_modes_and_single_profile_merge() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "minkey_cfg_portable_merge_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp_dir);
        let port_dir = tmp_dir.join("portable");
        let appdata_dir = tmp_dir.join("appdata");
        fs::create_dir_all(&port_dir).unwrap();
        fs::create_dir_all(&appdata_dir).unwrap();

        let mut store = PersistentStore {
            ui_accent: "emerald".to_string(),
            ..PersistentStore::default()
        };
        for i in 0..250 {
            store
                .remembered_app_modes
                .insert(format!("APP_{i:03}.EXE"), i % 2 == 0);
        }
        store.sanitize_and_deduplicate();
        assert_eq!(store.remembered_app_modes.len(), MAX_REMEMBERED_APP_MODES);
        assert!(store.remembered_app_modes.contains_key("app_000.exe"));

        let appdata_cfg = appdata_dir.join("minkey_profiles.json");
        let local_path =
            set_portable_local_config_mode_in(&port_dir, &appdata_cfg, true, &store).unwrap();
        assert!(local_path.exists());
        assert!(port_dir.join("minkey.portable").exists());

        let back_path =
            set_portable_local_config_mode_in(&port_dir, &appdata_cfg, false, &store).unwrap();
        assert_eq!(back_path, appdata_cfg);
        assert!(appdata_cfg.exists());
        assert!(!port_dir.join("minkey.portable").exists());
        assert!(!local_path.exists());

        // Single-profile export & merge must not overwrite globals or existing profiles
        let exported = store.export_single_profile("coding").unwrap();
        let bundle: SingleProfileBundle = serde_json::from_str(&exported).unwrap();
        assert_eq!(bundle.profile.id, "coding");
        let before_count = store.profiles.len();
        let new_id = store.merge_imported_profile(bundle.profile);
        assert_eq!(store.profiles.len(), before_count + 1);
        assert_ne!(new_id, "coding");
        assert_eq!(store.ui_accent, "emerald");

        // Rename profile validation
        assert!(store.rename_profile(&new_id, "   ").is_err());
        let renamed = store.rename_profile(&new_id, "  Văn phòng Pro  ").unwrap();
        assert_eq!(renamed, "Văn phòng Pro");

        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
