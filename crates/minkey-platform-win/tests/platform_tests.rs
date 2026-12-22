use minkey_platform_win::injector::InjectionMode;
use minkey_platform_win::vk_mapper::{MappedKey, ModifierSnapshot, map_virtual_key};

#[test]
fn test_vk_mapper_case_and_caps_xor() {
    let base = ModifierSnapshot::default();
    assert_eq!(map_virtual_key(0x41, base), MappedKey::Char('a'));

    let shift_only = ModifierSnapshot {
        shift: true,
        ..Default::default()
    };
    assert_eq!(map_virtual_key(0x41, shift_only), MappedKey::Char('A'));

    let caps_only = ModifierSnapshot {
        caps_lock: true,
        ..Default::default()
    };
    assert_eq!(map_virtual_key(0x41, caps_only), MappedKey::Char('A'));

    // Shift + CapsLock cancels out to lowercase (standard Windows behavior)
    let shift_and_caps = ModifierSnapshot {
        shift: true,
        caps_lock: true,
        ..Default::default()
    };
    assert_eq!(map_virtual_key(0x41, shift_and_caps), MappedKey::Char('a'));
}

#[test]
fn test_vk_mapper_digits_and_oem_symbols() {
    let normal = ModifierSnapshot::default();
    let shifted = ModifierSnapshot {
        shift: true,
        ..Default::default()
    };

    // VNI digits & VIQR shifted symbols (`6` -> `^`, `8` -> `*`, `9` -> `(`)
    assert_eq!(map_virtual_key(0x36, normal), MappedKey::Char('6'));
    assert_eq!(map_virtual_key(0x36, shifted), MappedKey::Char('^'));
    assert_eq!(map_virtual_key(0x39, shifted), MappedKey::Char('('));

    // Telex brackets `[` (`0xDB`) and `]` (`0xDD`)
    assert_eq!(map_virtual_key(0xDB, normal), MappedKey::Char('['));
    assert_eq!(map_virtual_key(0xDB, shifted), MappedKey::Char('{'));
    assert_eq!(map_virtual_key(0xDD, normal), MappedKey::Char(']'));
    assert_eq!(map_virtual_key(0xDD, shifted), MappedKey::Char('}'));
}

#[test]
fn test_browser_autocomplete_mode_resolution() {
    assert_eq!(
        InjectionMode::Auto.resolve_for_context("chrome.exe", true),
        InjectionMode::AutocompleteSafe
    );
    assert_eq!(
        InjectionMode::Auto.resolve_for_context("msedge.exe", true),
        InjectionMode::AutocompleteSafe
    );
    assert_eq!(
        InjectionMode::Auto.resolve_for_context("arc.exe", true),
        InjectionMode::AutocompleteSafe
    );
    assert_eq!(
        InjectionMode::Auto.resolve_for_context("excel.exe", false),
        InjectionMode::AutocompleteSafe
    );
    assert_eq!(
        InjectionMode::Auto.resolve_for_context("notepad.exe", false),
        InjectionMode::FastAtomic
    );
    assert_eq!(
        InjectionMode::Auto.resolve_for_context("code.exe", false),
        InjectionMode::FastAtomic
    );
}

#[test]
fn test_real_windows_exe_icon_extraction_and_hud_clamping() {
    let (cx, cy) = minkey_platform_win::clamp_hud_to_monitor(100, -20);
    assert!(cx >= -10000 && cy >= -10000);

    // Extract icon of Windows Notepad (`C:\Windows\System32\notepad.exe`) and verify raw PNG signature
    let notepad = r"C:\Windows\System32\notepad.exe";
    if std::path::Path::new(notepad).exists() {
        let png = minkey_platform_win::get_app_icon_png_bytes(notepad)
            .expect("should extract notepad.exe icon");
        assert!(
            png.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]),
            "Invalid PNG signature in extracted icon ({} bytes)",
            png.len()
        );
    }

    // Verify 4x supersampled Spatial Glass HUD rendering for both VI and EN
    let vi_hud =
        minkey_platform_win::render_spatial_glass_hud(true, minkey_core::InputMethod::Telex, 144);
    let en_hud =
        minkey_platform_win::render_spatial_glass_hud(false, minkey_core::InputMethod::Telex, 144);
    assert_eq!(vi_hud.pixels.len(), (vi_hud.width * vi_hud.height) as usize);
    assert_eq!(en_hud.pixels.len(), (en_hud.width * en_hud.height) as usize);
    assert!(vi_hud.pixels.iter().any(|&px| (px >> 24) > 200));

    // If scratch preview path env is provided, dump raw BGRA dims+bytes for visual inspection
    if let Ok(dump_path) = std::env::var("MINKEY_HUD_DUMP") {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&(vi_hud.width as u32).to_le_bytes());
        bytes.extend_from_slice(&(vi_hud.height as u32).to_le_bytes());
        for &px in &vi_hud.pixels {
            bytes.extend_from_slice(&px.to_le_bytes());
        }
        for &px in &en_hud.pixels {
            bytes.extend_from_slice(&px.to_le_bytes());
        }
        let _ = std::fs::write(dump_path, bytes);
    }
}

