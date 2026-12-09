pub mod config_store;
pub mod updater;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, mpsc};
use std::thread;

use config_store::{
    AiAssistantConfig, PersistentStore, UserProfile, normalize_performance_mode,
    normalize_ui_accent, normalize_ui_theme,
};
use minkey_ai::{
    AiExecutionResult, AiQuickAction, AiRuntimeConfig, CliLoginStatus,
    build_web_companion_prompt, build_web_companion_url, delete_api_key, detect_cli_status,
    has_api_key, launch_cli_login_terminal, run_inline_action, save_api_key,
    test_provider_connection, validate_ai_endpoint_url,
};
use minkey_core::{
    Charset, Engine, EngineConfig, SnippetEntry, SnippetStore, SyllableBreakdown,
    TextCaseTransform, convert_text,
};
use minkey_platform_win::{
    AutoStartStatus, CapturedSelection, ForegroundAppInfo, HardwareProfile, PlatformEvent,
    PlatformService, PlatformSettings, SharedState, SingleInstanceGuard, accent_name_to_id,
    can_use_elevated_auto_start, capture_inline_selection, clamp_hud_to_monitor_sized,
    commit_inline_replacement, detect_hardware_profile, disable_windows_restart_manager,
    get_app_icon_data_url, get_monitor_dpi_at_point, is_running_as_admin, open_url_unelevated,
    query_auto_start_status, query_caret_or_cursor_point, read_clipboard_text,
    reconcile_auto_start_silent, refocus_window, request_relaunch_as_admin,
    request_relaunch_as_admin_with_args, resolve_effective_performance_mode,
    set_auto_start_configured, signal_existing_instance_open_dashboard,
    try_handle_autostart_helper_cli, update_run_registry_minimized_only, write_clipboard_text,
};
use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, RunEvent, State, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};
use updater::{
    GITHUB_RELEASES_URL, UpdateInfo, UpdaterState, check_for_update_core,
    cleanup_old_portable_exe, install_pending_update_core, is_portable_runtime,
    normalize_version_tag, spawn_background_update_scheduler,
};

static QUIT_REQUESTED: AtomicBool = AtomicBool::new(false);
static AI_CAPTURE_IN_FLIGHT: AtomicBool = AtomicBool::new(false);
static WEB_AI_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static CACHED_IS_ADMIN: OnceLock<bool> = OnceLock::new();
static CACHED_CAN_ELEVATE_AUTOSTART: OnceLock<bool> = OnceLock::new();
static PROFILE_ID_SEQ: AtomicU64 = AtomicU64::new(1);

static DASHBOARD_VISIBLE: AtomicBool = AtomicBool::new(false);
static DASHBOARD_READY: AtomicBool = AtomicBool::new(false);
static DASHBOARD_OPENING: AtomicBool = AtomicBool::new(false);
static SANDBOX_TELEMETRY_DEMAND: AtomicBool = AtomicBool::new(false);
static DASHBOARD_APPLIED_SURFACE: OnceLock<Mutex<Option<(String, String)>>> = OnceLock::new();
static AI_BAR_APPLIED_SURFACE: OnceLock<Mutex<Option<(String, String)>>> = OnceLock::new();

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppearancePayload {
    pub ui_theme: String,
    pub ui_accent: String,
    pub performance_mode: String,
    pub effective_performance_mode: String,
}

const MAX_PROFILES: usize = 32;
const MAX_PROFILE_NAME_CHARS: usize = 64;

fn cached_is_admin() -> bool {
    *CACHED_IS_ADMIN.get_or_init(is_running_as_admin)
}

fn cached_can_use_elevated_auto_start() -> bool {
    *CACHED_CAN_ELEVATE_AUTOSTART.get_or_init(can_use_elevated_auto_start)
}

fn sync_telemetry_gate(app: &AppHandle) {
    let visible = DASHBOARD_VISIBLE.load(Ordering::SeqCst);
    let Some(st) = app.try_state::<AppManagedState>() else {
        return;
    };
    let effective_lite = {
        let store = lock_store(&st);
        let hw = detect_hardware_profile();
        resolve_effective_performance_mode(&store.performance_mode, &hw) == "lite"
    };
    let active = visible && (!effective_lite || SANDBOX_TELEMETRY_DEMAND.load(Ordering::SeqCst));
    st.shared.set_telemetry_active(active);
}

fn set_dashboard_visible(app: &AppHandle, visible: bool) {
    DASHBOARD_VISIBLE.store(visible, Ordering::SeqCst);
    if !visible {
        SANDBOX_TELEMETRY_DEMAND.store(false, Ordering::SeqCst);
    }
    sync_telemetry_gate(app);
}

fn reset_applied_surface(slot: &OnceLock<Mutex<Option<(String, String)>>>) {
    *slot
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|p| p.into_inner()) = None;
}

fn sync_shared_hud_visuals(shared: &SharedState, theme: &str, accent: &str, perf_mode: &str) -> String {
    let hw = detect_hardware_profile();
    let effective = resolve_effective_performance_mode(perf_mode, &hw).to_string();
    shared.set_hud_visual_prefs(
        effective == "lite",
        theme == "light",
        accent_name_to_id(accent),
    );
    effective
}

pub struct AppManagedState {
    pub shared: Arc<SharedState>,
    pub store: Mutex<PersistentStore>,
    pub pending_ai_capture: Mutex<CapturedSelection>,
    pub auto_start_cache: Mutex<AutoStartStatus>,
    pub api_key_cache: Mutex<HashMap<String, bool>>,
    pub updater: UpdaterState,
    pub single_instance: Mutex<Option<SingleInstanceGuard>>,
    pub service: Mutex<Option<PlatformService>>,
}

/// Cleanly stops keyboard hooks, HUD, System Tray, and releases the single-instance mutex
/// ONLY AFTER Ed25519 signature verification passes (right before installer/portable handoff or relaunch).
pub fn prepare_for_installer_exit(app: &AppHandle) {
    QUIT_REQUESTED.store(true, Ordering::SeqCst);
    if let Some(st) = app.try_state::<AppManagedState>() {
        if let Some(mut svc) = st
            .service
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take()
        {
            svc.shutdown();
        }
        let _ = st
            .single_instance
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take();
    }
}

/// Restores the IME daemon (`PlatformService` + `SingleInstanceGuard`) if `update.install()` or
/// Portable handoff failed (e.g., user declined UAC prompt on MSI/NSIS) so MinKey never bricks!
pub fn recover_after_failed_install(app: &AppHandle) {
    QUIT_REQUESTED.store(false, Ordering::SeqCst);
    if let Some(st) = app.try_state::<AppManagedState>() {
        {
            let mut si = st
                .single_instance
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            if si.is_none() {
                *si = SingleInstanceGuard::try_acquire_with_signal(false, false);
            }
        }
        {
            let mut svc_slot = st.service.lock().unwrap_or_else(|p| p.into_inner());
            if svc_slot.is_none() {
                *svc_slot = Some(PlatformService::start(Arc::clone(&st.shared), true));
            }
        }
    }
}

