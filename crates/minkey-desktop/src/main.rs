#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config_store;
mod diagnostics;
mod i18n;
mod icons;
mod theme;
mod updater;
mod views;
mod widgets;

#[cfg(feature = "dev-preview")]
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};
use std::thread;

use minkey_platform_win::{
    PlatformService, SharedState, SingleInstanceGuard, accent_name_to_id,
    can_use_elevated_auto_start, detect_hardware_profile, disable_windows_restart_manager,
    is_running_as_admin, query_windows_apps_use_light_theme, reconcile_auto_start_silent,
    request_relaunch_as_admin_with_args, resolve_effective_performance_mode,
    signal_existing_instance_open_dashboard, try_handle_autostart_helper_cli,
};

use crate::app::{DaemonBootBridge, MinKeyApp, install_runtime_bridge};
use crate::config_store::{PersistentStore, resolve_is_dark_theme};
use crate::theme::AccentId;
use crate::updater::{cleanup_old_portable_exe, cleanup_stale_update_installers};

fn extract_arg_value(args: &[String], flag: &str) -> Option<String> {
    args.windows(2)
        .find(|pair| pair[0] == flag)
        .map(|pair| pair[1].clone())
}

fn main() {
    diagnostics::install_panic_hook();
    let args: Vec<String> = std::env::args().collect();

    // 0. Elevated self-helper mode (`--apply-autostart-task` / `--remove-autostart-task`)
    if let Some(exit_code) = try_handle_autostart_helper_cli(&args) {
        std::process::exit(exit_code);
    }

    // 0b. Headless Ed25519 release signature self-verification CLI (`--verify-update-sig ...`)
    if let Some(exit_code) = updater::try_handle_verify_update_sig_cli(&args) {
        std::process::exit(exit_code);
    }

    let wait_relaunch = args.iter().any(|a| a == "--relaunch");
    let cli_minimized = args.iter().any(|a| a == "--minimized");
    let no_elevate = args.iter().any(|a| a == "--no-elevate");
    let force_lite_cli = args.iter().any(|a| a == "--lite");
    let force_quality_cli = args.iter().any(|a| a == "--quality");
    let portable_cleanup_old = extract_arg_value(&args, "--portable-cleanup-old");
    let portable_old_pid =
        extract_arg_value(&args, "--portable-old-pid").and_then(|s| s.parse::<u32>().ok());
    #[cfg(feature = "dev-preview")]
    let capture_preview_dir = extract_arg_value(&args, "--capture-preview").map(PathBuf::from);
    #[cfg(feature = "dev-preview")]
    let is_preview = capture_preview_dir.is_some();
    #[cfg(not(feature = "dev-preview"))]
    let is_preview = false;

    // 1. Fast-path single-instance check BEFORE triggering any UAC prompt
    if !is_preview && !wait_relaunch && SingleInstanceGuard::is_another_instance_running() {
        if !cli_minimized {
            signal_existing_instance_open_dashboard();
        }
        return;
    }

    let mut store = PersistentStore::load_or_default();
    if force_lite_cli {
        store.performance_mode = "lite".to_string();
    } else if force_quality_cli {
        store.performance_mode = "quality".to_string();
        diagnostics::clear_gpu_fallback_flag();
    }

    // 2. Auto-elevate on cold manual launch when installed in Program Files and `auto_elevate_admin` is enabled
    if !is_preview
        && store.auto_elevate_admin
        && can_use_elevated_auto_start()
        && !is_running_as_admin()
        && !no_elevate
    {
        let mut extra: Vec<&str> = Vec::new();
        if cli_minimized {
            extra.push("--minimized");
        }
        if force_lite_cli {
            extra.push("--lite");
        } else if force_quality_cli {
            extra.push("--quality");
        }
        if request_relaunch_as_admin_with_args(&extra).is_ok() {
            return;
        }
    }

    let single_instance_guard = if is_preview {
        None
    } else {
        let Some(guard) =
            SingleInstanceGuard::try_acquire_with_signal(wait_relaunch, !cli_minimized)
        else {
            return;
        };
        Some(guard)
    };

    // 3. Serialize portable old-exe cleanup BEFORE Windows auto-start reconciliation so `HKCU\Run`
    //    migration completes before `reconcile_auto_start_silent` inspects startup entries!
    //    Both run off the UI startup critical path so the dashboard opens instantaneously.
    let desired_elevated = store.auto_elevate_admin && can_use_elevated_auto_start();
    let start_minimized_cfg = store.start_minimized_to_tray;
    if !is_preview {
        thread::spawn(move || {
            if let Some(old_path) = portable_cleanup_old {
                cleanup_old_portable_exe(&old_path, portable_old_pid);
            }
            cleanup_stale_update_installers();
            let auto_start = reconcile_auto_start_silent(desired_elevated, start_minimized_cfg);
            if auto_start.enabled {
                disable_windows_restart_manager();
            }
        });
    }

    // 4. Detect hardware profile & select optimal native renderer (`wgpu` GPU vs `tiny-skia` CPU 0 MB VRAM)
    let hw_profile = detect_hardware_profile();
    let effective_perf = resolve_effective_performance_mode(&store.performance_mode, &hw_profile);
    let gpu_fallback_active = effective_perf != "lite"
        && !force_quality_cli
        && diagnostics::check_and_record_gpu_crash_fallback();
    let is_lite = effective_perf == "lite" || gpu_fallback_active;

    diagnostics::log_line(
        "INFO",
        &format!(
            "MinKey v{} starting (admin={}, portable={}, minimized={}, renderer={}, gpu_fallback={})",
            env!("CARGO_PKG_VERSION"),
            is_running_as_admin(),
            updater::is_portable_runtime(),
            cli_minimized,
            if is_lite { "tiny-skia" } else { "wgpu" },
            gpu_fallback_active
        ),
    );

    // SAFETY: called strictly on the main thread BEFORE launching any Iced worker threads or tokio runtimes.
    if is_lite {
        unsafe {
            std::env::set_var("ICED_BACKEND", "tiny-skia");
        }
    } else {
        unsafe {
            std::env::remove_var("ICED_BACKEND");
        }
    }

    // 5. Initialize SharedState & start background Win32 PlatformService (`WH_KEYBOARD_LL`, AppWatcher, HUD, System Tray)
    let initial_profile = store.active_profile().clone();
    let shared = Arc::new(SharedState::new(
        initial_profile.engine,
        initial_profile.platform,
    ));
    shared.set_snippets(initial_profile.snippets);
    shared.set_ai_hotkey_enabled(initial_profile.ai.enabled);
    shared.load_remembered_app_modes(store.remembered_app_modes.clone());

    let win_uses_light = query_windows_apps_use_light_theme();
    let is_dark = resolve_is_dark_theme(&store.ui_theme, win_uses_light);
    let hud_accent = AccentId::from_str_name(&store.ui_accent).hud_accent_name();
    shared.set_hud_visual_prefs(is_lite, !is_dark, accent_name_to_id(hud_accent));

    let (tx, rx) = mpsc::channel();
    shared.subscribe(tx);

    let service = if is_preview {
        Arc::new(Mutex::new(None))
    } else {
        Arc::new(Mutex::new(Some(PlatformService::start(
            Arc::clone(&shared),
            true,
        ))))
    };

    let service_cleanup = Arc::clone(&service);
    let single_instance = Arc::new(Mutex::new(single_instance_guard));

    install_runtime_bridge(
        DaemonBootBridge {
            shared,
            service,
            single_instance,
            store,
            hw_profile,
            launch_renderer_is_lite: is_lite,
            gpu_fallback_active,
            start_minimized: cli_minimized,
            #[cfg(feature = "dev-preview")]
            capture_preview_dir,
        },
        rx,
    );

    // 6. Launch 100% Native Rust Iced Multi-Window Daemon (Zero WebView! MinDesign v3.2 VisionOS)
    let mut daemon_builder = iced::daemon(MinKeyApp::boot, MinKeyApp::update, MinKeyApp::view)
        .title(MinKeyApp::title)
        .theme(MinKeyApp::theme)
        .style(MinKeyApp::style)
        .subscription(MinKeyApp::subscription)
        .default_font(minstudio_ui::fonts::UI_REGULAR)
        .antialiasing(!is_lite);

    for font_bytes in minstudio_ui::fonts::ALL_FONT_BYTES {
        daemon_builder = daemon_builder.font(*font_bytes);
    }

    let run_res = daemon_builder.run();

    // Ensure `WH_KEYBOARD_LL` & System Tray are ALWAYS unhooked on exit
    if let Ok(mut guard) = service_cleanup.lock()
        && let Some(mut svc) = guard.take()
    {
        svc.shutdown();
    }

    if let Err(err) = run_res {
        let msg = format!(
            "MinKey gặp lỗi khởi tạo giao diện đồ hoạ ({err}).\n\nNếu sự cố xảy ra do driver GPU, hãy mở lại MinKey — ứng dụng sẽ tự chuyển sang chế độ Siêu nhẹ (tiny-skia CPU) an toàn.\nNhật ký lỗi: {}",
            diagnostics::log_file_path().display()
        );
        diagnostics::log_line(
            "ERROR",
            &format!("Native UI daemon exited with error: {err}"),
        );
        eprintln!("[MinKey] {msg}");
        diagnostics::show_fatal_error_dialog("MinKey — Lỗi giao diện", &msg);
    } else {
        diagnostics::mark_wgpu_boot_succeeded();
    }
}
