use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

use minkey_core::{EngineConfig, InputMethod, SnippetEntry, SnippetStore, ToneStyle};
use minkey_platform_win::PlatformSettings;
use serde::{Deserialize, Serialize};

static SAVE_TMP_SEQ: AtomicU64 = AtomicU64::new(1);

/// AI Inline Assistant configuration stored inside each profile.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiAssistantConfig {
    pub enabled: bool,
    /// `"gemini_web"`, `"chatgpt_web"`, `"gemini_cli"`, `"codex_cli"`, `"gemini"`, `"openai"`, or `"ollama"`
    pub provider: String,
    pub model: String,
    pub endpoint_url: String,
    pub hotkey_label: String,
    /// Masked indicator whether an API key is stored in Credential Manager
    pub has_api_key: bool,
}

impl Default for AiAssistantConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            provider: "gemini_web".to_string(),
            model: "default".to_string(),
            endpoint_url: String::new(),
            hotkey_label: "Ctrl + Shift + Space".to_string(),
            has_api_key: false,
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

pub fn normalize_ui_theme(theme: &str) -> String {
    if theme == "light" {
        "light".to_string()
    } else {
        "dark".to_string()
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

/// Root persistent store written atomically to `%APPDATA%\MinKey\minkey_profiles.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PersistentStore {
    pub version: u32,
    pub active_profile_id: String,
    /// Destroy WebView2 window when closing Dashboard to reclaim ~100MB RAM in background.
    pub eco_ram_mode: bool,
    /// UI theme (`"dark"` | `"light"`).
    pub ui_theme: String,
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
    /// Automatically check GitHub Releases for signed updates in the background (even while minimized).
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    /// Optional version string the user chose to skip from background update notifications.
    #[serde(default)]
    pub skipped_update_version: Option<String>,
    pub profiles: Vec<UserProfile>,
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
            telex_bracket_vowels: false, // Keep `[` and `]` literal when coding!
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
            ui_accent: default_ui_accent(),
            performance_mode: default_performance_mode(),
            start_minimized_to_tray: true,
            auto_elevate_admin: true,
            auto_check_updates: true,
            skipped_update_version: None,
            profiles: vec![default_profile, coding_profile],
        }
    }
}

impl PersistentStore {
    pub fn config_file_path() -> PathBuf {
        // Never fall back to `.` (which for elevated Task Scheduler processes is `C:\Windows\System32`!)
        let mut base = dirs::config_dir().unwrap_or_else(std::env::temp_dir);
        base.push("MinKey");
        let _ = fs::create_dir_all(&base);
        base.push("minkey_profiles.json");
        base
    }

    pub fn load_or_default() -> Self {
        let path = Self::config_file_path();
        Self::load_from_path(&path)
    }

    pub fn load_from_path(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(raw) => {
                if let Ok(mut parsed) = serde_json::from_str::<Self>(&raw)
                    && !parsed.profiles.is_empty()
                {
                    if !parsed
                        .profiles
                        .iter()
                        .any(|p| p.id == parsed.active_profile_id)
                    {
                        parsed.active_profile_id = parsed.profiles[0].id.clone();
                    }
                    parsed.ui_theme = normalize_ui_theme(&parsed.ui_theme);
                    parsed.ui_accent = normalize_ui_accent(&parsed.ui_accent);
                    parsed.performance_mode = normalize_performance_mode(&parsed.performance_mode);
                    return parsed;
                }
                // Never silently wipe a corrupted/unparseable user config: preserve a `.bak` copy first!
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
                // Transient read failure (e.g., Antivirus / OneDrive sharing violation / ACL error):
                // return defaults in memory WITHOUT clobbering the user's existing file on disk!
                Self::default()
            }
        }
    }

    pub fn save(&self) -> Result<(), String> {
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
            // Flush to disk before atomic rename so power loss / crash never truncates config
            file.sync_all().map_err(|e| e.to_string())?;
        }

        // Retry briefly on Windows transient sharing violations (Antivirus / Explorer / Cloud sync)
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
            std::env::temp_dir().join(format!("minkey_cfg_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp_dir);

        // 1. Minimal legacy JSON missing optional fields must deserialize cleanly via #[serde(default)]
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

        // 2. Corrupted JSON must be backed up as `.corrupt.*.bak` before restoring defaults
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

        // 3. Passing a directory path (non-NotFound read error) must NOT overwrite or corrupt it
        let dir_path = tmp_dir.join("not_a_file");
        fs::create_dir_all(&dir_path).unwrap();
        let fallback = PersistentStore::load_from_path(&dir_path);
        assert!(!fallback.profiles.is_empty());
        assert!(dir_path.is_dir());

        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