#[test]
fn test_supersampled_tray_badge_rendering() {
    let vi_32 = minkey_platform_win::render_tray_badge_bgra(true, 32);
    let en_32 = minkey_platform_win::render_tray_badge_bgra(false, 32);
    assert_eq!(vi_32.len(), 32 * 32);
    assert_eq!(en_32.len(), 32 * 32);
    assert!(vi_32.iter().any(|&px| (px >> 24) > 220));
    assert_ne!(
        vi_32, en_32,
        "VI and EN tray badges must be visually distinct"
    );

    if let Ok(dump_path) = std::env::var("MINKEY_TRAY_DUMP") {
        let vi_64 = minkey_platform_win::render_tray_badge_bgra(true, 64);
        let en_64 = minkey_platform_win::render_tray_badge_bgra(false, 64);
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&64u32.to_le_bytes());
        for &px in &vi_64 {
            bytes.extend_from_slice(&px.to_le_bytes());
        }
        for &px in &en_64 {
            bytes.extend_from_slice(&px.to_le_bytes());
        }
        let _ = std::fs::write(dump_path, bytes);
    }
}

#[test]
fn test_scheduled_task_xml_and_run_registry_parser() {
    let xml_min = minkey_platform_win::build_scheduled_task_xml(
        r"DESKTOP\QuocMinh",
        r"C:\Program Files\MinKey & Apps\minkey-app.exe",
        true,
    );
    assert!(xml_min.contains("<RunLevel>HighestAvailable</RunLevel>"));
    assert!(xml_min.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
    assert!(xml_min.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
    assert!(xml_min.contains("<Priority>5</Priority>"));
    assert!(xml_min.contains(
        "<Command>&quot;C:\\Program Files\\MinKey &amp; Apps\\minkey-app.exe&quot;</Command>"
    ));
    assert!(xml_min.contains("<Arguments>--minimized</Arguments>"));

    let xml_vis = minkey_platform_win::build_scheduled_task_xml(
        r"DESKTOP\QuocMinh",
        r"D:\MinKey\minkey-app.exe",
        false,
    );
    assert!(!xml_vis.contains("--minimized"));

    let (exe1, min1) = minkey_platform_win::parse_run_registry_value(
        "\"C:\\Program Files\\MinKey\\minkey-app.exe\" --minimized\0",
    );
    assert_eq!(exe1, r"C:\Program Files\MinKey\minkey-app.exe");
    assert!(min1);

    let (exe2, min2) =
        minkey_platform_win::parse_run_registry_value("\"D:\\MinKey\\minkey-app.exe\"");
    assert_eq!(exe2, r"D:\MinKey\minkey-app.exe");
    assert!(!min2);
}

#[test]
fn test_shared_state_ignores_minkey_self_and_respects_ai_hotkey_flag() {
    use minkey_platform_win::{ForegroundAppInfo, SharedState};

    let state = SharedState::default();
    assert!(state.is_ai_hotkey_enabled());
    state.set_ai_hotkey_enabled(false);
    assert!(!state.is_ai_hotkey_enabled());

    // Self-process / minkey.exe / minkey-app.exe must never pollute `recent_apps`
    state.handle_foreground_app_change(ForegroundAppInfo {
        hwnd: 1,
        pid: std::process::id(),
        exe_name: "some-test-runner.exe".to_string(),
        ..Default::default()
    });
    state.handle_foreground_app_change(ForegroundAppInfo {
        hwnd: 2,
        pid: 999_991,
        exe_name: "minkey-app.exe".to_string(),
        ..Default::default()
    });
    state.handle_foreground_app_change(ForegroundAppInfo {
        hwnd: 3,
        pid: 999_992,
        exe_name: "minkey.exe".to_string(),
        ..Default::default()
    });
    assert!(
        state.recent_apps().is_empty(),
        "MinKey's own windows must not appear in recent_apps"
    );

    // Regular external app IS tracked
    state.handle_foreground_app_change(ForegroundAppInfo {
        hwnd: 4,
        pid: 999_993,
        exe_name: "notepad.exe".to_string(),
        window_title: "Untitled - Notepad".to_string(),
        ..Default::default()
    });
    assert_eq!(state.recent_apps().len(), 1);
    assert_eq!(state.recent_apps()[0].exe_name, "notepad.exe");
}

#[test]
fn test_hud_clamping_with_scaled_sizes() {
    // At 150% and 200% DPI scaled HUD sizes, coordinates must remain safely clamped inside work area
    for scale in [1.0_f32, 1.5, 2.0] {
        let w = (182.0 * scale).round() as i32;
        let h = (74.0 * scale).round() as i32;
        let (cx, cy) = minkey_platform_win::clamp_hud_to_monitor_sized(999_999, 999_999, w, h);
        assert!(cx < 999_999 && cy < 999_999);
    }
}

#[test]
fn test_v031_narrowed_autocomplete_security_and_self_window_bypass() {
    use minkey_platform_win::{
        AppInputRule, ForegroundAppInfo, PlatformEvent, PlatformSettings, SharedState,
        is_exe_in_admin_protected_dir, quote_windows_arg,
    };
    use std::path::Path;

    // 1. Narrowed `InjectionMode::Auto`: Omnibox -> AutocompleteSafe, web content -> FastAtomic, Excel -> AutocompleteSafe
    assert_eq!(
        InjectionMode::Auto.resolve_for_context("chrome.exe", true),
        InjectionMode::AutocompleteSafe
    );
    assert_eq!(
        InjectionMode::Auto.resolve_for_context("chrome.exe", false),
        InjectionMode::FastAtomic
    );
    assert_eq!(
        InjectionMode::Auto.resolve_for_context("excel.exe", false),
        InjectionMode::AutocompleteSafe
    );

    // 2. Shift+Tab returns NavigationOrReset (never expands snippets!)
    let shift = ModifierSnapshot {
        shift: true,
        ..Default::default()
    };
    assert_eq!(map_virtual_key(0x09, shift), MappedKey::NavigationOrReset);

    // 3. `PlatformEvent::HookError { message }` serializes cleanly under internally-tagged `#[serde(tag = "type")]`
    let ev = PlatformEvent::HookError {
        message: "test".to_string(),
    };
    let json = serde_json::to_string(&ev).expect("HookError must serialize cleanly");
    assert!(json.contains("\"type\":\"hook_error\""));
    assert!(json.contains("\"message\":\"test\""));

    // 4. Switching from a BypassHook app to MinKey's own window clears `bypassed_now` so Sandbox works!
    let mut plat = PlatformSettings::default();
    plat.per_app_rules
        .insert("game.exe".to_string(), AppInputRule::BypassHook);
    let state = SharedState::new(Default::default(), plat);
    state.handle_foreground_app_change(ForegroundAppInfo {
        hwnd: 100,
        pid: 999_900,
        exe_name: "game.exe".to_string(),
        ..Default::default()
    });
    assert!(state.is_bypassed_for_current_app());
    state.handle_foreground_app_change(ForegroundAppInfo {
        hwnd: 200,
        pid: std::process::id(),
        exe_name: "minkey-app.exe".to_string(),
        ..Default::default()
    });
    assert!(!state.is_bypassed_for_current_app());

    // 5. Admin-protected dir verification & argument quoting
    assert!(is_exe_in_admin_protected_dir(Path::new(
        r"C:\Program Files\MinKey\minkey-app.exe"
    )));
    assert!(!is_exe_in_admin_protected_dir(Path::new(
        r"C:\Users\QuocMinh\Downloads\MinKey_0.3.1_x64_portable.exe"
    )));
    assert_eq!(quote_windows_arg("--minimized").unwrap(), "--minimized");
    assert_eq!(
        quote_windows_arg(r#"C:\My Apps\a "b".exe"#).unwrap(),
        r#""C:\My Apps\a \"b\".exe""#
    );
    assert!(quote_windows_arg("bad\0arg").is_err());
}

#[test]
fn test_auto_start_status_needs_sync_matrix() {
    use minkey_platform_win::AutoStartStatus;

    // 1. Disabled auto-start never needs OS sync
    let disabled = AutoStartStatus::default();
    assert!(!disabled.needs_sync(true, true));
    assert!(!disabled.needs_sync(false, false));

    // 2. Legacy v0.1/v0.2 HKCU Run entry WITHOUT `--minimized` must trigger sync!
    let legacy_run = AutoStartStatus {
        enabled: true,
        elevated_task: false,
        start_minimized: false,
        elevated_task_access_denied: false,
        has_duplicate_run_entry: false,
    };
    assert!(legacy_run.needs_sync(true, true));
    assert!(legacy_run.needs_sync(false, true));
    assert!(!legacy_run.needs_sync(false, false));

    // 3. Elevated Admin Task + leftover duplicate HKCU Run entry must trigger sync!
    let dup_task = AutoStartStatus {
        enabled: true,
        elevated_task: true,
        start_minimized: true,
        elevated_task_access_denied: false,
        has_duplicate_run_entry: true,
    };
    assert!(dup_task.needs_sync(true, true));

    // 4. Clean elevated Admin Task with `--minimized` and no duplicate Run is 100% synced
    let clean_admin_task = AutoStartStatus {
        enabled: true,
        elevated_task: true,
        start_minimized: true,
        elevated_task_access_denied: false,
        has_duplicate_run_entry: false,
    };
    assert!(!clean_admin_task.needs_sync(true, true));
    assert!(clean_admin_task.needs_sync(true, false));
    assert!(clean_admin_task.needs_sync(false, true));

    // 5. Elevated task queried from Standard User (AccessDenied): synced when desired_elevated=true & no duplicate
    let access_denied_task = AutoStartStatus {
        enabled: true,
        elevated_task: true,
        start_minimized: true,
        elevated_task_access_denied: true,
        has_duplicate_run_entry: false,
    };
    assert!(!access_denied_task.needs_sync(true, true));
    assert!(access_denied_task.needs_sync(false, true));
}

#[test]
fn test_phys_mod_mask_self_heals_stale_bits_after_missed_keyup() {
    use minkey_platform_win::{
        MOD_LALT, MOD_LCTRL, MOD_LSHIFT, MOD_LWIN, STALE_MODIFIER_GRACE_MS, reconcile_modifier_mask,
    };

    // 1. Win+L lock screen: `MOD_LWIN` was pressed at t=1000ms, keyup lost on Secure Desktop;
    //    user unlocks at t=5000ms with OS reporting all modifiers released (`os_down_mask = 0`).
    let mut ts = [0u64; 8];
    ts[6] = 1000; // MOD_LWIN index = 6
    let (effective, cleared) =
        reconcile_modifier_mask(MOD_LWIN, 0, &ts, 5000, STALE_MODIFIER_GRACE_MS);
    assert_eq!(
        effective, 0,
        "Stale Win bit must NOT block typing after Win+L"
    );
    assert_eq!(cleared, MOD_LWIN);

    // 2. Ctrl+Alt+Del: both `MOD_LCTRL` and `MOD_LALT` dropped keyups -> both self-healed!
    let mut ts_cad = [0u64; 8];
    ts_cad[2] = 2000; // MOD_LCTRL
    ts_cad[4] = 2010; // MOD_LALT
    let (eff_cad, clr_cad) = reconcile_modifier_mask(
        MOD_LCTRL | MOD_LALT,
        0,
        &ts_cad,
        3500,
        STALE_MODIFIER_GRACE_MS,
    );
    assert_eq!(eff_cad, 0);
    assert_eq!(clr_cad, MOD_LCTRL | MOD_LALT);

    // 3. Stale `MOD_LWIN` cleared while physically held `MOD_LSHIFT` (OS=DOWN) is preserved!
    let (eff_mix, clr_mix) = reconcile_modifier_mask(
        MOD_LWIN | MOD_LSHIFT,
        MOD_LSHIFT,
        &ts,
        5000,
        STALE_MODIFIER_GRACE_MS,
    );
    assert_eq!(eff_mix, MOD_LSHIFT);
    assert_eq!(clr_mix, MOD_LWIN);
}

#[test]
fn test_phys_mod_mask_preserves_fast_shift_chord_within_grace_window() {
    use minkey_platform_win::{MOD_LSHIFT, STALE_MODIFIER_GRACE_MS, reconcile_modifier_mask};

    let mut ts = [0u64; 8];
    ts[0] = 1000; // MOD_LSHIFT pressed at 1000ms

    // 40ms later: user just released physical Shift slightly before hook processed the letter
    let (eff_fast, clr_fast) =
        reconcile_modifier_mask(MOD_LSHIFT, 0, &ts, 1040, STALE_MODIFIER_GRACE_MS);
    assert_eq!(eff_fast, MOD_LSHIFT);
    assert_eq!(clr_fast, 0);

    // 200ms later (>120ms grace): keyup was genuinely missed -> self-heal!
    let (eff_stale, clr_stale) =
        reconcile_modifier_mask(MOD_LSHIFT, 0, &ts, 1200, STALE_MODIFIER_GRACE_MS);
    assert_eq!(eff_stale, 0);
    assert_eq!(clr_stale, MOD_LSHIFT);
}

#[test]
fn test_has_clipboard_snippet_atomic_cache_stays_in_sync() {
    use minkey_core::SnippetEntry;
    use minkey_platform_win::SharedState;

    let state = SharedState::default();
    assert!(!state.has_clipboard_snippet());

    // Add an enabled snippet referencing `{{clipboard}}`
    state.set_snippets(vec![SnippetEntry {
        trigger: "cc".to_string(),
        expansion: "Paste: {{clipboard}}".to_string(),
        category: "Test".to_string(),
        enabled: true,
        case_sensitive: false,
    }]);
    assert!(state.has_clipboard_snippet());

    // Disabling global snippets immediately clears the atomic cache
    let mut cfg = state.engine_config();
    cfg.snippets_enabled = false;
    state.update_engine_config(cfg.clone());
    assert!(!state.has_clipboard_snippet());

    // Re-enabling restores it
    cfg.snippets_enabled = true;
    state.update_engine_config(cfg);
    assert!(state.has_clipboard_snippet());

    // Removing clipboard snippets clears it again
    state.set_snippets(vec![]);
    assert!(!state.has_clipboard_snippet());
}

#[test]
fn test_fullscreen_productivity_apps_not_bypassed_and_bypass_reason_sync() {
    use minkey_platform_win::{
        ForegroundAppInfo, PlatformEvent, SharedState, is_non_game_productivity_app,
    };
    use std::sync::mpsc;

    for app in [
        "chrome.exe",
        "ms-teams.exe",
        "figma.exe",
        "applicationframehost.exe",
        "antigravity.exe",
        "idea64.exe",
        "zalo.exe",
    ] {
        assert!(
            is_non_game_productivity_app(app),
            "{app} must not be misclassified as a fullscreen game"
        );
    }
    for game in ["valorant.exe", "cs2.exe", "genshinimpact.exe"] {
        assert!(!is_non_game_productivity_app(game));
    }

    let state = SharedState::default();
    let (tx, rx) = mpsc::channel();
    state.subscribe(tx);

    // Entering fullscreen game sets bypass_reason and emits BypassStateChanged(true)
    state.handle_foreground_app_change(ForegroundAppInfo {
        hwnd: 500,
        pid: 88_001,
        exe_name: "valorant.exe".to_string(),
        is_fullscreen: true,
        ..Default::default()
    });
    assert!(state.is_bypassed_for_current_app());
    assert!(
        state
            .bypass_reason()
            .as_deref()
            .is_some_and(|r| r.contains("valorant.exe"))
    );

    let events: Vec<_> = rx.try_iter().collect();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, PlatformEvent::BypassStateChanged { bypassed: true, .. }))
    );

    // Switching to regular Notepad clears bypass_reason and emits BypassStateChanged(false)
    state.handle_foreground_app_change(ForegroundAppInfo {
        hwnd: 501,
        pid: 88_002,
        exe_name: "notepad.exe".to_string(),
        is_fullscreen: false,
        ..Default::default()
    });
    assert!(!state.is_bypassed_for_current_app());
    assert_eq!(state.bypass_reason(), None);
    let events2: Vec<_> = rx.try_iter().collect();
    assert!(events2.iter().any(|e| matches!(
        e,
        PlatformEvent::BypassStateChanged {
            bypassed: false,
            reason: None
        }
    )));
}

