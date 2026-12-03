pub mod config_store;
pub mod updater;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, mpsc};
use std::thread;

use config_store::{AiAssistantConfig, PersistentStore, UserProfile};
use updater::{
    GITHUB_RELEASES_URL, UpdateInfo, UpdaterState, check_for_update_core,
    install_pending_update_core, normalize_version_tag, spawn_background_update_scheduler,
};
use minkey_ai::{
    AiExecutionResult, AiQuickAction, AiRuntimeConfig, CliLoginStatus,
    build_web_companion_prompt, build_web_companion_url, delete_api_key, detect_cli_status,
    has_api_key, launch_cli_login_terminal, run_inline_action, save_api_key,
    test_provider_connection,
};
use minkey_core::{
    Charset, Engine, EngineConfig, SnippetEntry, SnippetStore, SyllableBreakdown,
    TextCaseTransform, convert_text,
};
use minkey_platform_win::{
    AutoStartStatus, CapturedSelection, ForegroundAppInfo, PlatformEvent, PlatformService,
    PlatformSettings, SharedState, SingleInstanceGuard, capture_inline_selection,
    clamp_hud_to_monitor_sized, commit_inline_replacement, get_app_icon_data_url,
    get_monitor_dpi_at_point, is_running_as_admin, query_auto_start_status,
    query_caret_or_cursor_point, read_clipboard_text, refocus_window, request_relaunch_as_admin,
    request_relaunch_as_admin_with_args, set_auto_start_configured,
    signal_existing_instance_open_dashboard, write_clipboard_text,
};
use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, RunEvent, State, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};

static QUIT_REQUESTED: AtomicBool = AtomicBool::new(false);
static CACHED_IS_ADMIN: OnceLock<bool> = OnceLock::new();

fn cached_is_admin() -> bool {
    *CACHED_IS_ADMIN.get_or_init(is_running_as_admin)
}

pub struct AppManagedState {
    pub shared: Arc<SharedState>,
    pub store: Mutex<PersistentStore>,
    pub pending_ai_capture: Mutex<CapturedSelection>,
    pub auto_start_cache: Mutex<AutoStartStatus>,
    pub updater: UpdaterState,
    pub single_instance: Mutex<Option<SingleInstanceGuard>>,
    pub service: Mutex<PlatformService>,
}

/// Cleanly stops keyboard hooks, HUD, System Tray, and releases the single-instance mutex
/// right before the signed NSIS/MSI updater installer overwrites `minkey-app.exe`.
pub fn prepare_for_installer_exit(app: &AppHandle) {
    QUIT_REQUESTED.store(true, Ordering::SeqCst);
    if let Some(st) = app.try_state::<AppManagedState>() {
        if let Ok(mut svc) = st.service.lock() {
            svc.shutdown();
        }
        if let Ok(mut guard) = st.single_instance.lock() {
            let _ = guard.take();
        }
    }
}

