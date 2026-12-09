import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type {
  AiAssistantConfig,
  AiExecutionResult,
  AiQuickAction,
  AppearancePayload,
  AppSnapshot,
  CapturedSelection,
  Charset,
  CliLoginStatus,
  EngineConfig,
  PerformanceMode,
  PlatformEventPayload,
  PlatformSettings,
  SandboxInspection,
  SnippetEntry,
  TextCaseTransform,
  UiAccent,
  UpdateInfo,
  UpdateProgressEvent,
} from "./types";

const isTauri = (): boolean =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

const FALLBACK_SNAPSHOT: AppSnapshot = {
  app_version: "0.4.0",
  active_profile_id: "default",
  profiles: [
    { id: "default", name: "Máº·c Ä‘á»‹nh (Äa nÄƒng)" },
    { id: "coding", name: "Láº­p trÃ¬nh (Dev Mode)" },
  ],
  eco_ram_mode: false,
  ui_theme: "dark",
  ui_accent: "sapphire",
  performance_mode: "auto",
  effective_performance_mode: "quality",
  hardware_profile: {
    total_ram_mb: 16384,
    logical_cpus: 12,
    os_build: 22631,
    is_windows_11: true,
    supports_mica: true,
    windows_transparency_enabled: true,
    windows_animations_enabled: true,
    is_remote_desktop: false,
    recommended_mode: "quality",
    recommendation_reason:
      "Windows 11 Â· 16 GB RAM Â· 12 luá»“ng â€” Äá»§ máº¡nh cho cháº¿ Ä‘á»™ Äáº¹p Ä‘áº§y Ä‘á»§",
  },
  is_admin: false,
  is_portable: false,
  can_use_elevated_auto_start: true,
  auto_start_enabled: false,
  auto_start_elevated: false,
  auto_start_minimized: true,
  auto_start_duplicate_run: false,
  auto_start_needs_sync: false,
  auto_start_task_access_denied: false,
  start_minimized_to_tray: true,
  auto_elevate_admin: true,
  auto_check_updates: true,
  pending_update: null,
  open_update_modal_requested: false,
  engine: {
    vietnamese_enabled: true,
    input_method: "telex",
    charset: "unicode",
    tone_style: "modern",
    free_tone_marking: true,
    spellcheck_enabled: true,
    smart_english_restore: true,
    allow_foreign_consonants: false,
    quick_start_consonants: false,
    quick_end_consonants: false,
    telex_bracket_vowels: true,
    snippets_enabled: true,
    snippets_in_english_mode: false,
    custom_keymap: {
      tone_sac: "s",
      tone_huyen: "f",
      tone_hoi: "r",
      tone_nga: "x",
      tone_nang: "j",
      remove_tone: "z",
      circumflex_a: "a",
      circumflex_e: "e",
      circumflex_o: "o",
      breve_a: "w",
      horn_ou: "w",
      stroke_d: "d",
    },
  },
  platform: {
    injection_mode: "auto",
    smart_per_app_enabled: true,
    game_fullscreen_bypass: true,
    ctrl_shift_toggle: true,
    alt_z_toggle: true,
    show_floating_hud: true,
    per_app_rules: {},
  },
  snippets: [
    {
      trigger: "vn",
      expansion: "Viá»‡t Nam",
      category: "Äá»‹a danh",
      enabled: true,
      case_sensitive: true,
    },
    {
      trigger: "ko",
      expansion: "khÃ´ng",
      category: "ThÃ´ng dá»¥ng",
      enabled: true,
      case_sensitive: false,
    },
    {
      trigger: "dc",
      expansion: "Ä‘Æ°á»£c",
      category: "ThÃ´ng dá»¥ng",
      enabled: true,
      case_sensitive: false,
    },
    {
      trigger: "hnay",
      expansion: "hÃ´m nay ({{date:DD/MM/YYYY}})",
      category: "Äá»™ng (Dynamic)",
      enabled: true,
      case_sensitive: false,
    },
  ],
  ai: {
    enabled: true,
    provider: "gemini_web",
    model: "default",
    endpoint_url: "",
    hotkey_label: "Ctrl + Shift + Space",
    has_api_key: false,
  },
  recent_apps: [],
  app_icons: {},
  last_latency_us: 0,
  hook_reinstall_count: 0,
  stuck_mod_recoveries: 0,
  bypass_reason: null,
};