#[test]
fn test_hud_styled_light_and_lite_modes_and_hardware_probe() {
    use minkey_platform_win::{HudVisualStyle, detect_hardware_profile, render_hud_styled};

    let hw = detect_hardware_profile();
    assert!(hw.logical_cpus >= 1);
    assert!(hw.recommended_mode == "quality" || hw.recommended_mode == "lite");
    assert!(!hw.recommendation_reason.is_empty());

    let dark_quality = render_hud_styled(
        true,
        minkey_core::InputMethod::Telex,
        96,
        HudVisualStyle {
            light_theme: false,
            accent_id: 0,
            lite_mode: false,
        },
    );
    let light_lite = render_hud_styled(
        true,
        minkey_core::InputMethod::Telex,
        96,
        HudVisualStyle {
            light_theme: true,
            accent_id: 2,
            lite_mode: true,
        },
    );
    assert_eq!(
        dark_quality.pixels.len(),
        (dark_quality.width * dark_quality.height) as usize
    );
    assert_eq!(
        light_lite.pixels.len(),
        (light_lite.width * light_lite.height) as usize
    );
    assert_ne!(
        dark_quality.pixels, light_lite.pixels,
        "Light/Lite HUD must render distinct pixels from Dark/Quality HUD"
    );
    // Lite mode has zero outer shadow outside the card corner `(0, 0)`
    assert_eq!(light_lite.pixels[0] >> 24, 0);
}

