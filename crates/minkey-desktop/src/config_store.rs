use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

use minkey_core::{EngineConfig, InputMethod, SnippetEntry, SnippetStore, ToneStyle};
use minkey_platform_win::PlatformSettings;
use serde::{Deserialize, Serialize};

use crate::updater::is_portable_runtime;

static SAVE_TMP_SEQ: AtomicU64 = AtomicU64::new(1);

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
    /// Opt-in flag to append `?q=...` query parameter when opening `chatgpt_web` (defaults to `false` for privacy — `P2-10`).
    #[serde(default)]
    pub chatgpt_web_url_prefill: bool,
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
            chatgpt_web_url_prefill: false,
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

fn default_true() -> bool {
    true
}

fn default_ui_accent() -> String {
    "sapphire".to_string()
}

fn default_performance_mode() -> String {
    "auto".to_string()
}

fn default_ui_language() -> String {
    "vi".to_string()
}

pub fn normalize_ui_language(lang: &str) -> String {
    match lang.trim().to_ascii_lowercase().as_str() {
        "en" | "en-us" | "english" => "en".to_string(),
        _ => "vi".to_string(),
    }
}

pub fn normalize_ui_theme(theme: &str) -> String {
    match theme.trim().to_ascii_lowercase().as_str() {
        "light" => "light".to_string(),
        "system" => "system".to_string(),
        _ => "dark".to_string(),
    }
}

pub fn resolve_is_dark_theme(ui_theme: &str, windows_uses_light: bool) -> bool {
    match ui_theme {
        "light" => false,
        "system" => !windows_uses_light,
        _ => true,
    }
}