fn lock_store(managed: &AppManagedState) -> MutexGuard<'_, PersistentStore> {
    managed
        .store
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn cached_has_api_key(managed: &AppManagedState, provider: &str) -> bool {
    if !matches!(provider, "gemini" | "openai" | "ollama") {
        return false;
    }
    let mut cache = managed
        .api_key_cache
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    if let Some(&val) = cache.get(provider) {
        return val;
    }
    let present = has_api_key(provider);
    cache.insert(provider.to_string(), present);
    present
}

fn set_cached_api_key(managed: &AppManagedState, provider: &str, present: bool) {
    let mut cache = managed
        .api_key_cache
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    cache.insert(provider.trim().to_ascii_lowercase(), present);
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
    pub ui_accent: String,
    pub performance_mode: String,
    pub effective_performance_mode: String,
    pub hardware_profile: HardwareProfile,
    pub is_admin: bool,
    pub is_portable: bool,
    pub can_use_elevated_auto_start: bool,
    pub auto_start_enabled: bool,
    pub auto_start_elevated: bool,
    pub auto_start_minimized: bool,
    pub auto_start_duplicate_run: bool,
    pub auto_start_needs_sync: bool,
    pub auto_start_task_access_denied: bool,
    pub start_minimized_to_tray: bool,
    pub auto_elevate_admin: bool,
    pub auto_check_updates: bool,
    pub pending_update: Option<UpdateInfo>,
    pub open_update_modal_requested: bool,
    pub engine: EngineConfig,
    pub platform: PlatformSettings,
    pub snippets: Vec<SnippetEntry>,
    pub ai: AiAssistantConfig,
    pub recent_apps: Vec<ForegroundAppInfo>,
    pub app_icons: HashMap<String, String>,
    pub last_latency_us: u64,
    #[serde(default)]
    pub hook_reinstall_count: u64,
    #[serde(default)]
    pub stuck_mod_recoveries: u64,
    #[serde(default)]
    pub bypass_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SandboxInspection {
    pub rendered: String,
    pub last_word_breakdown: Option<SyllableBreakdown>,
}

fn is_self_exe_name(exe: &str) -> bool {
    let lower = exe.to_ascii_lowercase();
    matches!(lower.as_str(), "minkey-app.exe" | "minkey.exe")
        || (lower.starts_with("minkey_") && lower.ends_with("_portable.exe"))
}

fn build_snapshot(managed: &AppManagedState, consume_open_modal: bool) -> AppSnapshot {
    let (
        active_profile_id,
        profiles,
        eco_ram_mode,
        ui_theme,
        ui_accent,
        performance_mode,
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
            store.ui_accent.clone(),
            store.performance_mode.clone(),
            store.start_minimized_to_tray,
            store.auto_elevate_admin,
            store.auto_check_updates,
            store.active_profile().ai.clone(),
        )
    };
    let hardware_profile = detect_hardware_profile();
    let effective_performance_mode =
        resolve_effective_performance_mode(&performance_mode, &hardware_profile).to_string();

    let auto_start_status = managed
        .auto_start_cache
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();

    ai.has_api_key = cached_has_api_key(managed, &ai.provider);

    let recent_apps: Vec<ForegroundAppInfo> = managed
        .shared
        .recent_apps()
        .into_iter()
        .filter(|a| a.pid != std::process::id() && !is_self_exe_name(&a.exe_name))
        .collect();

    // Icons are fetched lazily on demand via `get_app_icons` when the user opens `PerAppPage`
    // so `build_snapshot` stays <0.2ms with zero disk I/O (`SHGetFileInfoW`) on startup/resume!
    let app_icons = HashMap::new();

    let open_update_modal_requested = if consume_open_modal {
        managed.updater.take_open_modal_request()
    } else {
        false
    };

    let can_elevate_autostart = cached_can_use_elevated_auto_start();
    let desired_elevated = auto_elevate_admin && can_elevate_autostart;
    let auto_start_needs_sync =
        auto_start_status.needs_sync(desired_elevated, start_minimized_to_tray);

    AppSnapshot {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        active_profile_id,
        profiles,
        eco_ram_mode,
        ui_theme,
        ui_accent,
        performance_mode,
        effective_performance_mode,
        hardware_profile,
        is_admin: cached_is_admin(),
        is_portable: is_portable_runtime(),
        can_use_elevated_auto_start: can_elevate_autostart,
        auto_start_enabled: auto_start_status.enabled,
        auto_start_elevated: auto_start_status.elevated_task,
        auto_start_minimized: auto_start_status.start_minimized,
        auto_start_duplicate_run: auto_start_status.has_duplicate_run_entry,
        auto_start_needs_sync,
        auto_start_task_access_denied: auto_start_status.elevated_task_access_denied,
        start_minimized_to_tray,
        auto_elevate_admin,
        auto_check_updates,
        pending_update: managed.updater.current_info(),
        open_update_modal_requested,
        engine: managed.shared.engine_config(),
        platform: managed.shared.platform_settings(),
        snippets: managed.shared.snippets(),
        ai,
        recent_apps,
        app_icons,
        last_latency_us: managed.shared.last_latency_us(),
        hook_reinstall_count: managed.shared.hook_reinstall_count(),
        stuck_mod_recoveries: managed.shared.stuck_mod_recoveries(),
        bypass_reason: managed.shared.bypass_reason(),
    }
}

#[tauri::command]
fn get_app_snapshot(state: State<'_, AppManagedState>) -> AppSnapshot {
    build_snapshot(&state, true)
}

#[tauri::command]
async fn get_app_icons(apps: Vec<(String, String)>) -> HashMap<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut out = HashMap::new();
        for (exe_name, exe_path) in apps {
            if !exe_name.is_empty()
                && !exe_path.is_empty()
                && let Some(data_url) = get_app_icon_data_url(&exe_path)
            {
                out.insert(exe_name, data_url);
            }
        }
        out
    })
    .await
    .unwrap_or_default()
}

#[tauri::command]
fn dashboard_ready(app: AppHandle) {
    reveal_dashboard_window(&app);
}

#[tauri::command]
fn reinstall_keyboard_hook(state: State<'_, AppManagedState>) -> AppSnapshot {
    if let Some(svc) = state
        .service
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .as_ref()
    {
        svc.reinstall_hook();
    }
    build_snapshot(&state, false)
}

#[tauri::command]
fn set_vietnamese_enabled(enabled: bool, state: State<'_, AppManagedState>) -> AppSnapshot {
    {
        let mut store = lock_store(&state);
        store.active_profile_mut().engine.vietnamese_enabled = enabled;
        if let Err(err) = store.save() {
            eprintln!("[MinKey] save error in set_vietnamese_enabled: {err}");
        }
    }
    state.shared.set_vietnamese_mode(enabled);
    build_snapshot(&state, false)
}

#[tauri::command]
fn update_engine_config(config: EngineConfig, state: State<'_, AppManagedState>) -> AppSnapshot {
    {
        let mut store = lock_store(&state);
        store.active_profile_mut().engine = config.clone();
        if let Err(err) = store.save() {
            eprintln!("[MinKey] save error in update_engine_config: {err}");
        }
    }
    state.shared.update_engine_config(config);
    build_snapshot(&state, false)
}