fn lock_store(managed: &AppManagedState) -> MutexGuard<'_, PersistentStore> {
    managed
        .store
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileBrief {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSnapshot {
    pub app_version: String,
    pub active_profile_id: String,
    pub profiles: Vec<ProfileBrief>,
    pub eco_ram_mode: bool,
    pub ui_theme: String,
    pub is_admin: bool,
    pub auto_start_enabled: bool,
    pub auto_start_elevated: bool,
    pub start_minimized_to_tray: bool,
    pub auto_elevate_admin: bool,
    pub auto_check_updates: bool,
    pub pending_update: Option<UpdateInfo>,
    pub engine: EngineConfig,
    pub platform: PlatformSettings,
    pub snippets: Vec<SnippetEntry>,
    pub ai: AiAssistantConfig,
    pub recent_apps: Vec<ForegroundAppInfo>,
    pub app_icons: HashMap<String, String>,
    pub last_latency_us: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SandboxInspection {
    pub rendered: String,
    pub last_word_breakdown: Option<SyllableBreakdown>,
}

fn build_snapshot(managed: &AppManagedState) -> AppSnapshot {
    let (
        active_profile_id,
        profiles,
        eco_ram_mode,
        ui_theme,
        start_minimized_to_tray,
        auto_elevate_admin,
        auto_check_updates,
        mut ai,
    ) = {
        let store = lock_store(managed);
        let profiles = store
            .profiles
            .iter()
            .map(|p| ProfileBrief {
                id: p.id.clone(),
                name: p.name.clone(),
            })
            .collect();
        (
            store.active_profile_id.clone(),
            profiles,
            store.eco_ram_mode,
            store.ui_theme.clone(),
            store.start_minimized_to_tray,
            store.auto_elevate_admin,
            store.auto_check_updates,
            store.active_profile().ai.clone(),
        )
    };

    let auto_start_status = managed
        .auto_start_cache
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();

    ai.has_api_key = if matches!(ai.provider.as_str(), "gemini" | "openai" | "ollama") {
        has_api_key(&ai.provider)
    } else {
        false
    };

    let recent_apps: Vec<ForegroundAppInfo> = managed
        .shared
        .recent_apps()
        .into_iter()
        .filter(|a| !matches!(a.exe_name.as_str(), "minkey-app.exe" | "minkey.exe"))
        .collect();

    let mut app_icons = HashMap::new();
    for app in &recent_apps {
        if let Some(data_url) = get_app_icon_data_url(&app.exe_path) {
            app_icons.insert(app.exe_name.clone(), data_url);
        }
    }

    AppSnapshot {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        active_profile_id,
        profiles,
        eco_ram_mode,
        ui_theme,
        is_admin: cached_is_admin(),
        auto_start_enabled: auto_start_status.enabled,
        auto_start_elevated: auto_start_status.elevated_task,
        start_minimized_to_tray,
        auto_elevate_admin,
        auto_check_updates,
        pending_update: managed.updater.current_info(),
        engine: managed.shared.engine_config(),
        platform: managed.shared.platform_settings(),
        snippets: managed.shared.snippets(),
        ai,
        recent_apps,
        app_icons,
        last_latency_us: managed.shared.last_latency_us(),
    }
}

#[tauri::command]
fn get_app_snapshot(state: State<'_, AppManagedState>) -> AppSnapshot {
    build_snapshot(&state)
}

#[tauri::command]
fn set_vietnamese_enabled(enabled: bool, state: State<'_, AppManagedState>) -> AppSnapshot {
    state.shared.set_vietnamese_mode(enabled);
    {
        let mut store = lock_store(&state);
        store.active_profile_mut().engine.vietnamese_enabled = enabled;
        let _ = store.save();
    }
    build_snapshot(&state)
}

#[tauri::command]
fn update_engine_config(config: EngineConfig, state: State<'_, AppManagedState>) -> AppSnapshot {
    state.shared.update_engine_config(config.clone());
    {
        let mut store = lock_store(&state);
        store.active_profile_mut().engine = config;
        let _ = store.save();
    }
    build_snapshot(&state)
}

#[tauri::command]
fn update_platform_settings(
    settings: PlatformSettings,
    state: State<'_, AppManagedState>,
) -> AppSnapshot {
    state.shared.update_platform_settings(settings.clone());
    {
        let mut store = lock_store(&state);
        store.active_profile_mut().platform = settings;
        let _ = store.save();
    }
    build_snapshot(&state)
}

#[tauri::command]
fn update_ai_settings(ai: AiAssistantConfig, state: State<'_, AppManagedState>) -> AppSnapshot {
    state.shared.set_ai_hotkey_enabled(ai.enabled);
    {
        let mut store = lock_store(&state);
        store.active_profile_mut().ai = ai;
        let _ = store.save();
    }
    build_snapshot(&state)
}

#[tauri::command]
fn set_app_preferences(
    app: AppHandle,
    eco_ram_mode: bool,
    ui_theme: String,
    state: State<'_, AppManagedState>,
) -> AppSnapshot {
    let normalized_theme = if ui_theme == "light" {
        "light".to_string()
    } else {
        "dark".to_string()
    };
    {
        let mut store = lock_store(&state);
        store.eco_ram_mode = eco_ram_mode;
        store.ui_theme = normalized_theme.clone();
        let _ = store.save();
    }
    if let Some(win) = app.get_webview_window("dashboard") {
        apply_glass_vibrancy(&win, &normalized_theme);
    }
    if let Some(win) = app.get_webview_window("ai-bar") {
        apply_glass_vibrancy(&win, &normalized_theme);
    }
    build_snapshot(&state)
}

#[tauri::command]
fn read_system_clipboard() -> String {
    read_clipboard_text().unwrap_or_default()
}

#[tauri::command]
fn upsert_snippet(entry: SnippetEntry, state: State<'_, AppManagedState>) -> AppSnapshot {
    let mut store_snippets = SnippetStore::new();
    store_snippets.set_entries(state.shared.snippets());
    store_snippets.upsert(entry);
    let updated = store_snippets.entries().to_vec();
    state.shared.set_snippets(updated.clone());

    if let Ok(mut store) = state.store.lock() {
        store.active_profile_mut().snippets = updated;
        let _ = store.save();
    }
    build_snapshot(&state)
}

#[tauri::command]
fn delete_snippet(trigger: String, state: State<'_, AppManagedState>) -> AppSnapshot {
    let mut store_snippets = SnippetStore::new();
    store_snippets.set_entries(state.shared.snippets());
    store_snippets.remove(&trigger);
    let updated = store_snippets.entries().to_vec();
    state.shared.set_snippets(updated.clone());

    if let Ok(mut store) = state.store.lock() {
        store.active_profile_mut().snippets = updated;
        let _ = store.save();
    }
    build_snapshot(&state)
}

#[tauri::command]
fn import_unikey_macros(
    content: String,
    state: State<'_, AppManagedState>,
) -> Result<(usize, AppSnapshot), String> {
    let mut store_snippets = SnippetStore::new();
    store_snippets.set_entries(state.shared.snippets());
    let imported_count = store_snippets.import_unikey_format(&content);
    let updated = store_snippets.entries().to_vec();
    state.shared.set_snippets(updated.clone());

    if let Ok(mut store) = state.store.lock() {
        store.active_profile_mut().snippets = updated;
        store.save()?;
    }
    Ok((imported_count, build_snapshot(&state)))
}

#[tauri::command]
fn export_unikey_macros(state: State<'_, AppManagedState>) -> String {
    let mut store_snippets = SnippetStore::new();
    store_snippets.set_entries(state.shared.snippets());
    store_snippets.export_unikey_format()
}

#[tauri::command]
fn convert_charset_text(
    text: String,
    source: Charset,
    target: Charset,
    remove_diacritics: bool,
    case_transform: TextCaseTransform,
) -> String {
    convert_text(&text, source, target, remove_diacritics, case_transform)
}

#[tauri::command]
fn inspect_sandbox_word(word: String, state: State<'_, AppManagedState>) -> SandboxInspection {
    let mut cfg = state.shared.engine_config();
    cfg.snippets_enabled = false;
    cfg.vietnamese_enabled = true;

    let mut feed_engine = Engine::new(cfg.clone());
    let rendered = feed_engine.feed_str(&word);

    // Inspect the last active word (empty if user just typed trailing whitespace)
    let last_word_breakdown = if word.chars().last().is_none_or(char::is_whitespace) {
        None
    } else if let Some(last_tok) = word.split_whitespace().last() {
        let mut inspect_engine = Engine::new(cfg);
        let mut current_breakdown = None;
        for ch in last_tok.chars() {
            let res = inspect_engine.process_char(ch);
            current_breakdown = res.breakdown;
        }
        current_breakdown
    } else {
        None
    };

    SandboxInspection {
        rendered,
        last_word_breakdown,
    }
}

#[tauri::command]
fn switch_profile(profile_id: String, state: State<'_, AppManagedState>) -> AppSnapshot {
    let switched = {
        let mut store = lock_store(&state);
        if let Some(profile) = store.profiles.iter().find(|p| p.id == profile_id).cloned() {
            store.active_profile_id = profile_id;
            let _ = store.save();
            Some(profile)
        } else {
            None
        }
    };
    // Update `shared` AFTER releasing `store` lock to maintain strict lock ordering!
    if let Some(profile) = switched {
        state.shared.update_engine_config(profile.engine);
        state.shared.update_platform_settings(profile.platform);
        state.shared.set_snippets(profile.snippets);
        state.shared.set_ai_hotkey_enabled(profile.ai.enabled);
    }
    build_snapshot(&state)
}

#[tauri::command]
fn create_profile(name: String, state: State<'_, AppManagedState>) -> AppSnapshot {
    let trimmed = name.trim();
    if !trimmed.is_empty() {
        let mut store = lock_store(&state);
        let id = format!("profile_{}", chrono::Local::now().timestamp_millis());
        let current = store.active_profile().clone();
        let new_profile = UserProfile {
            id: id.clone(),
            name: trimmed.to_string(),
            engine: current.engine.clone(),
            platform: current.platform.clone(),
            snippets: current.snippets.clone(),
            ai: current.ai.clone(),
        };
        store.profiles.push(new_profile);
        store.active_profile_id = id;
        let _ = store.save();
    }
    build_snapshot(&state)
}

#[tauri::command]
fn delete_profile(profile_id: String, state: State<'_, AppManagedState>) -> AppSnapshot {
    let fallback_to_apply = {
        let mut store = lock_store(&state);
        if store.profiles.len() > 1 {
            store.profiles.retain(|p| p.id != profile_id);
            let next_active = if store.active_profile_id == profile_id {
                let fb = store.profiles[0].clone();
                store.active_profile_id = fb.id.clone();
                Some(fb)
            } else {
                None
            };
            let _ = store.save();
            next_active
        } else {
            None
        }
    };
    if let Some(fallback) = fallback_to_apply {
        state.shared.update_engine_config(fallback.engine);
        state.shared.update_platform_settings(fallback.platform);
        state.shared.set_snippets(fallback.snippets);
        state.shared.set_ai_hotkey_enabled(fallback.ai.enabled);
    }
    build_snapshot(&state)
}

#[tauri::command]
fn export_backup_json(state: State<'_, AppManagedState>) -> Result<String, String> {
    let store = lock_store(&state);
    serde_json::to_string_pretty(&*store).map_err(|e| e.to_string())
}

#[tauri::command]
fn import_backup_json(
    json_content: String,
    state: State<'_, AppManagedState>,
) -> Result<AppSnapshot, String> {
    let mut parsed: PersistentStore =
        serde_json::from_str(&json_content).map_err(|e| format!("JSON không hợp lệ: {e}"))?;
    if parsed.profiles.is_empty() {
        return Err("File cấu hình không chứa hồ sơ nào.".to_string());
    }
    if !parsed
        .profiles
        .iter()
        .any(|p| p.id == parsed.active_profile_id)
    {
        parsed.active_profile_id = parsed.profiles[0].id.clone();
    }

    let active = {
        let mut store = lock_store(&state);
        *store = parsed;
        store.save()?;
        store.active_profile().clone()
    };

    state.shared.update_engine_config(active.engine);
    state.shared.update_platform_settings(active.platform);
    state.shared.set_snippets(active.snippets);
    state.shared.set_ai_hotkey_enabled(active.ai.enabled);

    Ok(build_snapshot(&state))
}

#[tauri::command]
fn close_dashboard_window(app: AppHandle, state: State<'_, AppManagedState>) {
    let eco = lock_store(&state).eco_ram_mode;
    if let Some(win) = app.get_webview_window("dashboard") {
        if eco {
            let _ = win.destroy();
        } else {
            let _ = win.hide();
        }
    }
}

#[tauri::command]
async fn set_auto_start(
    enabled: bool,
    state: State<'_, AppManagedState>,
) -> Result<AppSnapshot, String> {
    let (auto_elevate, start_minimized) = {
        let store = lock_store(&state);
        (store.auto_elevate_admin, store.start_minimized_to_tray)
    };

    let status = tauri::async_runtime::spawn_blocking(move || {
        set_auto_start_configured(enabled, auto_elevate, start_minimized)
    })
    .await
    .map_err(|e| format!("Lỗi tác vụ cấu hình khởi động: {e}"))??;

    *state
        .auto_start_cache
        .lock()
        .unwrap_or_else(|p| p.into_inner()) = status;

    Ok(build_snapshot(&state))
}

#[tauri::command]
async fn set_startup_preferences(
    start_minimized_to_tray: bool,
    auto_elevate_admin: bool,
    state: State<'_, AppManagedState>,
) -> Result<AppSnapshot, String> {
    let was_auto_start = state
        .auto_start_cache
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .enabled;

    // If auto-start is already active, immediately re-sync Windows Task Scheduler / Registry first
    // so if the user cancels UAC while toggling Admin auto-start, we report the error cleanly.
    if was_auto_start {
        let updated_status = tauri::async_runtime::spawn_blocking(move || {
            set_auto_start_configured(true, auto_elevate_admin, start_minimized_to_tray)
        })
        .await
        .map_err(|e| format!("Lỗi đồng bộ cấu hình tự khởi động: {e}"))??;

        *state
            .auto_start_cache
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = updated_status;
    }

    {
        let mut store = lock_store(&state);
        store.start_minimized_to_tray = start_minimized_to_tray;
        store.auto_elevate_admin = auto_elevate_admin;
        let _ = store.save();
    }

    Ok(build_snapshot(&state))
}

#[tauri::command]
async fn check_for_updates(
    app: AppHandle,
    manual: bool,
) -> Result<Option<UpdateInfo>, String> {
    check_for_update_core(&app, manual).await
}

#[tauri::command]
async fn install_available_update(app: AppHandle) -> Result<(), String> {
    install_pending_update_core(&app).await
}

#[tauri::command]
fn skip_update_version(version: String, state: State<'_, AppManagedState>) -> AppSnapshot {
    let norm = normalize_version_tag(&version);
    if !norm.is_empty() {
        let mut store = lock_store(&state);
        store.skipped_update_version = Some(norm);
        let _ = store.save();
    }
    state.updater.clear_pending();
    build_snapshot(&state)
}

#[tauri::command]
fn set_auto_check_updates(enabled: bool, state: State<'_, AppManagedState>) -> AppSnapshot {
    {
        let mut store = lock_store(&state);
        store.auto_check_updates = enabled;
        let _ = store.save();
    }
    build_snapshot(&state)
}

#[tauri::command]
fn open_releases_page() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("cmd.exe")
            .args(["/C", "start", "", GITHUB_RELEASES_URL])
            .creation_flags(0x0800_0000)
            .spawn()
            .map_err(|e| format!("Không thể mở trình duyệt tới GitHub Releases: {e}"))?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("Chỉ hỗ trợ mở trình duyệt tự động trên Windows.".to_string())
    }
}

