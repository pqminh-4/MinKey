export type InputMethod = "telex" | "simple_telex" | "vni" | "viqr" | "custom";
export type ToneStyle = "modern" | "traditional";
export type Charset =
  | "unicode"
  | "unicode_composite"
  | "vni_windows"
  | "tcvn3"
  | "cp1258";
export type InjectionMode = "auto" | "fast_atomic" | "autocomplete_safe";
export type AppInputRule =
  | "remember_last"
  | "force_vietnamese"
  | "force_english"
  | "bypass_hook";
export type TextCaseTransform =
  | "keep"
  | "upper_case"
  | "lower_case"
  | "title_case"
  | "sentence_case";
export type ToneName = "ngang" | "sac" | "huyen" | "hoi" | "nga" | "nang";

export type UiTheme = "dark" | "light";
export type UiAccent = "sapphire" | "indigo" | "emerald" | "amber" | "rose";
export type PerformanceMode = "auto" | "quality" | "lite";
export type EffectivePerformanceMode = "quality" | "lite";

export interface HardwareProfile {
  total_ram_mb: number;
  logical_cpus: number;
  os_build: number;
  is_windows_11: boolean;
  supports_mica: boolean;
  windows_transparency_enabled: boolean;
  windows_animations_enabled: boolean;
  is_remote_desktop: boolean;
  recommended_mode: EffectivePerformanceMode | string;
  recommendation_reason: string;
}

export interface AppearancePayload {
  ui_theme: UiTheme | string;
  ui_accent: UiAccent | string;
  performance_mode: PerformanceMode | string;
  effective_performance_mode: EffectivePerformanceMode | string;
}

export interface CustomKeymap {
  tone_sac: string;
  tone_huyen: string;
  tone_hoi: string;
  tone_nga: string;
  tone_nang: string;
  remove_tone: string;
  circumflex_a: string;
  circumflex_e: string;
  circumflex_o: string;
  breve_a: string;
  horn_ou: string;
  stroke_d: string;
}

export interface EngineConfig {
  vietnamese_enabled: boolean;
  input_method: InputMethod;
  charset: Charset;
  tone_style: ToneStyle;
  free_tone_marking: boolean;
  spellcheck_enabled: boolean;
  smart_english_restore: boolean;
  allow_foreign_consonants: boolean;
  quick_start_consonants: boolean;
  quick_end_consonants: boolean;
  telex_bracket_vowels: boolean;
  snippets_enabled: boolean;
  snippets_in_english_mode: boolean;
  custom_keymap: CustomKeymap;
}

export interface PlatformSettings {
  injection_mode: InjectionMode;
  smart_per_app_enabled: boolean;
  game_fullscreen_bypass: boolean;
  ctrl_shift_toggle: boolean;
  alt_z_toggle: boolean;
  show_floating_hud: boolean;
  per_app_rules: Record<string, AppInputRule>;
}

export interface SnippetEntry {
  trigger: string;
  expansion: string;
  category: string;
  enabled: boolean;
  case_sensitive: boolean;
}

export type AiProviderId =
  | "gemini_web"
  | "chatgpt_web"
  | "gemini_cli"
  | "codex_cli"
  | "gemini"
  | "openai"
  | "ollama";

export interface AiAssistantConfig {
  enabled: boolean;
  provider: AiProviderId | string;
  model: string;
  endpoint_url: string;
  hotkey_label: string;
  has_api_key: boolean;
}

export interface CliLoginStatus {
  gemini_cli_installed: boolean;
  gemini_cli_path: string | null;
  codex_cli_installed: boolean;
  codex_cli_path: string | null;
}

export interface ForegroundAppInfo {
  hwnd: number;
  pid: number;
  exe_name: string;
  exe_path: string;
  window_title: string;
  is_fullscreen: boolean;
}

export interface ProfileBrief {
  id: string;
  name: string;
}

export interface SyllableBreakdown {
  initial: string;
  medial: string;
  nucleus: string;
  coda: string;
  tone: ToneName;
}

export interface SandboxInspection {
  rendered: string;
  last_word_breakdown: SyllableBreakdown | null;
}

export interface UpdateInfo {
  current_version: string;
  latest_version: string;
  release_notes: string;
  published_at: string | null;
  download_url: string;
  releases_page_url: string;
  is_portable: boolean;
}

export interface UpdateProgressEvent {
  stage: "checking" | "downloading" | "verifying" | "installing" | "error" | string;
  downloaded_bytes: number;
  total_bytes: number | null;
  percent: number;
  message: string | null;
}

export interface AppSnapshot {
  app_version: string;
  active_profile_id: string;
  profiles: ProfileBrief[];
  eco_ram_mode: boolean;
  ui_theme: UiTheme | string;
  ui_accent: UiAccent | string;
  performance_mode: PerformanceMode | string;
  effective_performance_mode: EffectivePerformanceMode | string;
  hardware_profile: HardwareProfile;
  is_admin: boolean;
  is_portable: boolean;
  can_use_elevated_auto_start: boolean;
  auto_start_enabled: boolean;
  auto_start_elevated: boolean;
  auto_start_minimized: boolean;
  auto_start_duplicate_run: boolean;
  auto_start_needs_sync: boolean;
  auto_start_task_access_denied: boolean;
  start_minimized_to_tray: boolean;
  auto_elevate_admin: boolean;
  auto_check_updates: boolean;
  pending_update: UpdateInfo | null;
  open_update_modal_requested: boolean;
  engine: EngineConfig;
  platform: PlatformSettings;
  snippets: SnippetEntry[];
  ai: AiAssistantConfig;
  recent_apps: ForegroundAppInfo[];
  app_icons: Record<string, string>;
  last_latency_us: number;
  hook_reinstall_count?: number;
  stuck_mod_recoveries?: number;
  bypass_reason?: string | null;
}

declare global {
  interface Window {
    __MINKEY_BOOTSTRAP__?: AppSnapshot;
    __MINKEY_APPEARANCE__?: AppearancePayload;
  }
}

export type NavTabId =
  | "overview"
  | "engine"
  | "per-app"
  | "snippets"
  | "ai"
  | "toolkit"
  | "settings";

export type AiQuickAction =
  | { kind: "restore_accents_and_fix" }
  | { kind: "translate_bilingual" }
  | { kind: "rewrite_professional" }
  | { kind: "rewrite_concise" }
  | { kind: "custom"; instruction: string };

export interface AiExecutionResult {
  output_text: string;
  elapsed_ms: number;
  provider: string;
  model: string;
}

export interface CapturedSelection {
  target_hwnd: number;
  selected_text: string;
  anchor_point: [number, number];
}

export type PlatformEventPayload =
  | {
      type: "mode_changed";
      vietnamese_enabled: boolean;
      app_exe: string;
      hud_point: [number, number] | null;
    }
  | {
      type: "tray_config_updated";
      engine: EngineConfig;
      platform: PlatformSettings;
    }
  | ({ type: "foreground_app_changed" } & ForegroundAppInfo)
  | {
      type: "engine_state_updated";
      word_surface: string;
      breakdown: SyllableBreakdown | null;
      latency_us: number;
    }
  | { type: "ai_assistant_hotkey" }
  | {
      type: "update_available_notification";
      version: string;
      summary: string;
      silent: boolean;
    }
  | { type: "update_notification_cleared" }
  | {
      type: "bypass_state_changed";
      bypassed: boolean;
      reason: string | null;
    }
  | {
      type: "hook_recovered";
      reason: string;
      reinstall_count: number;
    }
  | { type: "hook_error"; message: string };