#[tauri::command]
fn update_platform_settings(
    settings: PlatformSettings,
    state: State<'_, AppManagedState>,
) -> AppSnapshot {
    {
        let mut store = lock_store(&state);
        store.active_profile_mut().platform = settings.clone();
        if let Err(err) = store.save() {
            eprintln!("[MinKey] save error in update_platform_settings: {err}");
        }
    }
    state.shared.update_platform_settings(settings);
    build_snapshot(&state, false)
}

#[tauri::command]
fn update_ai_settings(
    ai: AiAssistantConfig,
    state: State<'_, AppManagedState>,
) -> Result<AppSnapshot, String> {
    if matches!(ai.provider.as_str(), "openai" | "ollama") && !ai.endpoint_url.trim().is_empty() {
        validate_ai_endpoint_url(&ai.endpoint_url, true).map_err(|e| e.to_string())?;
    }
    let enabled = ai.enabled;
    {
        let mut store = lock_store(&state);
        store.active_profile_mut().ai = ai;
        store.save()?;
    }
    state.shared.set_ai_hotkey_enabled(enabled);
    Ok(build_snapshot(&state, false))
}

#[tauri::command]
fn set_live_telemetry_demand(app: AppHandle, active: bool) {
    SANDBOX_TELEMETRY_DEMAND.store(active, Ordering::SeqCst);
    sync_telemetry_gate(&app);
}

#[tauri::command]
fn set_app_preferences(
    app: AppHandle,
    eco_ram_mode: bool,
    ui_theme: String,
    ui_accent: Option<String>,
    performance_mode: Option<String>,
    state: State<'_, AppManagedState>,
) -> AppSnapshot {
    let normalized_theme = normalize_ui_theme(&ui_theme);
    let (normalized_accent, normalized_perf) = {
        let mut store = lock_store(&state);
        let next_accent = ui_accent
            .as_deref()
            .map(normalize_ui_accent)
            .unwrap_or_else(|| normalize_ui_accent(&store.ui_accent));
        let next_perf = performance_mode
            .as_deref()
            .map(normalize_performance_mode)
            .unwrap_or_else(|| normalize_performance_mode(&store.performance_mode));
        store.eco_ram_mode = eco_ram_mode;
        store.ui_theme = normalized_theme.clone();
        store.ui_accent = next_accent.clone();
        store.performance_mode = next_perf.clone();
        if let Err(err) = store.save() {
            eprintln!("[MinKey] save error in set_app_preferences: {err}");
        }
        (next_accent, next_perf)
    };

    let effective_perf = sync_shared_hud_visuals(
        &state.shared,
        &normalized_theme,
        &normalized_accent,
        &normalized_perf,
    );
    sync_telemetry_gate(&app);

    if let Some(win) = app.get_webview_window("dashboard") {
        apply_window_surface_if_needed(
            &win,
            &normalized_theme,
            &effective_perf,
            &DASHBOARD_APPLIED_SURFACE,
        );
    }
    if let Some(win) = app.get_webview_window("ai-bar") {
        apply_window_surface_if_needed(
            &win,
            &normalized_theme,
            &effective_perf,
            &AI_BAR_APPLIED_SURFACE,
        );
    }
    let payload = AppearancePayload {
        ui_theme: normalized_theme.clone(),
        ui_accent: normalized_accent,
        performance_mode: normalized_perf,
        effective_performance_mode: effective_perf,
    };
    let _ = app.emit("minkey://appearance-changed", &payload);
    let _ = app.emit("minkey://theme-changed", &normalized_theme);
    build_snapshot(&state, false)
}

#[tauri::command]
fn read_system_clipboard() -> String {
    read_clipboard_text().unwrap_or_default()
}

#[tauri::command]
fn upsert_snippet(entry: SnippetEntry, state: State<'_, AppManagedState>) -> AppSnapshot {
    let updated = {
        let mut store = lock_store(&state);
        let mut store_snippets = SnippetStore::new();
        store_snippets.set_entries(store.active_profile().snippets.clone());
        store_snippets.upsert(entry);
        let entries = store_snippets.entries().to_vec();
        store.active_profile_mut().snippets = entries.clone();
        if let Err(err) = store.save() {
            eprintln!("[MinKey] save error in upsert_snippet: {err}");
        }
        entries
    };
    state.shared.set_snippets(updated);
    build_snapshot(&state, false)
}

#[tauri::command]
fn delete_snippet(trigger: String, state: State<'_, AppManagedState>) -> AppSnapshot {
    let updated = {
        let mut store = lock_store(&state);
        let mut store_snippets = SnippetStore::new();
        store_snippets.set_entries(store.active_profile().snippets.clone());
        store_snippets.remove(&trigger);
        let entries = store_snippets.entries().to_vec();
        store.active_profile_mut().snippets = entries.clone();
        if let Err(err) = store.save() {
            eprintln!("[MinKey] save error in delete_snippet: {err}");
        }
        entries
    };
    state.shared.set_snippets(updated);
    build_snapshot(&state, false)
}

#[tauri::command]
fn import_unikey_macros(
    content: String,
    state: State<'_, AppManagedState>,
) -> Result<(usize, AppSnapshot), String> {
    let (imported_count, updated) = {
        let mut store = lock_store(&state);
        let mut store_snippets = SnippetStore::new();
        store_snippets.set_entries(store.active_profile().snippets.clone());
        let count = store_snippets.import_unikey_format(&content);
        let entries = store_snippets.entries().to_vec();
        store.active_profile_mut().snippets = entries.clone();
        store.save()?;
        (count, entries)
    };
    state.shared.set_snippets(updated);
    Ok((imported_count, build_snapshot(&state, false)))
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
            if let Err(err) = store.save() {
                eprintln!("[MinKey] save error in switch_profile: {err}");
            }
            Some(profile)
        } else {
            None
        }
    };
    if let Some(profile) = switched {
        state.shared.update_engine_config(profile.engine);
        state.shared.update_platform_settings(profile.platform);
        state.shared.set_snippets(profile.snippets);
        state.shared.set_ai_hotkey_enabled(profile.ai.enabled);
    }
    build_snapshot(&state, false)
}

#[tauri::command]
fn create_profile(name: String, state: State<'_, AppManagedState>) -> Result<AppSnapshot, String> {
    let trimmed: String = name.trim().chars().take(MAX_PROFILE_NAME_CHARS).collect();
    if trimmed.is_empty() {
        return Err("Tên hồ sơ không được để trống.".to_string());
    }
    {
        let mut store = lock_store(&state);
        if store.profiles.len() >= MAX_PROFILES {
            return Err(format!("Đã đạt giới hạn tối đa {MAX_PROFILES} hồ sơ."));
        }
        let seq = PROFILE_ID_SEQ.fetch_add(1, Ordering::Relaxed);
        let id = format!("profile_{}_{}", chrono::Local::now().timestamp_millis(), seq);
        let current = store.active_profile().clone();
        let new_profile = UserProfile {
            id: id.clone(),
            name: trimmed,
            engine: current.engine.clone(),
            platform: current.platform.clone(),
            snippets: current.snippets.clone(),
            ai: current.ai.clone(),
        };
        store.profiles.push(new_profile);
        store.active_profile_id = id;
        store.save()?;
    }
    Ok(build_snapshot(&state, false))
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
            if let Err(err) = store.save() {
                eprintln!("[MinKey] save error in delete_profile: {err}");
            }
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
    build_snapshot(&state, false)
}