#[tauri::command]
fn relaunch_admin(app: AppHandle, state: State<'_, AppManagedState>) -> Result<(), String> {
    request_relaunch_as_admin()?;
    QUIT_REQUESTED.store(true, Ordering::SeqCst);
    if let Ok(mut svc) = state.service.lock() {
        svc.shutdown();
    }
    app.exit(0);
    Ok(())
}

#[tauri::command]
fn preview_floating_hud(state: State<'_, AppManagedState>) {
    let pt = query_caret_or_cursor_point();
    let vi = state.shared.engine_config().vietnamese_enabled;
    state.shared.emit(PlatformEvent::ModeChanged {
        vietnamese_enabled: vi,
        app_exe: "preview".to_string(),
        hud_point: pt,
    });
}

fn current_ai_runtime_config(state: &AppManagedState) -> AiRuntimeConfig {
    let ai = state
        .store
        .lock()
        .map(|s| s.active_profile().ai.clone())
        .unwrap_or_default();
    AiRuntimeConfig {
        provider: ai.provider,
        model: ai.model,
        endpoint_url: ai.endpoint_url,
    }
}

#[tauri::command]
fn save_ai_api_key(
    provider: String,
    api_key: String,
    state: State<'_, AppManagedState>,
) -> Result<AppSnapshot, String> {
    save_api_key(&provider, &api_key).map_err(|e| e.to_string())?;
    Ok(build_snapshot(&state))
}