#[test]
fn test_v060_security_vk_mapper_msaa_hotkeys_and_per_app_isolation() {
    use minkey_core::{Charset, InputMethod};
    use minkey_platform_win::{
        AppInputRule, CustomHotkey, ForegroundAppInfo, PerAppOverride, PlatformSettings,
        SharedState, classify_browser_omnibox_name, is_exe_in_admin_protected_dir,
        task_name_for_sid, vk_to_label,
    };
    use std::path::Path;

    // 1. BUG-08: Reject `C:\Windows\Temp`, `..` traversal, relative paths; allow authentic Program Files
    assert!(!is_exe_in_admin_protected_dir(Path::new(
        r"C:\Windows\Temp\minkey-app.exe"
    )));
    assert!(!is_exe_in_admin_protected_dir(Path::new(
        r"C:\Windows\Tasks\minkey-app.exe"
    )));
    assert!(!is_exe_in_admin_protected_dir(Path::new(
        r"C:\Program Files\..\Users\evil\minkey-app.exe"
    )));
    assert!(!is_exe_in_admin_protected_dir(Path::new(
        r"Program Files\MinKey\minkey-app.exe"
    )));
    assert!(is_exe_in_admin_protected_dir(Path::new(
        r"C:\Program Files\MinKey\minkey-app.exe"
    )));

    // 2. BUG-13 & FEAT-01: Shift+Enter -> NavigationOrReset (never sends Zalo/Discord message!),
    //    Escape -> MappedKey::Escape, Numpad +/* -> NavigationOrReset
    let normal = ModifierSnapshot::default();
    let shift = ModifierSnapshot {
        shift: true,
        ..Default::default()
    };
    assert_eq!(map_virtual_key(0x0D, normal), MappedKey::Char('\n'));
    assert_eq!(map_virtual_key(0x0D, shift), MappedKey::NavigationOrReset);
    assert_eq!(map_virtual_key(0x1B, normal), MappedKey::Escape);
    assert_eq!(map_virtual_key(0x6B, normal), MappedKey::NavigationOrReset); // VK_ADD
    assert_eq!(map_virtual_key(0x6A, normal), MappedKey::NavigationOrReset); // VK_MULTIPLY

    // 3. BUG-14: Unicode `'Đ'` lowercase & strict rejection of web form address inputs
    assert!(classify_browser_omnibox_name("Address and search bar"));
    assert!(classify_browser_omnibox_name("Thanh Địa chỉ và tìm kiếm"));
    assert!(classify_browser_omnibox_name("Địa chỉ"));
    assert!(classify_browser_omnibox_name(
        "Search with Google or enter address"
    ));
    assert!(!classify_browser_omnibox_name("Email address"));
    assert!(!classify_browser_omnibox_name("Địa chỉ nhà"));
    assert!(!classify_browser_omnibox_name("Địa chỉ giao hàng"));
    assert!(!classify_browser_omnibox_name("Shipping address"));

    // 4. BUG-16: Self-window isolation (updating settings while Dashboard focused must NOT re-bypass,
    //    and PerAppOverride must apply on external app and restore cleanly on MinKey focus)
    let mut plat = PlatformSettings::default();
    plat.per_app_rules
        .insert("valorant.exe".to_string(), AppInputRule::BypassHook);
    plat.per_app_overrides.insert(
        "legacy.exe".to_string(),
        PerAppOverride {
            charset: Some(Charset::VniWindows),
            input_method: Some(InputMethod::Vni),
            snippets_enabled: Some(false),
        },
    );
    let state = SharedState::new(Default::default(), plat.clone());
    state.handle_foreground_app_change(ForegroundAppInfo {
        hwnd: 10,
        pid: 77_001,
        exe_name: "valorant.exe".to_string(),
        ..Default::default()
    });
    assert!(state.is_bypassed_for_current_app());

    state.handle_foreground_app_change(ForegroundAppInfo {
        hwnd: 20,
        pid: std::process::id(),
        exe_name: "minkey-app.exe".to_string(),
        ..Default::default()
    });
    assert!(state.is_self_window_focused());
    assert!(!state.is_bypassed_for_current_app());
    // Changing platform settings while Dashboard is focused must NOT flip bypassed_now back to true!
    state.update_platform_settings(plat);
    assert!(!state.is_bypassed_for_current_app());

    // Entering `legacy.exe` applies per-app Charset/InputMethod/Snippets override; returning restores base!
    state.handle_foreground_app_change(ForegroundAppInfo {
        hwnd: 30,
        pid: 77_002,
        exe_name: "legacy.exe".to_string(),
        ..Default::default()
    });
    let eff = state.engine_config();
    assert_eq!(eff.charset, Charset::VniWindows);
    assert_eq!(eff.input_method, InputMethod::Vni);
    assert!(!eff.snippets_enabled);

    state.handle_foreground_app_change(ForegroundAppInfo {
        hwnd: 40,
        pid: 77_003,
        exe_name: "notepad.exe".to_string(),
        ..Default::default()
    });
    let restored = state.engine_config();
    assert_eq!(restored.charset, Charset::Unicode);
    assert_eq!(restored.input_method, InputMethod::Telex);
    assert!(restored.snippets_enabled);

    // 5. FEAT-08: CustomHotkey matching & formatting + SID task naming
    let hk = CustomHotkey::default_quick_convert();
    assert_eq!(hk.display_label(), "Ctrl+Shift+F6");
    assert_eq!(vk_to_label(0x75), "F6");
    let cs = ModifierSnapshot {
        ctrl: true,
        shift: true,
        ..Default::default()
    };
    assert!(hk.matches(0x75, cs));
    assert!(!hk.matches(0x75, normal));
    assert_eq!(
        task_name_for_sid("S-1-5-21-123456-789"),
        "MinKeyAutoStart_S-1-5-21-123456-789"
    );
    assert_eq!(task_name_for_sid("invalid;sid"), "MinKeyAutoStart");
}