#[tauri::command]
fn export_backup_json(state: State<'_, AppManagedState>) -> Result<String, String> {
    let store = lock_store(&state);
    serde_json::to_string_pretty(&*store).map_err(|e| e.to_string())
}

#[tauri::command]
fn import_backup_json(
    app: AppHandle,
    json_content: String,
    state: State<'_, AppManagedState>,
) -> Result<AppSnapshot, String> {
    let mut parsed: PersistentStore =
        serde_json::from_str(&json_content).map_err(|e| format!("JSON không hợp lệ: {e}"))?;
    if parsed.profiles.is_empty() {
        return Err("File cấu hình không chứa hồ sơ nào.".to_string());
    }
    parsed.profiles.truncate(MAX_PROFILES);

    // Security & integrity sanitization on imported backups:
    // 1. Strip custom `endpoint_url` on `openai` profiles to prevent silent OpenAI API Key exfiltration
    //    when importing a community-shared JSON backup!
    // 2. Validate any `ollama` endpoint URL (must be https:// or loopback http://).
    // 3. Sanitize profile IDs, names, and theme value.
    let mut seen_ids = std::collections::HashSet::new();
    for (idx, profile) in parsed.profiles.iter_mut().enumerate() {
        profile.name = profile
            .name
            .trim()
            .chars()
            .take(MAX_PROFILE_NAME_CHARS)
            .collect();
        if profile.name.is_empty() {
            profile.name = format!("Hồ sơ {}", idx + 1);
        }
        if profile.id.trim().is_empty() || !seen_ids.insert(profile.id.clone()) {
            profile.id = format!("imported_profile_{}", idx + 1);
            seen_ids.insert(profile.id.clone());
        }
        if profile.ai.provider.eq_ignore_ascii_case("openai")
            || (!profile.ai.endpoint_url.trim().is_empty()
                && validate_ai_endpoint_url(&profile.ai.endpoint_url, true).is_err())
        {
            profile.ai.endpoint_url.clear();
        }
    }

    parsed.ui_theme = normalize_ui_theme(&parsed.ui_theme);
    parsed.ui_accent = normalize_ui_accent(&parsed.ui_accent);
    parsed.performance_mode = normalize_performance_mode(&parsed.performance_mode);

    if !parsed
        .profiles
        .iter()
        .any(|p| p.id == parsed.active_profile_id)
    {
        parsed.active_profile_id = parsed.profiles[0].id.clone();
    }

    let (active, imported_theme, imported_accent, imported_perf) = {
        let mut store = lock_store(&state);
        // Preserve local OS privilege/auto-start preferences rather than letting an untrusted backup flip them
        parsed.auto_elevate_admin = store.auto_elevate_admin;
        parsed.start_minimized_to_tray = store.start_minimized_to_tray;
        *store = parsed;
        store.save()?;
        (
            store.active_profile().clone(),
            store.ui_theme.clone(),
            store.ui_accent.clone(),
            store.performance_mode.clone(),
        )
    };

    state.shared.update_engine_config(active.engine);
    state.shared.update_platform_settings(active.platform);
    state.shared.set_snippets(active.snippets);
    state.shared.set_ai_hotkey_enabled(active.ai.enabled);

    let effective_perf = sync_shared_hud_visuals(
        &state.shared,
        &imported_theme,
        &imported_accent,
        &imported_perf,
    );
    sync_telemetry_gate(&app);

    if let Some(win) = app.get_webview_window("dashboard") {
        apply_window_surface_if_needed(
            &win,
            &imported_theme,
            &effective_perf,
            &DASHBOARD_APPLIED_SURFACE,
        );
    }
    if let Some(win) = app.get_webview_window("ai-bar") {
        apply_window_surface_if_needed(
            &win,
            &imported_theme,
            &effective_perf,
            &AI_BAR_APPLIED_SURFACE,
        );
    }
    let payload = AppearancePayload {
        ui_theme: imported_theme.clone(),
        ui_accent: imported_accent,
        performance_mode: imported_perf,
        effective_performance_mode: effective_perf,
    };
    let _ = app.emit("minkey://appearance-changed", &payload);
    let _ = app.emit("minkey://theme-changed", &imported_theme);

    Ok(build_snapshot(&state, false))
}