let mockState: AppSnapshot = structuredClone(FALLBACK_SNAPSHOT);

export const minkeyApi = {
  async getSnapshot(): Promise<AppSnapshot> {
    if (!isTauri()) return structuredClone(mockState);
    return invoke<AppSnapshot>("get_app_snapshot");
  },

  async getAppIcons(
    apps: Array<[string, string]>
  ): Promise<Record<string, string>> {
    if (!isTauri() || apps.length === 0) return {};
    return invoke<Record<string, string>>("get_app_icons", { apps });
  },

  async dashboardReady(): Promise<void> {
    if (isTauri()) {
      await invoke<void>("dashboard_ready");
    }
  },

  async reinstallKeyboardHook(): Promise<AppSnapshot> {
    if (!isTauri()) {
      mockState.hook_reinstall_count =
        (mockState.hook_reinstall_count ?? 0) + 1;
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("reinstall_keyboard_hook");
  },

  async setVietnameseEnabled(enabled: boolean): Promise<AppSnapshot> {
    if (!isTauri()) {
      mockState.engine.vietnamese_enabled = enabled;
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("set_vietnamese_enabled", { enabled });
  },

  async updateEngineConfig(config: EngineConfig): Promise<AppSnapshot> {
    if (!isTauri()) {
      mockState.engine = structuredClone(config);
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("update_engine_config", { config });
  },

  async updatePlatformSettings(settings: PlatformSettings): Promise<AppSnapshot> {
    if (!isTauri()) {
      mockState.platform = structuredClone(settings);
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("update_platform_settings", { settings });
  },

  async updateAiSettings(ai: AiAssistantConfig): Promise<AppSnapshot> {
    if (!isTauri()) {
      mockState.ai = structuredClone(ai);
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("update_ai_settings", { ai });
  },

  async setLiveTelemetryDemand(active: boolean): Promise<void> {
    if (isTauri()) {
      await invoke<void>("set_live_telemetry_demand", { active });
    }
  },

  async setAppPreferences(
    ecoRamMode: boolean,
    uiTheme: string,
    uiAccent?: UiAccent | string,
    performanceMode?: PerformanceMode | string
  ): Promise<AppSnapshot> {
    if (!isTauri()) {
      mockState.eco_ram_mode = ecoRamMode;
      mockState.ui_theme = uiTheme === "light" ? "light" : "dark";
      if (uiAccent) {
        mockState.ui_accent = uiAccent;
      }
      if (performanceMode) {
        mockState.performance_mode = performanceMode;
        mockState.effective_performance_mode =
          performanceMode === "lite"
            ? "lite"
            : performanceMode === "quality"
              ? "quality"
              : mockState.hardware_profile.recommended_mode === "lite"
                ? "lite"
                : "quality";
      }
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("set_app_preferences", {
      ecoRamMode,
      uiTheme,
      uiAccent: uiAccent ?? null,
      performanceMode: performanceMode ?? null,
    });
  },

  async upsertSnippet(entry: SnippetEntry): Promise<AppSnapshot> {
    if (!isTauri()) {
      const idx = mockState.snippets.findIndex((s) =>
        entry.case_sensitive || s.case_sensitive
          ? s.trigger === entry.trigger
          : s.trigger.toLowerCase() === entry.trigger.toLowerCase()
      );
      if (idx >= 0) mockState.snippets[idx] = entry;
      else mockState.snippets.push(entry);
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("upsert_snippet", { entry });
  },

  async deleteSnippet(trigger: string): Promise<AppSnapshot> {
    if (!isTauri()) {
      const exactIdx = mockState.snippets.findIndex(
        (s) => s.trigger === trigger
      );
      if (exactIdx >= 0) {
        mockState.snippets.splice(exactIdx, 1);
      } else {
        mockState.snippets = mockState.snippets.filter(
          (s) => s.trigger.toLowerCase() !== trigger.toLowerCase()
        );
      }
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("delete_snippet", { trigger });
  },

  async importUnikeyMacros(content: string): Promise<[number, AppSnapshot]> {
    if (!isTauri()) return [0, structuredClone(mockState)];
    return invoke<[number, AppSnapshot]>("import_unikey_macros", { content });
  },

  async exportUnikeyMacros(): Promise<string> {
    if (!isTauri()) return ";DO NOT DELETE THIS LINE*** version=1 ***\n";
    return invoke<string>("export_unikey_macros");
  },

  async convertCharsetText(
    text: string,
    source: Charset,
    target: Charset,
    removeDiacritics: boolean,
    caseTransform: TextCaseTransform
  ): Promise<string> {
    if (!isTauri()) return text;
    return invoke<string>("convert_charset_text", {
      text,
      source,
      target,
      removeDiacritics,
      caseTransform,
    });
  },

  async inspectSandboxWord(word: string): Promise<SandboxInspection> {
    if (!isTauri()) {
      return { rendered: word, last_word_breakdown: null };
    }
    return invoke<SandboxInspection>("inspect_sandbox_word", { word });
  },

  async switchProfile(profileId: string): Promise<AppSnapshot> {
    if (!isTauri()) {
      mockState.active_profile_id = profileId;
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("switch_profile", { profileId });
  },

  async createProfile(name: string): Promise<AppSnapshot> {
    if (!isTauri()) {
      const trimmed = name.trim();
      if (trimmed) {
        const id = `profile_${Date.now()}`;
        mockState.profiles.push({ id, name: trimmed });
        mockState.active_profile_id = id;
      }
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("create_profile", { name });
  },

  async deleteProfile(profileId: string): Promise<AppSnapshot> {
    if (!isTauri()) {
      if (mockState.profiles.length > 1) {
        mockState.profiles = mockState.profiles.filter(
          (p) => p.id !== profileId
        );
        if (mockState.active_profile_id === profileId) {
          mockState.active_profile_id = mockState.profiles[0].id;
        }
      }
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("delete_profile", { profileId });
  },

  async exportBackupJson(): Promise<string> {
    if (!isTauri()) return JSON.stringify(mockState, null, 2);
    return invoke<string>("export_backup_json");
  },

  async importBackupJson(jsonContent: string): Promise<AppSnapshot> {
    if (!isTauri()) {
      const parsed = JSON.parse(jsonContent) as Partial<AppSnapshot>;
      if (parsed && typeof parsed === "object") {
        mockState = { ...mockState, ...parsed };
      }
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("import_backup_json", { jsonContent });
  },

  async setAutoStart(enabled: boolean): Promise<AppSnapshot> {
    if (!isTauri()) {
      mockState.auto_start_enabled = enabled;
      mockState.auto_start_elevated = enabled && mockState.auto_elevate_admin;
      mockState.auto_start_minimized = enabled && mockState.start_minimized_to_tray;
      mockState.auto_start_duplicate_run = false;
      mockState.auto_start_needs_sync = false;
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("set_auto_start", { enabled });
  },

  async setStartupPreferences(
    startMinimizedToTray: boolean,
    autoElevateAdmin: boolean
  ): Promise<AppSnapshot> {
    if (!isTauri()) {
      mockState.start_minimized_to_tray = startMinimizedToTray;
      mockState.auto_elevate_admin = autoElevateAdmin;
      if (mockState.auto_start_enabled) {
        mockState.auto_start_elevated = autoElevateAdmin;
        mockState.auto_start_minimized = startMinimizedToTray;
        mockState.auto_start_needs_sync = false;
      }
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("set_startup_preferences", {
      startMinimizedToTray,
      autoElevateAdmin,
    });
  },

  async refreshAutoStartStatus(): Promise<AppSnapshot> {
    if (!isTauri()) return structuredClone(mockState);
    return invoke<AppSnapshot>("refresh_auto_start_status");
  },

  async syncAutoStart(): Promise<AppSnapshot> {
    if (!isTauri()) {
      mockState.auto_start_enabled = true;
      mockState.auto_start_elevated =
        mockState.auto_elevate_admin && mockState.can_use_elevated_auto_start;
      mockState.auto_start_minimized = mockState.start_minimized_to_tray;
      mockState.auto_start_duplicate_run = false;
      mockState.auto_start_needs_sync = false;
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("sync_auto_start");
  },

  async checkForUpdates(manual: boolean): Promise<UpdateInfo | null> {
    if (!isTauri()) return null;
    return invoke<UpdateInfo | null>("check_for_updates", { manual });
  },

  async installAvailableUpdate(): Promise<void> {
    if (!isTauri()) {
      throw new Error(
        "Cháº¿ Ä‘á»™ xem trÆ°á»›c trÃ¬nh duyá»‡t khÃ´ng há»— trá»£ cÃ i Ä‘áº·t báº£n cáº­p nháº­t."
      );
    }
    await invoke<void>("install_available_update");
  },

  async skipUpdateVersion(version: string): Promise<AppSnapshot> {
    if (!isTauri()) {
      mockState.pending_update = null;
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("skip_update_version", { version });
  },

  async setAutoCheckUpdates(enabled: boolean): Promise<AppSnapshot> {
    if (!isTauri()) {
      mockState.auto_check_updates = enabled;
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("set_auto_check_updates", { enabled });
  },

  async openReleasesPage(): Promise<void> {
    if (isTauri()) {
      await invoke<void>("open_releases_page");
    } else {
      window.open("https://github.com/pqminh-4/MinKey/releases/latest", "_blank");
    }
  },

  async onUpdateAvailable(
    handler: (info: UpdateInfo) => void
  ): Promise<UnlistenFn> {
    if (!isTauri()) return () => {};
    return listen<UpdateInfo>("minkey://update-available", (event) => {
      handler(event.payload);
    });
  },

  async onOpenUpdateModal(handler: () => void): Promise<UnlistenFn> {
    if (!isTauri()) return () => {};
    return listen<void>("minkey://open-update-modal", () => {
      handler();
    });
  },

  async onUpdateProgress(
    handler: (ev: UpdateProgressEvent) => void
  ): Promise<UnlistenFn> {
    if (!isTauri()) return () => {};
    return listen<UpdateProgressEvent>("minkey://update-progress", (event) => {
      handler(event.payload);
    });
  },

  async relaunchAsAdmin(): Promise<void> {
    if (isTauri()) {
      await invoke<void>("relaunch_admin");
    }
  },

  async previewFloatingHud(): Promise<void> {
    if (isTauri()) {
      await invoke<void>("preview_floating_hud");
    }
  },

  async saveAiApiKey(provider: string, apiKey: string): Promise<AppSnapshot> {
    if (!isTauri()) {
      mockState.ai.has_api_key = Boolean(apiKey.trim());
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("save_ai_api_key", { provider, apiKey });
  },

  async deleteAiApiKey(provider: string): Promise<AppSnapshot> {
    if (!isTauri()) {
      mockState.ai.has_api_key = false;
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("delete_ai_api_key", { provider });
  },

  async testAiConnection(): Promise<AiExecutionResult> {
    if (!isTauri()) {
      return {
        output_text: "OK",
        elapsed_ms: 120,
        provider: mockState.ai.provider,
        model: mockState.ai.model,
      };
    }
    return invoke<AiExecutionResult>("test_ai_connection");
  },

  async executeAiAction(
    action: AiQuickAction,
    inputText: string
  ): Promise<AiExecutionResult> {
    if (!isTauri()) {
      return {
        output_text: inputText,
        elapsed_ms: 180,
        provider: mockState.ai.provider,
        model: mockState.ai.model,
      };
    }
    return invoke<AiExecutionResult>("execute_ai_action", {
      action,
      inputText,
    });
  },

  async getAiSession(): Promise<CapturedSelection> {
    if (!isTauri()) {
      return { target_hwnd: 0, selected_text: "", anchor_point: [200, 200] };
    }
    return invoke<CapturedSelection>("get_ai_session");
  },

  async openAiCommandBar(initialText?: string): Promise<void> {
    if (isTauri()) {
      await invoke<void>("open_ai_command_bar", {
        initialText: initialText ?? null,
      });
    }
  },

  async applyAiReplacement(replacementText: string): Promise<void> {
    if (isTauri()) {
      await invoke<void>("apply_ai_replacement", { replacementText });
    }
  },

  async dismissAiBar(): Promise<void> {
    if (isTauri()) {
      await invoke<void>("dismiss_ai_bar");
    }
  },

  async getCliLoginStatus(): Promise<CliLoginStatus> {
    if (!isTauri()) {
      return {
        gemini_cli_installed: false,
        gemini_cli_path: null,
        codex_cli_installed: false,
        codex_cli_path: null,
      };
    }
    return invoke<CliLoginStatus>("get_cli_login_status");
  },

  async launchCliLogin(cliProvider: string): Promise<void> {
    if (isTauri()) {
      await invoke<void>("launch_cli_login", { cliProvider });
    }
  },

  async openWebAiLogin(provider: string): Promise<void> {
    if (isTauri()) {
      await invoke<void>("open_web_ai_login", { provider });
    }
  },

  async focusWebAiWindow(provider: string): Promise<void> {
    if (isTauri()) {
      await invoke<void>("focus_web_ai_window", { provider });
    }
  },

  async readSystemClipboard(): Promise<string> {
    if (isTauri()) {
      return invoke<string>("read_system_clipboard");
    }
    try {
      return await navigator.clipboard.readText();
    } catch {
      return "";
    }
  },

  async dispatchWebAiAction(
    provider: string,
    action: AiQuickAction,
    inputText: string
  ): Promise<string> {
    if (!isTauri()) return inputText;
    return invoke<string>("dispatch_web_ai_action", {
      provider,
      action,
      inputText,
    });
  },

  async applyClipboardToTarget(): Promise<void> {
    if (isTauri()) {
      await invoke<void>("apply_clipboard_to_target");
    }
  },

  async onAiSession(
    handler: (session: CapturedSelection) => void
  ): Promise<UnlistenFn> {
    if (!isTauri()) return () => {};
    return listen<CapturedSelection>("minkey://ai-session", (event) => {
      handler(event.payload);
    });
  },

  async onPlatformEvent(
    handler: (ev: PlatformEventPayload) => void
  ): Promise<UnlistenFn> {
    if (!isTauri()) return () => {};
    return listen<PlatformEventPayload>("minkey://platform-event", (event) => {
      handler(event.payload);
    });
  },

  async onThemeChanged(handler: (theme: string) => void): Promise<UnlistenFn> {
    if (!isTauri()) return () => {};
    return listen<string>("minkey://theme-changed", (event) => {
      handler(event.payload);
    });
  },

  async onAppearanceChanged(
    handler: (payload: AppearancePayload) => void
  ): Promise<UnlistenFn> {
    if (!isTauri()) return () => {};
    return listen<AppearancePayload>("minkey://appearance-changed", (event) => {
      handler(event.payload);
    });
  },

  async onDashboardShown(handler: () => void): Promise<UnlistenFn> {
    if (!isTauri()) return () => {};
    return listen<void>("minkey://dashboard-shown", () => {
      handler();
    });
  },

  async isWindowMaximized(): Promise<boolean> {
    if (!isTauri()) return false;
    try {
      return await getCurrentWindow().isMaximized();
    } catch {
      return false;
    }
  },

  async onWindowResized(handler: () => void): Promise<UnlistenFn> {
    if (!isTauri()) return () => {};
    return getCurrentWindow().onResized(() => {
      handler();
    });
  },

  minimizeWindow() {
    if (isTauri()) void getCurrentWindow().minimize();
  },

  toggleMaximizeWindow() {
    if (isTauri()) void getCurrentWindow().toggleMaximize();
  },

  closeToTray() {
    if (isTauri()) void invoke("close_dashboard_window");
  },

  quitApp() {
    if (isTauri()) void invoke("quit_application");
  },
};