#[test]
fn test_v061_window_and_focus_sync_barrier() {
    use minkey_platform_win::app_watcher::ForegroundAppInfo;
    use minkey_platform_win::state::{PlatformSettings, SharedState};

    let state = SharedState::new(Default::default(), PlatformSettings::default());

    // Simulate active browser window (HWND 777) with autocomplete focused.
    state.handle_foreground_app_change(ForegroundAppInfo {
        hwnd: 777,
        pid: 99_001,
        exe_name: "chrome.exe".to_string(),
        ..Default::default()
    });
    state.set_browser_autocomplete_focused(true);
    assert!(state.is_browser_autocomplete_focused());

    // Same top-level window with unknown/null focus must NOT trigger a reset.
    assert!(!state.sync_input_window_context(777, None));
    assert!(!state.sync_input_window_context(777, Some(0)));
    assert!(state.is_browser_autocomplete_focused());

    // First observed non-zero child focus (0 -> 778) binds focus without a spurious reset.
    assert!(!state.sync_input_window_context(777, Some(778)));
    // Staying on the same child control (778 -> 778) must NOT reset.
    assert!(!state.sync_input_window_context(777, Some(778)));

    // Switching focus to a DIFFERENT child HWND inside the same window (778 -> 779) MUST reset!
    assert!(state.sync_input_window_context(777, Some(779)));
    // Staying on 779 does not reset again.
    assert!(!state.sync_input_window_context(777, Some(779)));

    // Switching to a brand-new top-level window (777 -> 888) MUST reset AND clear browser autocomplete flag.
    assert!(state.sync_input_window_context(888, Some(901)));
    assert!(!state.is_browser_autocomplete_focused());
    // Subsequent keystrokes inside 888/901 do not reset.
    assert!(!state.sync_input_window_context(888, Some(901)));
}

