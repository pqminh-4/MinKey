use std::fs;
use std::path::PathBuf;

use minkey_core::{EngineConfig, InputMethod, SnippetEntry, SnippetStore, ToneStyle};
use minkey_platform_win::PlatformSettings;
use serde::{Deserialize, Serialize};

/// AI Inline Assistant configuration stored inside each profile (ready for Phase 5 live execution).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiAssistantConfig {
    pub enabled: bool,
    /// `"gemini"`, `"openai"`, or `"ollama"`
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
pub struct UserProfile {
    pub id: String,
    pub name: String,
    pub engine: EngineConfig,
    pub platform: PlatformSettings,
    pub snippets: Vec<SnippetEntry>,
    pub ai: AiAssistantConfig,
}

/// Root persistent store written atomically to `%APPDATA%\MinKey\minkey_profiles.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistentStore {
    pub version: u32,
    pub active_profile_id: String,
    /// Destroy WebView2 window when closing Dashboard to reclaim ~100MB RAM in background.
    pub eco_ram_mode: bool,
    /// UI theme (`"dark"` | `"light"`).
    pub ui_theme: String,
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
            profiles: vec![default_profile, coding_profile],
        }
    }
}

impl PersistentStore {
    pub fn config_file_path() -> PathBuf {
        let mut base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        base.push("MinKey");
        let _ = fs::create_dir_all(&base);
        base.push("minkey_profiles.json");
        base
    }

    pub fn load_or_default() -> Self {
        let path = Self::config_file_path();
        if let Ok(raw) = fs::read_to_string(&path)
            && let Ok(mut parsed) = serde_json::from_str::<Self>(&raw)
            && !parsed.profiles.is_empty()
        {
            if !parsed
                .profiles
                .iter()
                .any(|p| p.id == parsed.active_profile_id)
            {
                parsed.active_profile_id = parsed.profiles[0].id.clone();
            }
            return parsed;
        }
        let store = Self::default();
        let _ = store.save();
        store
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_file_path();
        let tmp_path = path.with_extension("json.tmp");
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(&tmp_path, json).map_err(|e| e.to_string())?;
        fs::rename(&tmp_path, &path).map_err(|e| e.to_string())?;
        Ok(())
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