#[tauri::command]
fn delete_ai_api_key(
    provider: String,
    state: State<'_, AppManagedState>,
) -> Result<AppSnapshot, String> {
    delete_api_key(&provider).map_err(|e| e.to_string())?;
    Ok(build_snapshot(&state))
}

#[tauri::command]
async fn test_ai_connection(
    state: State<'_, AppManagedState>,
) -> Result<AiExecutionResult, String> {
    let cfg = current_ai_runtime_config(&state);
    test_provider_connection(&cfg)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn execute_ai_action(
    action: AiQuickAction,
    input_text: String,
    state: State<'_, AppManagedState>,
) -> Result<AiExecutionResult, String> {
    let cfg = current_ai_runtime_config(&state);
    run_inline_action(&cfg, &action, &input_text)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_cli_login_status() -> CliLoginStatus {
    detect_cli_status()
}

#[tauri::command]
fn launch_cli_login(cli_provider: String) -> Result<(), String> {
    launch_cli_login_terminal(&cli_provider)
}

#[tauri::command]
async fn open_web_ai_login(app: AppHandle, provider: String) -> Result<(), String> {
    let url_str = build_web_companion_url(&provider, "");
    let title = if provider == "chatgpt_web" {
        "MinKey AI Companion — ChatGPT (Đăng nhập trực tiếp)"
    } else {
        "MinKey AI Companion — Google Gemini (Đăng nhập trực tiếp)"
    };
    let title = title.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        open_or_navigate_web_companion(&app, &url_str, &title, true)
    })
    .await
    .map_err(|e| format!("Lỗi tác vụ mở Web AI Companion: {e}"))?
}