#[test]
fn test_v062_click_seq_caret_barrier_and_focus_role_filter() {
    use minkey_platform_win::app_watcher::is_focus_role_input_context_shift;
    use minkey_platform_win::state::{InputWindowContext, PlatformSettings, SharedState};

    let state = SharedState::new(Default::default(), PlatformSettings::default());

    let ctx_a = InputWindowContext {
        fg_hwnd: 900,
        focus_hwnd: Some(901),
        caret_hwnd: Some(902),
        click_seq: Some(1),
    };
    assert!(state.sync_input_context(ctx_a));
    // Identical context must not reset again.
    assert!(!state.sync_input_context(ctx_a));

    // Click sequence increment inside the EXACT SAME window/focus/caret MUST trigger a reset!
    let ctx_after_click = InputWindowContext {
        click_seq: Some(2),
        ..ctx_a
    };
    assert!(state.sync_input_context(ctx_after_click));
    assert!(!state.sync_input_context(ctx_after_click));

    // Caret HWND switch inside the same window/focus MUST trigger a reset!
    let ctx_after_caret = InputWindowContext {
        caret_hwnd: Some(903),
        ..ctx_after_click
    };
    assert!(state.sync_input_context(ctx_after_caret));
    assert!(!state.sync_input_context(ctx_after_caret));

    // MSAA focus role classifier: input/document/tab/pane roles reset, popup suggestion roles do NOT!
    assert!(is_focus_role_input_context_shift(0x0F)); // ROLE_SYSTEM_DOCUMENT
    assert!(is_focus_role_input_context_shift(0x2A)); // ROLE_SYSTEM_TEXT
    assert!(is_focus_role_input_context_shift(0x2E)); // ROLE_SYSTEM_COMBOBOX
    assert!(is_focus_role_input_context_shift(0x10)); // ROLE_SYSTEM_PANE
    assert!(is_focus_role_input_context_shift(0x25)); // ROLE_SYSTEM_PAGETAB
    assert!(!is_focus_role_input_context_shift(0x22)); // ROLE_SYSTEM_LISTITEM (IntelliSense/Omnibox popup)
    assert!(!is_focus_role_input_context_shift(0x0C)); // ROLE_SYSTEM_MENUITEM
    assert!(!is_focus_role_input_context_shift(0x0D)); // ROLE_SYSTEM_TOOLTIP
    assert!(!is_focus_role_input_context_shift(0x24)); // ROLE_SYSTEM_OUTLINEITEM
}

