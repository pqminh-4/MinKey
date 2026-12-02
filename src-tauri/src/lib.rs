pub mod config_store;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;

use config_store::{AiAssistantConfig, PersistentStore, UserProfile};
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
    CapturedSelection, ForegroundAppInfo, PlatformEvent, PlatformService, PlatformSettings,
    SharedState, SingleInstanceGuard, capture_inline_selection, commit_inline_replacement,
    get_app_icon_data_url, is_auto_start_enabled, is_running_as_admin,
    query_caret_or_cursor_point, read_clipboard_text, refocus_window, request_relaunch_as_admin,
    set_auto_start_enabled, write_clipboard_text,
};
use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    WindowEvent,
};

static QUIT_REQUESTED: AtomicBool = AtomicBool::new(false);

pub struct AppManagedState {
    pub shared: Arc<SharedState>,
    pub store: Mutex<PersistentStore>,
    pub pending_ai_capture: Mutex<CapturedSelection>,
    pub _service: Mutex<PlatformService>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileBrief {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSnapshot {
    pub active_profile_id: String,
    pub profiles: Vec<ProfileBrief>,
    pub eco_ram_mode: bool,
    pub ui_theme: String,
    pub is_admin: bool,
    pub auto_start_enabled: bool,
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
    let store = managed.store.lock().expect("store lock");
    let profiles = store
        .profiles
        .iter()
        .map(|p| ProfileBrief {
            id: p.id.clone(),
            name: p.name.clone(),
        })
        .collect();
    let mut ai = store.active_profile().ai.clone();
    ai.has_api_key = has_api_key(&ai.provider);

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
        active_profile_id: store.active_profile_id.clone(),
        profiles,
        eco_ram_mode: store.eco_ram_mode,
        ui_theme: store.ui_theme.clone(),
        is_admin: is_running_as_admin(),
        auto_start_enabled: is_auto_start_enabled(),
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
    if let Ok(mut store) = state.store.lock() {
        store.active_profile_mut().engine.vietnamese_enabled = enabled;
        let _ = store.save();
    }
    build_snapshot(&state)
}

#[tauri::command]
fn update_engine_config(config: EngineConfig, state: State<'_, AppManagedState>) -> AppSnapshot {
    state.shared.update_engine_config(config.clone());
    if let Ok(mut store) = state.store.lock() {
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
    if let Ok(mut store) = state.store.lock() {
        store.active_profile_mut().platform = settings;
        let _ = store.save();
    }
    build_snapshot(&state)
}

#[tauri::command]
fn update_ai_settings(ai: AiAssistantConfig, state: State<'_, AppManagedState>) -> AppSnapshot {
    if let Ok(mut store) = state.store.lock() {
        store.active_profile_mut().ai = ai;
        let _ = store.save();
    }
    build_snapshot(&state)
}

#[tauri::command]
fn set_app_preferences(
    eco_ram_mode: bool,
    ui_theme: String,
    state: State<'_, AppManagedState>,
) -> AppSnapshot {
    if let Ok(mut store) = state.store.lock() {
        store.eco_ram_mode = eco_ram_mode;
        store.ui_theme = ui_theme;
        let _ = store.save();
    }
    build_snapshot(&state)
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
    let mut engine = Engine::new(cfg);
    let mut last_breakdown = None;
    for ch in word.chars() {
        let res = engine.process_char(ch);
        if res.breakdown.is_some() {
            last_breakdown = res.breakdown;
        }
    }
    SandboxInspection {
        rendered: engine.current_word_utf8(),
        last_word_breakdown: last_breakdown,
    }
}

#[tauri::command]
fn switch_profile(profile_id: String, state: State<'_, AppManagedState>) -> AppSnapshot {
    if let Ok(mut store) = state.store.lock()
        && let Some(profile) = store.profiles.iter().find(|p| p.id == profile_id).cloned()
    {
        store.active_profile_id = profile_id;
        state.shared.update_engine_config(profile.engine);
        state.shared.update_platform_settings(profile.platform);
        state.shared.set_snippets(profile.snippets);
        let _ = store.save();
    }
    build_snapshot(&state)
}

#[tauri::command]
fn create_profile(name: String, state: State<'_, AppManagedState>) -> AppSnapshot {
    let trimmed = name.trim();
    if !trimmed.is_empty()
        && let Ok(mut store) = state.store.lock()
    {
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
    if let Ok(mut store) = state.store.lock()
        && store.profiles.len() > 1
    {
        store.profiles.retain(|p| p.id != profile_id);
        if store.active_profile_id == profile_id {
            let fallback = store.profiles[0].clone();
            store.active_profile_id = fallback.id;
            state.shared.update_engine_config(fallback.engine);
            state.shared.update_platform_settings(fallback.platform);
            state.shared.set_snippets(fallback.snippets);
        }
        let _ = store.save();
    }
    build_snapshot(&state)
}

#[tauri::command]
fn export_backup_json(state: State<'_, AppManagedState>) -> Result<String, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    serde_json::to_string_pretty(&*store).map_err(|e| e.to_string())
}

#[tauri::command]
fn import_backup_json(
    json_content: String,
    state: State<'_, AppManagedState>,
) -> Result<AppSnapshot, String> {
    let parsed: PersistentStore =
        serde_json::from_str(&json_content).map_err(|e| format!("JSON không hợp lệ: {e}"))?;
    if parsed.profiles.is_empty() {
        return Err("File cấu hình không chứa hồ sơ nào.".to_string());
    }
    if let Ok(mut store) = state.store.lock() {
        *store = parsed;
        let active = store.active_profile().clone();
        state.shared.update_engine_config(active.engine);
        state.shared.update_platform_settings(active.platform);
        state.shared.set_snippets(active.snippets);
        store.save()?;
    }
    Ok(build_snapshot(&state))
}

#[tauri::command]
fn close_dashboard_window(app: AppHandle, state: State<'_, AppManagedState>) {
    let eco = state
        .store
        .lock()
        .map(|s| s.eco_ram_mode)
        .unwrap_or(false);
    if let Some(win) = app.get_webview_window("dashboard") {
        if eco {
            let _ = win.destroy();
        } else {
            let _ = win.hide();
        }
    }
}

#[tauri::command]
fn set_auto_start(enabled: bool, state: State<'_, AppManagedState>) -> Result<AppSnapshot, String> {
    set_auto_start_enabled(enabled)?;
    Ok(build_snapshot(&state))
}

#[tauri::command]
fn relaunch_admin(app: AppHandle, state: State<'_, AppManagedState>) -> Result<(), String> {
    request_relaunch_as_admin()?;
    QUIT_REQUESTED.store(true, Ordering::SeqCst);
    if let Ok(mut svc) = state._service.lock() {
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
        open_or_navigate_web_companion(&app, &url_str, &title)
    })
    .await
    .map_err(|e| format!("Lỗi tác vụ mở Web AI Companion: {e}"))?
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
    tauri::async_runtime::spawn_blocking(move || {
        open_or_navigate_web_companion(&app, &url_str, &title)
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

fn open_or_navigate_web_companion(app: &AppHandle, url_str: &str, title: &str) -> Result<(), String> {
    let parsed_url = tauri::Url::parse(url_str).map_err(|e| format!("URL không hợp lệ: {e}"))?;

    if let Some(win) = app.get_webview_window("web-ai") {
        let _ = win.set_title(title);
        let _ = win.navigate(parsed_url);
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

pub fn show_or_create_ai_bar(app: &AppHandle, capture: &CapturedSelection) {
    if let Some(win) = app.get_webview_window("ai-bar") {
        let _ = win.center();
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
        apply_glass_vibrancy(&win);
        let _ = win.set_focus();
        let _ = app.emit("minkey://ai-session", capture);
    }
}

#[tauri::command]
fn quit_application(app: AppHandle, state: State<'_, AppManagedState>) {
    QUIT_REQUESTED.store(true, Ordering::SeqCst);
    if let Ok(mut svc) = state._service.lock() {
        svc.shutdown();
    }
    app.exit(0);
}

fn apply_glass_vibrancy(win: &WebviewWindow) {
    #[cfg(target_os = "windows")]
    {
        // Prefer rich dark Acrylic glass, gracefully fallback to Mica if Acrylic is unsupported
        if window_vibrancy::apply_acrylic(win, Some((10, 14, 24, 200))).is_err() {
            let _ = window_vibrancy::apply_mica(win, Some(true));
        }
    }
}

pub fn open_or_focus_dashboard(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("dashboard") {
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
    .center()
    .build()
    {
        apply_glass_vibrancy(&win);
        let _ = win.set_focus();
    }
}

pub fn run() {
    let wait_relaunch = std::env::args().any(|a| a == "--relaunch");
    let Some(_single_instance_guard) = SingleInstanceGuard::try_acquire(wait_relaunch) else {
        // Another MinKey instance is already running — we signaled it to open its Dashboard!
        return;
    };

    let store = PersistentStore::load_or_default();
    let initial_profile = store.active_profile().clone();

    let shared = Arc::new(SharedState::new(
        initial_profile.engine,
        initial_profile.platform,
    ));
    shared.set_snippets(initial_profile.snippets);

    let (tx, rx) = mpsc::channel();
    shared.subscribe(tx);

    let service = PlatformService::start(Arc::clone(&shared), true);

    let managed = AppManagedState {
        shared: Arc::clone(&shared),
        store: Mutex::new(store),
        pending_ai_capture: Mutex::new(CapturedSelection::default()),
        _service: Mutex::new(service),
    };

    let app = tauri::Builder::default()
        .manage(managed)
        .setup(move |app| {
            if let Some(win) = app.get_webview_window("dashboard") {
                apply_glass_vibrancy(&win);
            }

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
                            PlatformEvent::AiAssistantHotkey => {
                                let enabled = app_handle
                                    .try_state::<AppManagedState>()
                                    .and_then(|s| s.store.lock().ok().map(|st| st.active_profile().ai.enabled))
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
                    .and_then(|s| s.store.lock().ok().map(|st| st.eco_ram_mode))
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
            relaunch_admin,
            preview_floating_hud,
            save_ai_api_key,
            delete_ai_api_key,
            test_ai_connection,
            execute_ai_action,
            get_cli_login_status,
            launch_cli_login,
            open_web_ai_login,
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