#[tauri::command]
fn close_dashboard_window(app: AppHandle, state: State<'_, AppManagedState>) {
    let eco = lock_store(&state).eco_ram_mode;
    set_dashboard_visible(&app, false);
    if let Some(win) = app.get_webview_window("dashboard") {
        if eco {
            DASHBOARD_READY.store(false, Ordering::SeqCst);
            reset_applied_surface(&DASHBOARD_APPLIED_SURFACE);
            let _ = win.destroy();
        } else {
            let _ = win.hide();
            suspend_webview2(&win);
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
        // Only try elevated Task Scheduler if binary is in an Admin-protected directory (Program Files)
        let effective_elevate = store.auto_elevate_admin && can_use_elevated_auto_start();
        (effective_elevate, store.start_minimized_to_tray)
    };

    let status = tauri::async_runtime::spawn_blocking(move || {
        set_auto_start_configured(enabled, auto_elevate, start_minimized)
    })
    .await
    .map_err(|e| format!("Lỗi tác vụ cấu hình khởi động: {e}"))??;

    if status.enabled {
        disable_windows_restart_manager();
    }

    *state
        .auto_start_cache
        .lock()
        .unwrap_or_else(|p| p.into_inner()) = status;

    Ok(build_snapshot(&state, false))
}

#[tauri::command]
async fn set_startup_preferences(
    start_minimized_to_tray: bool,
    auto_elevate_admin: bool,
    state: State<'_, AppManagedState>,
) -> Result<AppSnapshot, String> {
    let prev_auto_elevate = lock_store(&state).auto_elevate_admin;
    let effective_elevate = auto_elevate_admin && can_use_elevated_auto_start();

    // Query LIVE OS auto-start status (not stale boot-time cache!)
    let live_status = tauri::async_runtime::spawn_blocking(query_auto_start_status)
        .await
        .map_err(|e| format!("Lỗi kiểm tra trạng thái tự khởi động: {e}"))?;

    if live_status.enabled {
        // When a Standard User on `User Run` toggles only "Chạy ẩn dưới khay hệ thống",
        // update `HKCU\...\Run` immediately with zero UAC friction instead of blocking on Admin Task upgrade!
        let only_toggled_minimized_on_user_run = !cached_is_admin()
            && !live_status.elevated_task
            && auto_elevate_admin == prev_auto_elevate;

        let sync_res = tauri::async_runtime::spawn_blocking(move || {
            if only_toggled_minimized_on_user_run {
                update_run_registry_minimized_only(start_minimized_to_tray)
            } else {
                match set_auto_start_configured(true, effective_elevate, start_minimized_to_tray) {
                    Ok(st) => Ok(st),
                    Err(err) => {
                        if !live_status.elevated_task {
                            let _ = update_run_registry_minimized_only(start_minimized_to_tray);
                        }
                        Err(err)
                    }
                }
            }
        })
        .await
        .map_err(|e| format!("Lỗi đồng bộ cấu hình tự khởi động: {e}"))?;

        match sync_res {
            Ok(updated_status) => {
                if updated_status.enabled {
                    disable_windows_restart_manager();
                }
                *state
                    .auto_start_cache
                    .lock()
                    .unwrap_or_else(|p| p.into_inner()) = updated_status;
            }
            Err(err) => {
                let actual = tauri::async_runtime::spawn_blocking(query_auto_start_status)
                    .await
                    .unwrap_or(live_status);
                *state
                    .auto_start_cache
                    .lock()
                    .unwrap_or_else(|p| p.into_inner()) = actual;
                return Err(err);
            }
        }
    } else {
        *state
            .auto_start_cache
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = live_status;
    }

    {
        let mut store = lock_store(&state);
        store.start_minimized_to_tray = start_minimized_to_tray;
        store.auto_elevate_admin = auto_elevate_admin;
        store.save()?;
    }

    Ok(build_snapshot(&state, false))
}

#[tauri::command]
async fn refresh_auto_start_status(state: State<'_, AppManagedState>) -> Result<AppSnapshot, String> {
    let (desired_elevated, desired_minimized) = {
        let store = lock_store(&state);
        (
            store.auto_elevate_admin && can_use_elevated_auto_start(),
            store.start_minimized_to_tray,
        )
    };
    let status = tauri::async_runtime::spawn_blocking(move || {
        reconcile_auto_start_silent(desired_elevated, desired_minimized)
    })
    .await
    .map_err(|e| format!("Lỗi kiểm tra trạng thái tự khởi động: {e}"))?;

    if status.enabled {
        disable_windows_restart_manager();
    }
    *state
        .auto_start_cache
        .lock()
        .unwrap_or_else(|p| p.into_inner()) = status;

    Ok(build_snapshot(&state, false))
}

#[tauri::command]
async fn sync_auto_start(state: State<'_, AppManagedState>) -> Result<AppSnapshot, String> {
    let (effective_elevate, start_minimized) = {
        let store = lock_store(&state);
        (
            store.auto_elevate_admin && can_use_elevated_auto_start(),
            store.start_minimized_to_tray,
        )
    };

    let status = tauri::async_runtime::spawn_blocking(move || {
        set_auto_start_configured(true, effective_elevate, start_minimized)
    })
    .await
    .map_err(|e| format!("Lỗi đồng bộ cấu hình tự khởi động: {e}"))??;

    if status.enabled {
        disable_windows_restart_manager();
    }
    *state
        .auto_start_cache
        .lock()
        .unwrap_or_else(|p| p.into_inner()) = status;

    {
        let store = lock_store(&state);
        let _ = store.save();
    }

    Ok(build_snapshot(&state, false))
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
        if let Err(err) = store.save() {
            eprintln!("[MinKey] save error in skip_update_version: {err}");
        }
    }
    state.updater.clear_pending();
    // Remove the stale "Cập nhật lên MinKey v..." item from the native Windows System Tray menu!
    state.shared.emit(PlatformEvent::UpdateNotificationCleared);
    build_snapshot(&state, false)
}

#[tauri::command]
fn set_auto_check_updates(enabled: bool, state: State<'_, AppManagedState>) -> AppSnapshot {
    {
        let mut store = lock_store(&state);
        store.auto_check_updates = enabled;
        if let Err(err) = store.save() {
            eprintln!("[MinKey] save error in set_auto_check_updates: {err}");
        }
    }
    build_snapshot(&state, false)
}

#[tauri::command]
fn open_releases_page() -> Result<(), String> {
    open_url_unelevated(GITHUB_RELEASES_URL)
}

#[tauri::command]
fn relaunch_admin(app: AppHandle) -> Result<(), String> {
    request_relaunch_as_admin()?;
    // Release SingleInstanceGuard, hook, HUD, and Tray cleanly BEFORE exiting so the elevated child acquires immediately!
    prepare_for_installer_exit(&app);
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
        hud_point: Some(pt),
    });
}

fn current_ai_runtime_config(state: &AppManagedState) -> AiRuntimeConfig {
    let ai = lock_store(state).active_profile().ai.clone();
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
    set_cached_api_key(&state, &provider, !api_key.trim().is_empty());
    Ok(build_snapshot(&state, false))
}

#[tauri::command]
fn delete_ai_api_key(
    provider: String,
    state: State<'_, AppManagedState>,
) -> Result<AppSnapshot, String> {
    delete_api_key(&provider).map_err(|e| e.to_string())?;
    set_cached_api_key(&state, &provider, false);
    Ok(build_snapshot(&state, false))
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
    let _ = write_clipboard_text(&prompt);
    let url_str = build_web_companion_url(&provider, &prompt);
    let title = if provider == "chatgpt_web" {
        "MinKey AI Companion — ChatGPT"
    } else {
        "MinKey AI Companion — Google Gemini (Nhấn Ctrl+V để dán prompt)"
    };
    let title = title.to_string();
    let prompt_out = prompt.clone();
    let force_navigate = provider == "chatgpt_web";
    tauri::async_runtime::spawn_blocking(move || {
        open_or_navigate_web_companion(&app, &url_str, &title, force_navigate)
    })
    .await
    .map_err(|e| format!("Lỗi tác vụ mở Web AI Companion: {e}"))??;
    Ok(prompt_out)
}