#[test]
fn test_v073_tray_base_config_isolation_per_app_flags_and_hotkeys() {
    use minkey_core::{Charset, EngineConfig, InputMethod};
    use minkey_platform_win::{
        AppInputRule, CustomHotkey, ForegroundAppInfo, PerAppOverride, PlatformEvent,
        PlatformSettings, SharedState,
    };
    use std::collections::HashMap;
    use std::sync::mpsc;

    let mut plat = PlatformSettings::default();
    plat.per_app_rules
        .insert("legacy.exe".to_string(), AppInputRule::ForceEnglish);
    plat.per_app_overrides.insert(
        "legacy.exe".to_string(),
        PerAppOverride {
            charset: Some(Charset::VniWindows),
            input_method: Some(InputMethod::Vni),
            snippets_enabled: Some(false),
        },
    );
    plat.per_app_rules
        .insert("game.exe".to_string(), AppInputRule::BypassHook);

    let state = SharedState::new(EngineConfig::default(), plat.clone());
    let (tx, rx) = mpsc::channel();
    state.subscribe(tx);

    // Switching to ForceEnglish app emits `ModeChanged { from_per_app_rule: true }`
    state.handle_foreground_app_change(ForegroundAppInfo {
        hwnd: 3001,
        pid: 60_001,
        exe_name: "legacy.exe".to_string(),
        ..Default::default()
    });
    assert!(!state.engine_config().vietnamese_enabled);
    assert_eq!(state.engine_config().charset, Charset::VniWindows);
    assert_eq!(state.base_engine_config().charset, Charset::Unicode);
    let evs: Vec<_> = rx.try_iter().collect();
    assert!(evs.iter().any(|e| matches!(
        e,
        PlatformEvent::ModeChanged {
            vietnamese_enabled: false,
            from_per_app_rule: true,
            ..
        }
    )));

    // Mutating an unrelated setting from Tray (based on `base_engine_config`) must NOT leak VniWindows
    // into global config and must NOT clobber `legacy.exe`'s active ForceEnglish mode!
    let mut tray_cfg = state.base_engine_config();
    tray_cfg.smart_english_restore = !tray_cfg.smart_english_restore;
    state.update_engine_config_from_tray(tray_cfg);
    assert_eq!(state.base_engine_config().charset, Charset::Unicode);
    assert_eq!(state.engine_config().charset, Charset::VniWindows);
    assert!(!state.engine_config().vietnamese_enabled);

    // Manual toggle emits `from_per_app_rule: false`
    let _ = rx.try_iter().count();
    let toggled = state.toggle_vietnamese_mode();
    assert!(toggled);
    let evs2: Vec<_> = rx.try_iter().collect();
    assert!(evs2.iter().any(|e| matches!(
        e,
        PlatformEvent::ModeChanged {
            vietnamese_enabled: true,
            from_per_app_rule: false,
            ..
        }
    )));

    // Disabling `smart_per_app_enabled` disables BypassHook and PerAppOverride
    state.handle_foreground_app_change(ForegroundAppInfo {
        hwnd: 3002,
        pid: 60_002,
        exe_name: "game.exe".to_string(),
        ..Default::default()
    });
    assert!(state.is_bypassed_for_current_app());

    let mut disabled_smart = plat.clone();
    disabled_smart.smart_per_app_enabled = false;
    state.update_platform_settings(disabled_smart);
    assert!(!state.is_bypassed_for_current_app());

    state.handle_foreground_app_change(ForegroundAppInfo {
        hwnd: 3003,
        pid: 60_003,
        exe_name: "legacy.exe".to_string(),
        ..Default::default()
    });
    assert_eq!(state.engine_config().charset, Charset::Unicode);

    // Bounded persistence of `remembered_app_modes`
    let mut bulk = HashMap::new();
    for i in 0..250 {
        bulk.insert(format!("APP{i}.EXE"), i % 2 == 0);
    }
    state.load_remembered_app_modes(bulk);
    let snap = state.remembered_app_modes_snapshot();
    assert!(snap.len() <= 200);
    assert!(snap.keys().all(|k| k == &k.to_ascii_lowercase()));

    // Hotkey conflict detection
    let mut hk_plat = PlatformSettings::default();
    assert!(hk_plat.find_hotkey_conflicts().is_empty());
    hk_plat.vi_toggle_custom_hotkey = Some(CustomHotkey::default_ai_bar());
    let conflicts = hk_plat.find_hotkey_conflicts();
    assert!(conflicts.contains(&("vi_custom", "ai")));
    hk_plat.ai_hotkey = CustomHotkey::default_vi_alt_z();
    let conflicts2 = hk_plat.find_hotkey_conflicts();
    assert!(conflicts2.contains(&("alt_z", "ai")));
}