#[tauri::command]
async fn focus_web_ai_window(app: AppHandle, provider: String) -> Result<(), String> {
    let url_str = build_web_companion_url(&provider, "");
    let title = if provider == "chatgpt_web" {
        "MinKey AI Companion — ChatGPT"
    } else {
        "MinKey AI Companion — Google Gemini"
    };
    let title = title.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        open_or_navigate_web_companion(&app, &url_str, &title, false)
    })
    .await
    .map_err(|e| format!("Lỗi tác vụ hiện Web AI Companion: {e}"))?
}

#[tauri::command]
async fn dispatch_web_ai_action(
    app: AppHandle,
    provider: String,
    action: AiQuickAction,
    input_text: String,
) -> Result<String, String> {
    let prompt = build_web_companion_prompt(&action, &input_text);
    // Always place the ready-to-paste prompt on Clipboard so Gemini Web is 1-step `Ctrl + V` + `Enter`,
    // while ChatGPT Web also auto-fills directly via official `?q=` query parameter!
    let _ = write_clipboard_text(&prompt);
    let url_str = build_web_companion_url(&provider, &prompt);
    let title = if provider == "chatgpt_web" {
        "MinKey AI Companion — ChatGPT"
    } else {
        "MinKey AI Companion — Google Gemini (Nhấn Ctrl+V để dán prompt)"
    };
    let title = title.to_string();
    let prompt_out = prompt.clone();
    // For ChatGPT Web we navigate to `?q=...` to pre-fill the prompt; for Gemini Web avoid reloading
    // an already-open Gemini session so the user can press Ctrl+V instantaneously!
    let force_navigate = provider == "chatgpt_web";
    tauri::async_runtime::spawn_blocking(move || {
        open_or_navigate_web_companion(&app, &url_str, &title, force_navigate)
    })
    .await
    .map_err(|e| format!("Lỗi tác vụ mở Web AI Companion: {e}"))??;
    Ok(prompt_out)
}

#[tauri::command]
fn apply_clipboard_to_target(app: AppHandle, state: State<'_, AppManagedState>) -> Result<(), String> {
    let text = read_clipboard_text()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "Clipboard hiện đang trống. Hãy sao chép câu trả lời từ Gemini/ChatGPT trước nhé!".to_string())?;

    let target_hwnd = state
        .pending_ai_capture
        .lock()
        .map(|g| g.target_hwnd)
        .unwrap_or(0);

    if let Some(win) = app.get_webview_window("ai-bar") {
        let _ = win.hide();
    }
    if let Some(web_win) = app.get_webview_window("web-ai") {
        let _ = web_win.minimize();
    }

    if target_hwnd != 0 {
        thread::spawn(move || {
            commit_inline_replacement(target_hwnd, &text);
        });
    }
    Ok(())
}

