use std::sync::{Arc, OnceLock, mpsc};

use minkey_platform_win::{PlatformEvent, PlatformService, SharedState};
use windows::Win32::Foundation::BOOL;
use windows::Win32::System::Console::SetConsoleCtrlHandler;

static CTRL_C_STATE: OnceLock<Arc<SharedState>> = OnceLock::new();

unsafe extern "system" fn console_ctrl_handler(_ctrl_type: u32) -> BOOL {
    if let Some(st) = CTRL_C_STATE.get() {
        st.emit(PlatformEvent::RequestQuit);
    }
    BOOL(1)
}

fn main() {
    println!("==================================================================");
    println!("  MinKey Windows System-Wide IME Daemon (Phase 2 Test Runner)");
    println!("==================================================================");
    println!("🚀 Đã kích hoạt bộ gõ tiếng Việt toàn hệ thống trên Windows!");
    println!("   • Huy hiệu [V] màu xanh Cobalt đã xuất hiện dưới System Tray.");
    println!("   • Phím tắt chuyển Việt / Anh : Ctrl + Shift  hoặc  Alt + Z");
    println!("   • Click chuột trái vào Icon  : Đổi nhanh V <-> E");
    println!("   • Click chuột phải vào Icon  : Mở Menu chọn Telex / VNI / Bảng mã / Thoát");
    println!("⚠️  Lưu ý: Hãy tắt tạm bộ gõ cũ (UniKey/EVKey) để không bị đụng 2 bộ gõ!");
    println!("👉 Mở ngay Notepad, Chrome, Edge hoặc VS Code và gõ thử:");
    println!("   xin chaof tieengs vieetj — window raw function ko vn hnay\n");

    let state = Arc::new(SharedState::default());
    let _ = CTRL_C_STATE.set(Arc::clone(&state));
    unsafe {
        let _ = SetConsoleCtrlHandler(Some(console_ctrl_handler), true);
    }
    let (tx, rx) = mpsc::channel();
    state.subscribe(tx);

    let mut service = PlatformService::start(Arc::clone(&state), true);

    while let Ok(event) = rx.recv() {
        match event {
            PlatformEvent::ModeChanged {
                vietnamese_enabled,
                app_exe,
                hud_point,
            } => {
                let badge = if vietnamese_enabled {
                    "🟢 [VI - Tiếng Việt]"
                } else {
                    "⚪ [EN - Tiếng Anh]"
                };
                println!(
                    "  🔄 Chuyển chế độ -> {badge} | App: {:<18} | Caret HUD: {:?} | Latency: {} µs",
                    if app_exe.is_empty() { "(desktop)" } else { &app_exe },
                    hud_point,
                    state.last_latency_us()
                );
            }
            PlatformEvent::ForegroundAppChanged(app) => {
                if !app.exe_name.is_empty() {
                    println!(
                        "  🪟 Đổi cửa sổ   -> {:<20} | Fullscreen: {:<5} | \"{}\"",
                        app.exe_name,
                        app.is_fullscreen,
                        truncate_str(&app.window_title, 42)
                    );
                }
            }
            PlatformEvent::AiAssistantHotkey => {
                println!("  ✨ Đã nhận phím tắt AI Inline Assistant (Ctrl + Shift + Space)!");
            }
            PlatformEvent::RequestOpenDashboard => {
                println!("  🎛️ Yêu cầu mở Bảng điều khiển MinKey (sẽ tích hợp UI kính mờ ở Giai đoạn 3)!");
            }
            PlatformEvent::HookError { message } => {
                eprintln!("  ❌ Lỗi Hook: {message}");
            }
            PlatformEvent::UpdateAvailableNotification { version, summary, .. } => {
                println!("  ✨ Có bản cập nhật mới v{version}: {summary}");
            }
            PlatformEvent::UpdateNotificationCleared => {}
            PlatformEvent::RequestOpenUpdateDialog => {
                println!("  ⬆️ Yêu cầu mở hộp thoại cập nhật MinKey!");
            }
            PlatformEvent::RequestQuit => {
                println!("\n👋 Đang gỡ Hook an toàn và thoát MinKey...");
                break;
            }
            PlatformEvent::BypassStateChanged { bypassed, reason } => {
                println!("  🎮 Trạng thái Bypass: {bypassed} ({reason:?})");
            }
            PlatformEvent::RequestReinstallHook => {
                println!("  ♻️ Đang làm mới Hook bàn phím...");
                service.reinstall_hook();
            }
            PlatformEvent::HookRecovered {
                reason,
                reinstall_count,
            } => {
                println!("  ✅ Đã phục hồi Hook ({reason}, tổng #{reinstall_count})");
            }
            PlatformEvent::QuickConvertClipboardRequested => {
                println!("  🔄 Yêu cầu chuyển mã nhanh Clipboard!");
            }
            PlatformEvent::SystemThemeChanged { is_light } => {
                println!("  🎨 Giao diện Windows đổi sang: {}", if is_light { "Light" } else { "Dark" });
            }
            PlatformEvent::UiLanguageChanged { is_vi } => {
                println!("  🌐 Ngôn ngữ UI: {}", if is_vi { "VI" } else { "EN" });
            }
            PlatformEvent::TrayQuickAction(action) => {
                println!("  🧰 Tác vụ nhanh từ Tray: {action:?}");
            }
            PlatformEvent::EngineStateUpdated { .. }
            | PlatformEvent::TrayConfigUpdated { .. }
            | PlatformEvent::TypingStatsDelta { .. } => {}
        }
    }

    service.shutdown();
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{head}...")
    } else {
        head
    }
}