#[test]
fn test_v073_injector_chunks_vk_mapper_startup_and_violet_hud() {
    use minkey_platform_win::{
        HudVisualStyle, accent_name_to_id, build_injection_chunks, is_browser_app, is_chat_app,
        parse_run_registry_value, render_hud_styled,
    };

    // 1. Expanded browser + chat app classifiers
    assert!(is_browser_app("arc.exe"));
    assert!(is_browser_app("zen.exe"));
    assert!(is_chat_app("zalo.exe"));
    assert!(is_chat_app("discord.exe"));
    assert!(is_chat_app("slack.exe"));
    assert!(!is_chat_app("notepad.exe"));

    // 2. Injector chunk builder: CRLF stripped before cursor_move_left, Shift+Enter for chat newlines,
    //    AutocompleteSafe adds NBSP + VK_BACK before replacement backspaces, and UTF-16 surrogate pairs stay intact
    let chunks_plain = build_injection_chunks(0, "a\r\nb", 1, false, false, false, false);
    assert_eq!(chunks_plain.len(), 1);
    // 'a' (2 events) + '\n' (VK_RETURN = 2 events) + 'b' (2 events) + 1x VK_LEFT (2 events) = 8 events (NO '\r'!)
    assert_eq!(chunks_plain[0].len(), 8);

    let chunks_chat = build_injection_chunks(0, "a\r\nb", 0, false, true, false, false);
    assert_eq!(chunks_chat.len(), 1);
    // 'a' (2) + Shift down (1) + Enter down/up (2) + Shift up (1) + 'b' (2) = 8 events
    assert_eq!(chunks_chat[0].len(), 8);

    let chunks_safe = build_injection_chunks(2, "á", 0, true, false, false, false);
    // AutocompleteSafe emits: NBSP (2) + VK_BACK (2) + 2x VK_BACK (4) + 'á' (2) = 10 events
    assert_eq!(chunks_safe.len(), 1);
    assert_eq!(chunks_safe[0].len(), 10);

    // Long string splits into multiple chunks without ever bisecting a 4-event surrogate pair emoji
    let long_emoji = "😀".repeat(60);
    let chunks_emoji = build_injection_chunks(0, &long_emoji, 0, false, false, false, false);
    assert!(chunks_emoji.len() > 1);
    assert!(chunks_emoji.iter().all(|c| c.len() % 4 == 0));
    let total_events: usize = chunks_emoji.iter().map(Vec::len).sum();
    // Each emoji = 2 UTF-16 code units * 2 (down+up) = 4 events -> 240 total events
    assert_eq!(total_events, 240);

    // 3. vk_mapper: Numpad 0..9 and Browser navigation keys reset buffer
    let normal = ModifierSnapshot::default();
    for vk in 0x60..=0x69 {
        assert_eq!(map_virtual_key(vk, normal), MappedKey::NavigationOrReset);
    }
    assert_eq!(map_virtual_key(0xA6, normal), MappedKey::NavigationOrReset); // VK_BROWSER_BACK
    assert_eq!(map_virtual_key(0xA7, normal), MappedKey::NavigationOrReset); // VK_BROWSER_FORWARD

    // 4. Unquoted Run registry value with spaces
    let (exe_sp, min_sp) =
        parse_run_registry_value(r"C:\Program Files\MinKey\minkey-app.exe --minimized");
    assert_eq!(exe_sp, r"C:\Program Files\MinKey\minkey-app.exe");
    assert!(min_sp);
    let (exe_sp2, min_sp2) = parse_run_registry_value(r"C:\My Tools\MinKey.exe");
    assert_eq!(exe_sp2, r"C:\My Tools\MinKey.exe");
    assert!(!min_sp2);

    // 5. Violet HUD accent (`accent_id = 5`) renders distinct pixels from Sapphire (0) & Indigo (1)
    assert_eq!(accent_name_to_id("violet"), 5);
    let hud_sapphire = render_hud_styled(
        true,
        minkey_core::InputMethod::Telex,
        96,
        HudVisualStyle {
            light_theme: false,
            accent_id: 0,
            lite_mode: false,
        },
    );
    let hud_indigo = render_hud_styled(
        true,
        minkey_core::InputMethod::Telex,
        96,
        HudVisualStyle {
            light_theme: false,
            accent_id: 1,
            lite_mode: false,
        },
    );
    let hud_violet = render_hud_styled(
        true,
        minkey_core::InputMethod::Telex,
        96,
        HudVisualStyle {
            light_theme: false,
            accent_id: 5,
            lite_mode: false,
        },
    );
    assert_ne!(hud_violet.pixels, hud_sapphire.pixels);
    assert_ne!(hud_violet.pixels, hud_indigo.pixels);
}