#[tauri::command]
fn apply_clipboard_to_target(
    app: AppHandle,
    state: State<'_, AppManagedState>,
) -> Result<(), String> {
    let text = read_clipboard_text()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| {
            "Clipboard hiện đang trống. Hãy sao chép câu trả lời từ Gemini/ChatGPT trước nhé!"
                .to_string()
        })?;

    let target_hwnd = state
        .pending_ai_capture
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .target_hwnd;

    if let Some(win) = app.get_webview_window("ai-bar") {
        let _ = win.hide();
        suspend_webview2(&win);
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
    let _guard = WEB_AI_LOCK
        .get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|p| p.into_inner());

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
        .unwrap_or_else(|p| p.into_inner())
        .clone()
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
    *state
        .pending_ai_capture
        .lock()
        .unwrap_or_else(|p| p.into_inner()) = capture.clone();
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
        .unwrap_or_else(|p| p.into_inner())
        .target_hwnd;

    if let Some(win) = app.get_webview_window("ai-bar") {
        let _ = win.hide();
        suspend_webview2(&win);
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
        .unwrap_or_else(|p| p.into_inner())
        .target_hwnd;

    if let Some(win) = app.get_webview_window("ai-bar") {
        let _ = win.hide();
        suspend_webview2(&win);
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

fn current_appearance_payload(app: &AppHandle) -> AppearancePayload {
    let hw = detect_hardware_profile();
    let (ui_theme, ui_accent, performance_mode) = app
        .try_state::<AppManagedState>()
        .map(|s| {
            let store = lock_store(&s);
            (
                store.ui_theme.clone(),
                store.ui_accent.clone(),
                store.performance_mode.clone(),
            )
        })
        .unwrap_or_else(|| {
            (
                "dark".to_string(),
                "sapphire".to_string(),
                "auto".to_string(),
            )
        });
    let effective_performance_mode =
        resolve_effective_performance_mode(&performance_mode, &hw).to_string();
    AppearancePayload {
        ui_theme,
        ui_accent,
        performance_mode,
        effective_performance_mode,
    }
}

fn build_appearance_bootstrap_script(app: &AppHandle) -> String {
    let appearance = current_appearance_payload(app);
    match serde_json::to_string(&appearance) {
        Ok(json) => {
            let safe = json
                .replace('<', "\\u003c")
                .replace('\u{2028}', "\\u2028")
                .replace('\u{2029}', "\\u2029");
            format!("window.__MINKEY_APPEARANCE__ = {safe};")
        }
        Err(_) => String::new(),
    }
}

pub fn show_or_create_ai_bar(app: &AppHandle, capture: &CapturedSelection) {
    let appearance = current_appearance_payload(app);
    let is_lite = appearance.effective_performance_mode == "lite";
    if let Some(win) = app.get_webview_window("ai-bar") {
        resume_webview2(&win, is_lite);
        position_ai_bar_near_anchor(&win, capture.anchor_point);
        apply_window_surface_if_needed(
            &win,
            &appearance.ui_theme,
            &appearance.effective_performance_mode,
            &AI_BAR_APPLIED_SURFACE,
        );
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
        let _ = app.emit("minkey://appearance-changed", &appearance);
        let _ = app.emit("minkey://theme-changed", &appearance.ui_theme);
        let _ = app.emit("minkey://ai-session", capture);
        return;
    }

    let bg_color = window_bg_color(&appearance.ui_theme, is_lite);
    let bootstrap = build_appearance_bootstrap_script(app);
    let mut builder = WebviewWindowBuilder::new(app, "ai-bar", WebviewUrl::App("index.html".into()))
        .title("MinKey AI Inline Assistant")
        .inner_size(620.0, 468.0)
        .background_color(bg_color)
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .shadow(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false);
    if !bootstrap.is_empty() {
        builder = builder.initialization_script(&bootstrap);
    }

    if let Ok(win) = builder.build() {
        reset_applied_surface(&AI_BAR_APPLIED_SURFACE);
        position_ai_bar_near_anchor(&win, capture.anchor_point);
        apply_window_surface_if_needed(
            &win,
            &appearance.ui_theme,
            &appearance.effective_performance_mode,
            &AI_BAR_APPLIED_SURFACE,
        );
        let _ = win.show();
        let _ = win.set_focus();
        let _ = app.emit("minkey://appearance-changed", &appearance);
        let _ = app.emit("minkey://theme-changed", &appearance.ui_theme);
        let _ = app.emit("minkey://ai-session", capture);
    }
}

#[tauri::command]
fn quit_application(app: AppHandle) {
    prepare_for_installer_exit(&app);
    app.exit(0);
}

#[cfg(target_os = "windows")]
fn suspend_webview2(win: &WebviewWindow) {
    let _ = win.with_webview(|webview| unsafe {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, ICoreWebView2_3, ICoreWebView2_19,
        };
        use webview2_com::TrySuspendCompletedHandler;
        use windows_core::Interface;

        let controller = webview.controller();
        let _ = controller.SetIsVisible(false);
        if let Ok(core) = controller.CoreWebView2() {
            if let Ok(wv19) = core.cast::<ICoreWebView2_19>() {
                let _ = wv19.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW);
            }
            if let Ok(wv3) = core.cast::<ICoreWebView2_3>() {
                let handler =
                    TrySuspendCompletedHandler::create(Box::new(|_res, _is_suspended| Ok(())));
                let _ = wv3.TrySuspend(&handler);
            }
        }
    });
}

#[cfg(not(target_os = "windows"))]
fn suspend_webview2(_win: &WebviewWindow) {}

#[cfg(target_os = "windows")]
fn set_webview2_memory_target(win: &WebviewWindow, low: bool) {
    let _ = win.with_webview(move |webview| unsafe {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL, ICoreWebView2_19,
        };
        use windows_core::Interface;

        if let Ok(core) = webview.controller().CoreWebView2()
            && let Ok(wv19) = core.cast::<ICoreWebView2_19>()
        {
            let level = if low {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
            } else {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
            };
            let _ = wv19.SetMemoryUsageTargetLevel(level);
        }
    });
}

#[cfg(not(target_os = "windows"))]
fn set_webview2_memory_target(_win: &WebviewWindow, _low: bool) {}

#[cfg(target_os = "windows")]
fn resume_webview2(win: &WebviewWindow, low_memory_mode: bool) {
    let _ = win.with_webview(move |webview| unsafe {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL, ICoreWebView2_3, ICoreWebView2_19,
        };
        use windows_core::Interface;

        let controller = webview.controller();
        let _ = controller.SetIsVisible(true);
        if let Ok(core) = controller.CoreWebView2() {
            if let Ok(wv3) = core.cast::<ICoreWebView2_3>() {
                let _ = wv3.Resume();
            }
            if let Ok(wv19) = core.cast::<ICoreWebView2_19>() {
                let level = if low_memory_mode {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                } else {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                };
                let _ = wv19.SetMemoryUsageTargetLevel(level);
            }
        }
    });
}

#[cfg(not(target_os = "windows"))]
fn resume_webview2(_win: &WebviewWindow, _low_memory_mode: bool) {}

fn window_bg_color(theme: &str, is_lite: bool) -> tauri::window::Color {
    let alpha = if is_lite { 255 } else { 0 };
    if theme == "light" {
        tauri::window::Color(244, 246, 249, alpha)
    } else {
        tauri::window::Color(14, 17, 23, alpha)
    }
}

fn apply_window_surface(win: &WebviewWindow, theme: &str, effective_perf: &str) {
    let is_lite = effective_perf == "lite";
    let _ = win.set_background_color(Some(window_bg_color(theme, is_lite)));
    set_webview2_memory_target(win, is_lite);

    #[cfg(target_os = "windows")]
    {
        let is_light = theme == "light";
        if is_lite {
            // Low-spec mode: completely disable DWM live backdrop blur for 60fps drag/resize!
            let _ = window_vibrancy::clear_acrylic(win);
            let _ = window_vibrancy::clear_mica(win);
        } else {
            // Quality mode: prefer native Windows 11 Mica (far lighter & cleaner than Acrylic), fallback to subtle Acrylic.
            let hw = detect_hardware_profile();
            let mica_ok = hw.supports_mica
                && window_vibrancy::apply_mica(win, Some(!is_light)).is_ok();
            if !mica_ok {
                let tint = if is_light {
                    Some((244, 246, 249, 224))
                } else {
                    Some((14, 17, 23, 212))
                };
                if window_vibrancy::apply_acrylic(win, tint).is_err() {
                    let _ = window_vibrancy::apply_mica(win, Some(!is_light));
                }
            }
        }
    }
}