pub fn normalize_ui_accent(accent: &str) -> String {
    match accent {
        "sapphire" | "indigo" | "emerald" | "amber" | "rose" => accent.to_string(),
        _ => "sapphire".to_string(),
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
    /// UI theme (`"dark"` | `"light"` | `"system"`).
    pub ui_theme: String,
    /// UI language (`"vi"` | `"en"`).
    #[serde(default = "default_ui_language")]
    pub ui_language: String,
    /// UI accent palette (`"sapphire"` | `"indigo"` | `"emerald"` | `"amber"` | `"rose"`).
    #[serde(default = "default_ui_accent")]
    pub ui_accent: String,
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
    /// Preserve Rich Text Format (RTF) styling when quick-converting clipboard charsets (`P1-08`).
    #[serde(default = "default_true")]
    pub preserve_rtf_clipboard: bool,
    /// Optional version string the user chose to skip from background update notifications.
    #[serde(default)]
    pub skipped_update_version: Option<String>,
    /// Cumulative typing productivity counters (`FEAT-11`).
    #[serde(default)]
    pub typing_stats: TypingStats,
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
            ui_theme: "dark".to_string(),
            ui_language: default_ui_language(),
            ui_accent: default_ui_accent(),
            performance_mode: default_performance_mode(),
            start_minimized_to_tray: true,
            auto_elevate_admin: true,
            auto_check_updates: true,
            preserve_rtf_clipboard: true,
            skipped_update_version: None,
            typing_stats: TypingStats::default(),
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

/// Toggles Portable Local Config mode (`FEAT-05`), creating/removing `minkey.portable` and saving config to the target path.
/// Saves to `%APPDATA%` BEFORE deleting local files when disabling so a disk/permission error can NEVER lose config (`P2-12`).
pub fn set_portable_local_config_mode_localized(
    enable: bool,
    store: &PersistentStore,
    is_vi: bool,
) -> Result<PathBuf, String> {
    let Some(dir) = portable_exe_dir() else {
        return Err(if is_vi {
            "Chế độ lưu cấu hình cục bộ chỉ hỗ trợ trên bản Portable."
        } else {
            "Local Portable Config mode is only available in the Portable build."
        }
        .to_string());
    };
    let marker = dir.join("minkey.portable");
    let local_cfg = dir.join("minkey_profiles.json");
    if enable {
        fs::write(&marker, "MinKey Portable Local Config Mode\n").map_err(|e| {
            if is_vi {
                format!("Không thể tạo tệp minkey.portable cạnh .exe: {e}")
            } else {
                format!("Cannot create minkey.portable next to .exe: {e}")
            }
        })?;
        store.save_to_path_localized(&local_cfg, is_vi)?;
        Ok(local_cfg)
    } else {
        let appdata = appdata_config_file_path();
        // Persist to AppData FIRST so failure NEVER deletes the local config (`P2-12`)!
        store.save_to_path_localized(&appdata, is_vi)?;
        let _ = fs::remove_file(&marker);
        let _ = fs::remove_file(&local_cfg);
        Ok(appdata)
    }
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

    /// Normalizes fields, migrates legacy `eco_ram_mode` (`BUG-26`), and deduplicates `profile.id`
    /// so duplicate profile IDs from backups can NEVER cause a panic on deletion (`BUG-26`)!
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
            // Keep `ai.enabled` and `platform.ai_hotkey.enabled` synchronized on load/import.
            let ai_on = prof.ai.enabled && prof.platform.ai_hotkey.enabled;
            prof.ai.enabled = ai_on;
            prof.platform.ai_hotkey.enabled = ai_on;
        }
        if !self.profiles.iter().any(|p| p.id == self.active_profile_id) {
            self.active_profile_id = self.profiles[0].id.clone();
        }
        self.ui_theme = normalize_ui_theme(&self.ui_theme);
        self.ui_language = normalize_ui_language(&self.ui_language);
        self.ui_accent = normalize_ui_accent(&self.ui_accent);
        self.performance_mode = normalize_performance_mode(&self.performance_mode);
        // Migrate legacy v0.4.x `eco_ram_mode: true` -> `performance_mode = "lite"` (`BUG-26`)
        if self.eco_ram_mode && self.performance_mode == "auto" {
            self.performance_mode = "lite".to_string();
            self.eco_ram_mode = false;
        }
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
                if let Ok(mut parsed) = serde_json::from_str::<Self>(&raw)
                    && !parsed.profiles.is_empty()
                {
                    parsed.sanitize_and_deduplicate();
                    return parsed;
                }
                let ts = chrono::Local::now().timestamp();
                let backup_name = format!("minkey_profiles.corrupt.{ts}.bak");
                let backup_path = path.with_file_name(backup_name);
                let _ = fs::copy(path, backup_path);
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
        self.save_localized(self.ui_language != "en")
    }

    pub fn save_localized(&self, is_vi: bool) -> Result<(), String> {
        if self.transient_load_error {
            return Err(if is_vi {
                "Tệp cấu hình trước đó bị khoá lúc khởi động — tạm ngăn ghi đè để bảo toàn dữ liệu gốc."
            } else {
                "Config file was locked on startup — temporarily blocking writes to preserve your original settings."
            }
            .to_string());
        }
        let path = Self::config_file_path();
        self.save_to_path_localized(&path, is_vi)
    }

    pub fn save_to_path(&self, path: &Path) -> Result<(), String> {
        self.save_to_path_localized(path, self.ui_language != "en")
    }

    pub fn save_to_path_localized(&self, path: &Path, is_vi: bool) -> Result<(), String> {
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
            .map(|e| {
                if is_vi {
                    format!("Không thể lưu tệp cấu hình: {e}")
                } else {
                    format!("Failed to save config file: {e}")
                }
            })
            .unwrap_or_else(|| {
                if is_vi {
                    "Không thể lưu tệp cấu hình."
                } else {
                    "Failed to save config file."
                }
                .to_string()
            }))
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
                    "engine": { "input_method": "vni" }
                }
            ]
        }"#;
        fs::write(&partial_path, partial_json).unwrap();
        let loaded = PersistentStore::load_from_path(&partial_path);
        assert_eq!(loaded.active_profile_id, "custom_1");
        assert_eq!(loaded.active_profile().engine.input_method, InputMethod::Vni);
        assert!(loaded.active_profile().engine.smart_english_restore);
        assert!(loaded.start_minimized_to_tray);
        assert!(loaded.auto_elevate_admin);
        assert!(loaded.auto_check_updates);
        assert_eq!(loaded.ui_theme, "dark");
        assert_eq!(loaded.ui_accent, "sapphire");
        assert_eq!(loaded.performance_mode, "auto");
        assert_eq!(loaded.skipped_update_version, None);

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
}