fn open_or_navigate_web_companion(
    app: &AppHandle,
    url_str: &str,
    title: &str,
    force_navigate: bool,
) -> Result<(), String> {
    let parsed_url = tauri::Url::parse(url_str).map_err(|e| format!("URL không hợp lệ: {e}"))?;

    if let Some(win) = app.get_webview_window("web-ai") {
        let same_host = win
            .url()
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
            == parsed_url.host_str().map(str::to_string);
        let _ = win.set_title(title);
        if force_navigate || !same_host {
            let _ = win.navigate(parsed_url);
        }
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
        return Ok(());
    }

    let win = WebviewWindowBuilder::new(app, "web-ai", WebviewUrl::External(parsed_url))
        .title(title)
        .inner_size(920.0, 760.0)
        .min_inner_size(480.0, 560.0)
        .background_color(tauri::window::Color(15, 23, 42, 255))
        .resizable(true)
        .always_on_top(false)
        .center()
        .build()
        .map_err(|e| format!("Không thể mở cửa sổ Web AI Companion: {e}"))?;

    let _ = win.set_focus();
    Ok(())
}

#[tauri::command]
fn get_ai_session(state: State<'_, AppManagedState>) -> CapturedSelection {
    state
        .pending_ai_capture
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

#[tauri::command]
async fn open_ai_command_bar(
    app: AppHandle,
    initial_text: Option<String>,
    state: State<'_, AppManagedState>,
) -> Result<(), String> {
    let capture = CapturedSelection {
        target_hwnd: 0,
        selected_text: initial_text.unwrap_or_default(),
        anchor_point: query_caret_or_cursor_point(),
    };
    if let Ok(mut guard) = state.pending_ai_capture.lock() {
        *guard = capture.clone();
    }
    tauri::async_runtime::spawn_blocking(move || {
        show_or_create_ai_bar(&app, &capture);
    })
    .await
    .map_err(|e| format!("Không thể mở thanh AI Command Bar: {e}"))?;
    Ok(())
}

#[tauri::command]
fn apply_ai_replacement(
    app: AppHandle,
    replacement_text: String,
    state: State<'_, AppManagedState>,
) {
    let target_hwnd = state
        .pending_ai_capture
        .lock()
        .map(|g| g.target_hwnd)
        .unwrap_or(0);

    if let Some(win) = app.get_webview_window("ai-bar") {
        let _ = win.hide();
    }

    if target_hwnd != 0 {
        thread::spawn(move || {
            commit_inline_replacement(target_hwnd, &replacement_text);
        });
    }
}

#[tauri::command]
fn dismiss_ai_bar(app: AppHandle, state: State<'_, AppManagedState>) {
    let target_hwnd = state
        .pending_ai_capture
        .lock()
        .map(|g| g.target_hwnd)
        .unwrap_or(0);

    if let Some(win) = app.get_webview_window("ai-bar") {
        let _ = win.hide();
    }
    if target_hwnd != 0 {
        refocus_window(target_hwnd);
    }
}

fn position_ai_bar_near_anchor(win: &WebviewWindow, anchor: (i32, i32)) {
    if anchor == (0, 0) {
        let _ = win.center();
        return;
    }
    let dpi = get_monitor_dpi_at_point(anchor.0, anchor.1);
    let scale = (dpi as f32 / 96.0).clamp(1.0, 2.5);
    let phys_w = (620.0 * scale).round() as i32;
    let phys_h = (460.0 * scale).round() as i32;
    let desired_x = anchor.0 - phys_w / 3;
    let desired_y = anchor.1 + (28.0 * scale).round() as i32;
    let (clamped_x, clamped_y) = clamp_hud_to_monitor_sized(desired_x, desired_y, phys_w, phys_h);
    let _ = win.set_position(PhysicalPosition::new(clamped_x, clamped_y));
}

fn current_ui_theme(app: &AppHandle) -> String {
    app.try_state::<AppManagedState>()
        .map(|s| lock_store(&s).ui_theme.clone())
        .unwrap_or_else(|| "dark".to_string())
}

pub fn show_or_create_ai_bar(app: &AppHandle, capture: &CapturedSelection) {
    let theme = current_ui_theme(app);
    if let Some(win) = app.get_webview_window("ai-bar") {
        position_ai_bar_near_anchor(&win, capture.anchor_point);
        apply_glass_vibrancy(&win, &theme);
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
        let _ = app.emit("minkey://ai-session", capture);
        return;
    }

    if let Ok(win) = WebviewWindowBuilder::new(
        app,
        "ai-bar",
        WebviewUrl::App("index.html".into()),
    )
    .title("MinKey AI Inline Assistant")
    .inner_size(620.0, 460.0)
    .background_color(tauri::window::Color(10, 14, 24, 0))
    .resizable(false)
    .decorations(false)
    .transparent(true)
    .shadow(true)
    .always_on_top(true)
    .skip_taskbar(true)
    .center()
    .build()
    {
        position_ai_bar_near_anchor(&win, capture.anchor_point);
        apply_glass_vibrancy(&win, &theme);
        let _ = win.set_focus();
        let _ = app.emit("minkey://ai-session", capture);
    }
}

#[tauri::command]
fn quit_application(app: AppHandle, state: State<'_, AppManagedState>) {
    QUIT_REQUESTED.store(true, Ordering::SeqCst);
    if let Ok(mut svc) = state.service.lock() {
        svc.shutdown();
    }
    app.exit(0);
}

fn apply_glass_vibrancy(win: &WebviewWindow, theme: &str) {
    #[cfg(target_os = "windows")]
    {
        let is_light = theme == "light";
        let tint = if is_light {
            Some((244, 247, 252, 215))
        } else {
            Some((10, 14, 24, 200))
        };
        // Prefer rich Acrylic glass tinted to match Dark/Light theme, gracefully fallback to Mica
        if window_vibrancy::apply_acrylic(win, tint).is_err() {
            let _ = window_vibrancy::apply_mica(win, Some(!is_light));
        }
    }
}

pub fn open_or_focus_dashboard(app: &AppHandle) {
    let theme = current_ui_theme(app);
    if let Some(win) = app.get_webview_window("dashboard") {
        apply_glass_vibrancy(&win, &theme);
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
        return;
    }

    if let Ok(win) = WebviewWindowBuilder::new(
        app,
        "dashboard",
        WebviewUrl::App("index.html".into()),
    )
    .title("MinKey — Next-Gen Vietnamese IME")
    .inner_size(1080.0, 720.0)
    .min_inner_size(900.0, 600.0)
    .decorations(false)
    .transparent(true)
    .shadow(true)
    .center()
    .build()
    {
        apply_glass_vibrancy(&win, &theme);
        let _ = win.set_focus();
    }
}

pub fn run() {
    let args: Vec<String> = std::env::args().collect();
    let wait_relaunch = args.iter().any(|a| a == "--relaunch");
    let cli_minimized = args.iter().any(|a| a == "--minimized");
    let no_elevate = args.iter().any(|a| a == "--no-elevate");

    // 1. Fast-path single-instance check BEFORE triggering any UAC dialog!
    // If an elevated MinKey is already running silently in System Tray, clicking the Desktop/Start
    // shortcut wakes its Dashboard immediately via UIPI-allowed message with ZERO UAC prompts.
    if !wait_relaunch && SingleInstanceGuard::is_another_instance_running() {
        if !cli_minimized {
            signal_existing_instance_open_dashboard();
        }
        return;
    }

    let store = PersistentStore::load_or_default();

    // 2. Auto-elevate on cold manual launch when `auto_elevate_admin` is enabled and not yet Admin.
    // On Windows boot via Task Scheduler (`/RL HIGHEST`), we are ALREADY Admin so zero UAC fires!
    if store.auto_elevate_admin && !cached_is_admin() && !no_elevate {
        let extra: Vec<&str> = if cli_minimized {
            vec!["--minimized"]
        } else {
            vec![]
        };
        if request_relaunch_as_admin_with_args(&extra).is_ok() {
            return;
        }
        // User declined UAC — continue gracefully in standard-user mode instead of exiting silently.
    }

    let Some(single_instance_guard) =
        SingleInstanceGuard::try_acquire_with_signal(wait_relaunch, !cli_minimized)
    else {
        return;
    };

    let initial_theme = store.ui_theme.clone();
    let initial_eco_ram = store.eco_ram_mode;
    let start_hidden = cli_minimized;
    let initial_profile = store.active_profile().clone();
    let initial_auto_start = query_auto_start_status();

    let shared = Arc::new(SharedState::new(
        initial_profile.engine,
        initial_profile.platform,
    ));
    shared.set_snippets(initial_profile.snippets);
    shared.set_ai_hotkey_enabled(initial_profile.ai.enabled);

    let (tx, rx) = mpsc::channel();
    shared.subscribe(tx);

    let service = PlatformService::start(Arc::clone(&shared), true);

    let managed = AppManagedState {
        shared: Arc::clone(&shared),
        store: Mutex::new(store),
        pending_ai_capture: Mutex::new(CapturedSelection::default()),
        auto_start_cache: Mutex::new(initial_auto_start),
        updater: UpdaterState::default(),
        single_instance: Mutex::new(Some(single_instance_guard)),
        service: Mutex::new(service),
    };

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(managed)
        .setup(move |app| {
            if let Some(win) = app.get_webview_window("dashboard") {
                if start_hidden {
                    // Stay completely hidden in System Tray (zero window flash!).
                    // If Eco RAM mode is active, release WebView2 immediately until user opens Dashboard.
                    if initial_eco_ram {
                        let _ = win.destroy();
                    }
                } else {
                    apply_glass_vibrancy(&win, &initial_theme);
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }

            // Launch quiet background update scheduler (works even when hidden in tray / Eco RAM!).
            spawn_background_update_scheduler(app.handle().clone());

            // Bridge native `PlatformEvent`s directly to Tauri frontend & window lifecycle!
            let app_handle = app.handle().clone();
            thread::Builder::new()
                .name("minkey-tauri-event-bridge".to_string())
                .spawn(move || {
                    while let Ok(ev) = rx.recv() {
                        match &ev {
                            PlatformEvent::RequestOpenDashboard => {
                                open_or_focus_dashboard(&app_handle);
                            }
                            PlatformEvent::RequestOpenUpdateDialog => {
                                open_or_focus_dashboard(&app_handle);
                                // Give Dashboard WebView a brief beat to mount if woken from Eco RAM!
                                let ah = app_handle.clone();
                                thread::spawn(move || {
                                    thread::sleep(std::time::Duration::from_millis(250));
                                    let _ = ah.emit("minkey://open-update-modal", ());
                                });
                            }
                            PlatformEvent::TrayConfigUpdated { engine, platform } => {
                                // Persist System Tray changes immediately so settings survive restart!
                                if let Some(st) = app_handle.try_state::<AppManagedState>() {
                                    let mut store = lock_store(&st);
                                    let prof = store.active_profile_mut();
                                    prof.engine = engine.clone();
                                    prof.platform = platform.clone();
                                    let _ = store.save();
                                }
                                let _ = app_handle.emit("minkey://platform-event", &ev);
                            }
                            PlatformEvent::AiAssistantHotkey => {
                                let enabled = app_handle
                                    .try_state::<AppManagedState>()
                                    .map(|s| lock_store(&s).active_profile().ai.enabled)
                                    .unwrap_or(true);
                                if enabled {
                                    let ah = app_handle.clone();
                                    thread::spawn(move || {
                                        let capture = capture_inline_selection();
                                        if let Some(st) = ah.try_state::<AppManagedState>()
                                            && let Ok(mut guard) = st.pending_ai_capture.lock()
                                        {
                                            *guard = capture.clone();
                                        }
                                        show_or_create_ai_bar(&ah, &capture);
                                    });
                                }
                            }
                            PlatformEvent::RequestQuit => {
                                QUIT_REQUESTED.store(true, Ordering::SeqCst);
                                // Cleanly unhook WH_KEYBOARD_LL, stop watcher/HUD/tray BEFORE exiting!
                                if let Some(st) = app_handle.try_state::<AppManagedState>()
                                    && let Ok(mut svc) = st.service.lock()
                                {
                                    svc.shutdown();
                                }
                                app_handle.exit(0);
                                break;
                            }
                            _ => {
                                let _ = app_handle.emit("minkey://platform-event", &ev);
                            }
                        }
                    }
                })
                .expect("failed to spawn minkey-tauri-event-bridge");

            Ok(())
        })
        .on_window_event(|window, event| {
            // Note: `web-ai` is intentionally allowed to close normally when clicking X so it
            // frees RAM immediately while WebView2 persists Google/ChatGPT cookies on disk.
            if window.label() == "ai-bar"
                && let WindowEvent::CloseRequested { api, .. } = event
                && !QUIT_REQUESTED.load(Ordering::SeqCst)
            {
                api.prevent_close();
                let _ = window.hide();
            } else if window.label() == "dashboard"
                && let WindowEvent::CloseRequested { api, .. } = event
                && !QUIT_REQUESTED.load(Ordering::SeqCst)
            {
                api.prevent_close();
                let app = window.app_handle();
                let eco = app
                    .try_state::<AppManagedState>()
                    .map(|s| lock_store(&s).eco_ram_mode)
                    .unwrap_or(false);
                if eco {
                    let _ = window.destroy();
                } else {
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_app_snapshot,
            set_vietnamese_enabled,
            update_engine_config,
            update_platform_settings,
            update_ai_settings,
            set_app_preferences,
            read_system_clipboard,
            upsert_snippet,
            delete_snippet,
            import_unikey_macros,
            export_unikey_macros,
            convert_charset_text,
            inspect_sandbox_word,
            switch_profile,
            create_profile,
            delete_profile,
            export_backup_json,
            import_backup_json,
            set_auto_start,
            set_startup_preferences,
            check_for_updates,
            install_available_update,
            skip_update_version,
            set_auto_check_updates,
            open_releases_page,
            relaunch_admin,
            preview_floating_hud,
            save_ai_api_key,
            delete_ai_api_key,
            test_ai_connection,
            execute_ai_action,
            get_cli_login_status,
            launch_cli_login,
            open_web_ai_login,
            focus_web_ai_window,
            dispatch_web_ai_action,
            apply_clipboard_to_target,
            get_ai_session,
            open_ai_command_bar,
            apply_ai_replacement,
            dismiss_ai_bar,
            close_dashboard_window,
            quit_application,
        ])
        .build(tauri::generate_context!())
        .expect("error while building MinKey Tauri application");

    app.run(|_app_handle, event| {
        if let RunEvent::ExitRequested { api, .. } = event
            && !QUIT_REQUESTED.load(Ordering::SeqCst)
        {
            // Keep background Rust IME daemon alive even when WebView2 is destroyed in Eco RAM Mode!
            api.prevent_exit();
        }
    });
}