/// Applies Windows DWM surface (Mica/Acrylic vs Solid Opaque Lite) ONLY on initial creation or when
/// theme / effective performance mode actually changes.
fn apply_window_surface_if_needed(
    win: &WebviewWindow,
    theme: &str,
    effective_perf: &str,
    applied_slot: &OnceLock<Mutex<Option<(String, String)>>>,
) {
    let mut guard = applied_slot
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    let key = (theme.to_string(), effective_perf.to_string());
    if guard.as_ref() == Some(&key) {
        return;
    }
    apply_window_surface(win, theme, effective_perf);
    *guard = Some(key);
}

fn reveal_dashboard_window(app: &AppHandle) {
    DASHBOARD_READY.store(true, Ordering::SeqCst);
    set_dashboard_visible(app, true);
    if let Some(win) = app.get_webview_window("dashboard") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

fn build_dashboard_bootstrap_script(app: &AppHandle) -> String {
    let Some(st) = app.try_state::<AppManagedState>() else {
        return String::new();
    };
    let snap = build_snapshot(&st, true);
    match serde_json::to_string(&snap) {
        Ok(json) => {
            let safe = json
                .replace('<', "\\u003c")
                .replace('\u{2028}', "\\u2028")
                .replace('\u{2029}', "\\u2029");
            format!("window.__MINKEY_BOOTSTRAP__ = {safe};")
        }
        Err(_) => String::new(),
    }
}

pub fn open_or_focus_dashboard(app: &AppHandle) {
    let appearance = current_appearance_payload(app);
    let is_lite = appearance.effective_performance_mode == "lite";
    if let Some(win) = app.get_webview_window("dashboard") {
        // If the window is still cold-booting, let `dashboard_ready` reveal it once painted
        // so we NEVER flash an empty frame on rapid double-clicks!
        if !DASHBOARD_READY.load(Ordering::SeqCst) {
            return;
        }
        resume_webview2(&win, is_lite);
        apply_window_surface_if_needed(
            &win,
            &appearance.ui_theme,
            &appearance.effective_performance_mode,
            &DASHBOARD_APPLIED_SURFACE,
        );
        set_dashboard_visible(app, true);
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
        let _ = app.emit("minkey://dashboard-shown", ());
        return;
    }

    if DASHBOARD_OPENING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }

    DASHBOARD_READY.store(false, Ordering::SeqCst);
    reset_applied_surface(&DASHBOARD_APPLIED_SURFACE);

    let bootstrap_script = build_dashboard_bootstrap_script(app);
    let bg_color = window_bg_color(&appearance.ui_theme, is_lite);

    let mut builder =
        WebviewWindowBuilder::new(app, "dashboard", WebviewUrl::App("index.html".into()))
            .title("MinKey — Next-Gen Vietnamese IME")
            .inner_size(1080.0, 720.0)
            .min_inner_size(900.0, 600.0)
            .background_color(bg_color)
            .decorations(false)
            .transparent(true)
            .shadow(true)
            .center()
            .visible(false);

    if !bootstrap_script.is_empty() {
        builder = builder.initialization_script(&bootstrap_script);
    }

    match builder.build() {
        Ok(win) => {
            apply_window_surface_if_needed(
                &win,
                &appearance.ui_theme,
                &appearance.effective_performance_mode,
                &DASHBOARD_APPLIED_SURFACE,
            );
            DASHBOARD_OPENING.store(false, Ordering::SeqCst);
            // Keep window hidden until React finishes its first painted frame and calls `dashboard_ready`,
            // with a 1500ms safety net so the window can NEVER remain stuck hidden!
            let ah = app.clone();
            thread::spawn(move || {
                thread::sleep(std::time::Duration::from_millis(1500));
                if !DASHBOARD_READY.load(Ordering::SeqCst)
                    && ah.get_webview_window("dashboard").is_some()
                {
                    reveal_dashboard_window(&ah);
                }
            });
        }
        Err(_) => {
            DASHBOARD_OPENING.store(false, Ordering::SeqCst);
        }
    }
}

fn extract_arg_value(args: &[String], flag: &str) -> Option<String> {
    args.windows(2)
        .find(|pair| pair[0] == flag)
        .map(|pair| pair[1].clone())
}

pub fn run() {
    let args: Vec<String> = std::env::args().collect();

    // 0. Elevated self-helper mode (`--apply-autostart-task` / `--remove-autostart-task`):
    // executes Task Scheduler COM registration in-memory inside the elevated binary and exits immediately!
    if let Some(exit_code) = try_handle_autostart_helper_cli(&args) {
        std::process::exit(exit_code);
    }

    let wait_relaunch = args.iter().any(|a| a == "--relaunch");
    let cli_minimized = args.iter().any(|a| a == "--minimized");
    let no_elevate = args.iter().any(|a| a == "--no-elevate");
    let portable_cleanup_old = extract_arg_value(&args, "--portable-cleanup-old");
    let portable_old_pid =
        extract_arg_value(&args, "--portable-old-pid").and_then(|s| s.parse::<u32>().ok());

    // 1. Fast-path single-instance check BEFORE triggering any UAC dialog!
    if !wait_relaunch && SingleInstanceGuard::is_another_instance_running() {
        if !cli_minimized {
            signal_existing_instance_open_dashboard();
        }
        return;
    }

    let store = PersistentStore::load_or_default();

    // 2. Auto-elevate on cold manual launch when `auto_elevate_admin` is enabled and not yet Admin.
    // Skip auto-elevation if running Portable from a user-writable folder (or `--no-elevate`).
    if store.auto_elevate_admin
        && can_use_elevated_auto_start()
        && !cached_is_admin()
        && !no_elevate
    {
        let mut extra: Vec<&str> = Vec::new();
        if cli_minimized {
            extra.push("--minimized");
        }
        if request_relaunch_as_admin_with_args(&extra).is_ok() {
            return;
        }
    }

    let Some(single_instance_guard) =
        SingleInstanceGuard::try_acquire_with_signal(wait_relaunch, !cli_minimized)
    else {
        return;
    };

    // Clean up replaced old Portable `.exe` in the background once we hold SingleInstanceGuard!
    if let Some(old_path) = portable_cleanup_old {
        thread::spawn(move || {
            cleanup_old_portable_exe(&old_path, portable_old_pid);
        });
    }

    let start_hidden = cli_minimized;
    let initial_profile = store.active_profile().clone();
    let desired_elevated = store.auto_elevate_admin && can_use_elevated_auto_start();
    let initial_auto_start =
        reconcile_auto_start_silent(desired_elevated, store.start_minimized_to_tray);
    if initial_auto_start.enabled {
        disable_windows_restart_manager();
    }

    let shared = Arc::new(SharedState::new(
        initial_profile.engine,
        initial_profile.platform,
    ));
    shared.set_snippets(initial_profile.snippets);
    shared.set_ai_hotkey_enabled(initial_profile.ai.enabled);
    sync_shared_hud_visuals(
        &shared,
        &store.ui_theme,
        &store.ui_accent,
        &store.performance_mode,
    );

    let (tx, rx) = mpsc::channel();
    shared.subscribe(tx);

    let service = PlatformService::start(Arc::clone(&shared), true);

    let managed = AppManagedState {
        shared: Arc::clone(&shared),
        store: Mutex::new(store),
        pending_ai_capture: Mutex::new(CapturedSelection::default()),
        auto_start_cache: Mutex::new(initial_auto_start),
        api_key_cache: Mutex::new(HashMap::new()),
        updater: UpdaterState::default(),
        single_instance: Mutex::new(Some(single_instance_guard)),
        service: Mutex::new(Some(service)),
    };

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(managed)
        .setup(move |app| {
            // Lazy Dashboard creation: when `--minimized`, NEVER spawn WebView2 (~100MB RAM saved on logon!)
            // until the user explicitly clicks Tray or Desktop shortcut!
            if !start_hidden {
                open_or_focus_dashboard(app.handle());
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
                                let ah = app_handle.clone();
                                thread::spawn(move || {
                                    open_or_focus_dashboard(&ah);
                                });
                            }
                            PlatformEvent::RequestOpenUpdateDialog => {
                                // Set persistent atomic flag so even a cold-booting Eco-RAM Dashboard
                                // automatically opens UpdateModal via `__MINKEY_BOOTSTRAP__`,
                                // AND emit immediately if Dashboard is already mounted!
                                if let Some(st) = app_handle.try_state::<AppManagedState>() {
                                    st.updater
                                        .pending_open_modal
                                        .store(true, Ordering::SeqCst);
                                }
                                let ah = app_handle.clone();
                                thread::spawn(move || {
                                    let already_ready = DASHBOARD_READY.load(Ordering::SeqCst);
                                    open_or_focus_dashboard(&ah);
                                    if already_ready {
                                        let _ = ah.emit("minkey://open-update-modal", ());
                                    }
                                });
                            }
                            PlatformEvent::RequestReinstallHook => {
                                if let Some(st) = app_handle.try_state::<AppManagedState>()
                                    && let Some(svc) = st
                                        .service
                                        .lock()
                                        .unwrap_or_else(|p| p.into_inner())
                                        .as_ref()
                                {
                                    svc.reinstall_hook();
                                }
                            }
                            PlatformEvent::TrayConfigUpdated { engine, platform } => {
                                if let Some(st) = app_handle.try_state::<AppManagedState>() {
                                    let mut store = lock_store(&st);
                                    let prof = store.active_profile_mut();
                                    prof.engine = engine.clone();
                                    prof.platform = platform.clone();
                                    if let Err(err) = store.save() {
                                        eprintln!("[MinKey] save error in TrayConfigUpdated: {err}");
                                    }
                                }
                                if DASHBOARD_VISIBLE.load(Ordering::Relaxed) {
                                    let _ = app_handle.emit("minkey://platform-event", &ev);
                                }
                            }
                            PlatformEvent::AiAssistantHotkey => {
                                let enabled = app_handle
                                    .try_state::<AppManagedState>()
                                    .map(|s| lock_store(&s).active_profile().ai.enabled)
                                    .unwrap_or(true);
                                if enabled
                                    && AI_CAPTURE_IN_FLIGHT
                                        .compare_exchange(
                                            false,
                                            true,
                                            Ordering::SeqCst,
                                            Ordering::SeqCst,
                                        )
                                        .is_ok()
                                {
                                    let ah = app_handle.clone();
                                    thread::spawn(move || {
                                        let capture = capture_inline_selection();
                                        if let Some(st) = ah.try_state::<AppManagedState>() {
                                            *st.pending_ai_capture
                                                .lock()
                                                .unwrap_or_else(|p| p.into_inner()) =
                                                capture.clone();
                                        }
                                        show_or_create_ai_bar(&ah, &capture);
                                        AI_CAPTURE_IN_FLIGHT.store(false, Ordering::SeqCst);
                                    });
                                }
                            }
                            PlatformEvent::RequestQuit => {
                                prepare_for_installer_exit(&app_handle);
                                app_handle.exit(0);
                                break;
                            }
                            _ => {
                                // Never wake up or spam a hidden/suspended WebView2 renderer with background IPC!
                                // When reopened from Tray, `minkey://dashboard-shown` refreshes the snapshot once (<1ms).
                                if DASHBOARD_VISIBLE.load(Ordering::Relaxed) {
                                    let _ = app_handle.emit("minkey://platform-event", &ev);
                                }
                            }
                        }
                    }
                })
                .expect("failed to spawn minkey-tauri-event-bridge");

            Ok(())
        })
        .on_window_event(|window, event| match (window.label(), event) {
            ("ai-bar", WindowEvent::CloseRequested { api, .. })
                if !QUIT_REQUESTED.load(Ordering::SeqCst) =>
            {
                api.prevent_close();
                let _ = window.hide();
                if let Some(wv) = window.app_handle().get_webview_window("ai-bar") {
                    suspend_webview2(&wv);
                }
            }
            ("ai-bar", WindowEvent::Destroyed) => {
                reset_applied_surface(&AI_BAR_APPLIED_SURFACE);
            }
            ("dashboard", WindowEvent::CloseRequested { api, .. })
                if !QUIT_REQUESTED.load(Ordering::SeqCst) =>
            {
                let app = window.app_handle();
                set_dashboard_visible(app, false);
                let eco = app
                    .try_state::<AppManagedState>()
                    .map(|s| lock_store(&s).eco_ram_mode)
                    .unwrap_or(false);
                if !eco {
                    api.prevent_close();
                    let _ = window.hide();
                    if let Some(wv) = app.get_webview_window("dashboard") {
                        suspend_webview2(&wv);
                    }
                } else {
                    DASHBOARD_READY.store(false, Ordering::SeqCst);
                    reset_applied_surface(&DASHBOARD_APPLIED_SURFACE);
                }
            }
            ("dashboard", WindowEvent::Destroyed) => {
                set_dashboard_visible(window.app_handle(), false);
                DASHBOARD_READY.store(false, Ordering::SeqCst);
                reset_applied_surface(&DASHBOARD_APPLIED_SURFACE);
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            get_app_snapshot,
            get_app_icons,
            dashboard_ready,
            reinstall_keyboard_hook,
            set_vietnamese_enabled,
            update_engine_config,
            update_platform_settings,
            update_ai_settings,
            set_live_telemetry_demand,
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
            refresh_auto_start_status,
            sync_auto_start,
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
            api.prevent_exit();
        }
    });
}
