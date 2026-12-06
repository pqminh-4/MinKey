use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock, RwLock, mpsc};
use std::thread::{self, JoinHandle};

use minkey_core::{InputMethod, ToneStyle};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS, CreateBitmap,
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DEFAULT_PITCH,
    DIB_RGB_COLORS, DT_CENTER, DT_NOCLIP, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteDC,
    DeleteObject, DrawTextW, EnumFontFamiliesExW, FF_DONTCARE, FW_BOLD, GetDC, LOGFONTW,
    OUT_TT_PRECIS, ReleaseDC, SelectObject, SetBkMode, SetTextColor, TEXTMETRICW, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NIN_BALLOONUSERCLICK, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, ChangeWindowMessageFilterEx, CreateIconIndirect, CreatePopupMenu, CreateWindowExW,
    DefWindowProcW, DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, GetCursorPos,
    GetMessageW, HICON, ICONINFO, KillTimer, MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED,
    MSG, MSGFLT_ALLOW, PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW,
    SetForegroundWindow, SetTimer, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD, TrackPopupMenu,
    TranslateMessage, UnregisterClassW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CANCELMODE,
    WM_DESTROY, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WM_TIMER, WNDCLASSW,
};
use windows::core::PCWSTR;

use crate::injector::InjectionMode;
use crate::single_instance::{TRAY_WND_CLASS, WM_TRAY_OPEN_DASHBOARD_EXTERNAL};
use crate::state::{PlatformEvent, SharedState};

const WM_TRAY_CALLBACK: u32 = WM_APP + 101;
const WM_TRAY_REFRESH: u32 = WM_APP + 102;
const WM_TRAY_SHUTDOWN: u32 = WM_APP + 103;
const WM_TRAY_REBUILD: u32 = WM_APP + 105;
const WM_TRAY_BALLOON: u32 = WM_APP + 106;
const TRAY_ICON_ID: u32 = 1;
const TRAY_CLICK_TIMER_ID: usize = 10;
const TRAY_RETRY_ADD_TIMER_ID: usize = 11;

// Menu command IDs
const CMD_TOGGLE_VI: usize = 1001;
const CMD_METHOD_TELEX: usize = 1010;
const CMD_METHOD_SIMPLE_TELEX: usize = 1011;
const CMD_METHOD_VNI: usize = 1012;
const CMD_METHOD_VIQR: usize = 1013;
const CMD_METHOD_CUSTOM: usize = 1014;
const CMD_TONE_MODERN: usize = 1020;
const CMD_TONE_TRADITIONAL: usize = 1021;
const CMD_SMART_ENGLISH: usize = 1030;
const CMD_BROWSER_FIX: usize = 1031;
const CMD_OPEN_DASHBOARD: usize = 1040;
const CMD_OPEN_UPDATE: usize = 1041;
const CMD_REINSTALL_HOOK: usize = 1042;
const CMD_QUIT: usize = 1099;

static GLOBAL_TRAY_STATE: RwLock<Option<Arc<SharedState>>> = RwLock::new(None);
static PENDING_UPDATE_INFO: RwLock<Option<(String, String)>> = RwLock::new(None);
static WM_TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static HAS_SEGOE_VARIABLE_DISPLAY: OnceLock<bool> = OnceLock::new();

thread_local! {
    static TRAY_ICON_VI: RefCell<Option<HICON>> = const { RefCell::new(None) };
    static TRAY_ICON_EN: RefCell<Option<HICON>> = const { RefCell::new(None) };
    static TRAY_ICON_ADDED: RefCell<bool> = const { RefCell::new(false) };
    static TRAY_SUPPRESS_NEXT_LUP: RefCell<bool> = const { RefCell::new(false) };
}

/// Runs the native Win32 System Tray icon (`V` / `E` Aurora badge) and right-click quick menu.
pub struct SystemTrayRunner {
    hwnd_raw: Arc<AtomicIsize>,
    stopped: Arc<AtomicBool>,
    event_wakeup: Option<mpsc::Sender<PlatformEvent>>,
    event_handle: Option<JoinHandle<()>>,
    join_handle: Option<JoinHandle<()>>,
}

impl SystemTrayRunner {
    pub fn start(state: Arc<SharedState>) -> Self {
        if let Ok(mut slot) = GLOBAL_TRAY_STATE.write() {
            *slot = Some(Arc::clone(&state));
        }

        let hwnd_raw = Arc::new(AtomicIsize::new(0));
        let hwnd_clone = Arc::clone(&hwnd_raw);
        let stopped = Arc::new(AtomicBool::new(false));
        let stopped_clone = Arc::clone(&stopped);

        // Subscribe to platform events so any hotkey or per-app switch immediately refreshes the Tray Icon!
        let (tx, rx) = mpsc::channel();
        let event_wakeup = tx.clone();
        state.subscribe(tx);
        let hwnd_for_events = Arc::clone(&hwnd_raw);
        let stopped_for_events = Arc::clone(&stopped);
        let event_handle = thread::Builder::new()
            .name("minkey-tray-sync".to_string())
            .spawn(move || {
                while let Ok(ev) = rx.recv() {
                    if stopped_for_events.load(Ordering::Relaxed) {
                        break;
                    }
                    match ev {
                        PlatformEvent::ModeChanged { .. }
                        | PlatformEvent::TrayConfigUpdated { .. }
                        | PlatformEvent::BypassStateChanged { .. } => {
                            let raw = hwnd_for_events.load(Ordering::SeqCst);
                            if raw != 0 {
                                unsafe {
                                    let _ = PostMessageW(
                                        HWND(raw as *mut core::ffi::c_void),
                                        WM_TRAY_REFRESH,
                                        WPARAM(0),
                                        LPARAM(0),
                                    );
                                }
                            }
                        }
                        PlatformEvent::UpdateAvailableNotification {
                            version,
                            summary,
                            silent,
                        } => {
                            if let Ok(mut slot) = PENDING_UPDATE_INFO.write() {
                                *slot = Some((version, summary));
                            }
                            if !silent {
                                let raw = hwnd_for_events.load(Ordering::SeqCst);
                                if raw != 0 {
                                    unsafe {
                                        let _ = PostMessageW(
                                            HWND(raw as *mut core::ffi::c_void),
                                            WM_TRAY_BALLOON,
                                            WPARAM(0),
                                            LPARAM(0),
                                        );
                                    }
                                }
                            }
                        }
                        PlatformEvent::UpdateNotificationCleared => {
                            if let Ok(mut slot) = PENDING_UPDATE_INFO.write() {
                                *slot = None;
                            }
                        }
                        _ => {}
                    }
                }
            })
            .expect("failed to spawn minkey-tray-sync");

        let (ready_tx, ready_rx) = mpsc::sync_channel::<()>(1);
        let join_handle = thread::Builder::new()
            .name("minkey-system-tray".to_string())
            .spawn(move || unsafe {
                let taskbar_msg_w: Vec<u16> = "TaskbarCreated\0".encode_utf16().collect();
                let taskbar_msg = RegisterWindowMessageW(PCWSTR(taskbar_msg_w.as_ptr()));
                WM_TASKBAR_CREATED.store(taskbar_msg, Ordering::SeqCst);

                let hinstance = GetModuleHandleW(None).unwrap_or_default();
                let class_name: Vec<u16> = TRAY_WND_CLASS.encode_utf16().collect();

                let wc = WNDCLASSW {
                    lpfnWndProc: Some(tray_wnd_proc),
                    hInstance: hinstance.into(),
                    lpszClassName: PCWSTR(class_name.as_ptr()),
                    ..Default::default()
                };
                let _ = RegisterClassW(&wc);

                let hwnd = match CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    PCWSTR(class_name.as_ptr()),
                    PCWSTR(class_name.as_ptr()),
                    WINDOW_STYLE(0),
                    0,
                    0,
                    0,
                    0,
                    None,
                    None,
                    hinstance,
                    None,
                ) {
                    Ok(h) => h,
                    Err(_) => {
                        let _ = ready_tx.send(());
                        return;
                    }
                };

                hwnd_clone.store(hwnd.0 as isize, Ordering::SeqCst);

                // Allow Medium-integrity processes (Desktop shortcut clicks AND Explorer `TaskbarCreated`
                // broadcasts on boot/Explorer restart) to reach High-integrity elevated MinKey!
                let _ = ChangeWindowMessageFilterEx(
                    hwnd,
                    WM_TRAY_OPEN_DASHBOARD_EXTERNAL,
                    MSGFLT_ALLOW,
                    None,
                );
                if taskbar_msg != 0 {
                    let _ = ChangeWindowMessageFilterEx(hwnd, taskbar_msg, MSGFLT_ALLOW, None);
                }

                // Initial add (with retry timer if Explorer's taskbar isn't ready yet during Admin logon!)
                let added = refresh_tray_icon_in_tls(hwnd, &state, true);
                if !added {
                    let _ = SetTimer(hwnd, TRAY_RETRY_ADD_TIMER_ID, 1500, None);
                }
                let _ = ready_tx.send(());

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                let _ = KillTimer(hwnd, TRAY_CLICK_TIMER_ID);
                let _ = KillTimer(hwnd, TRAY_RETRY_ADD_TIMER_ID);
                remove_tray_icon(hwnd);
                TRAY_ICON_VI.with(|cell| {
                    if let Some(ic) = cell.borrow_mut().take() {
                        let _ = DestroyIcon(ic);
                    }
                });
                TRAY_ICON_EN.with(|cell| {
                    if let Some(ic) = cell.borrow_mut().take() {
                        let _ = DestroyIcon(ic);
                    }
                });
                TRAY_ICON_ADDED.with(|c| *c.borrow_mut() = false);
                let _ = UnregisterClassW(PCWSTR(class_name.as_ptr()), hinstance);
                stopped_clone.store(true, Ordering::SeqCst);
            })
            .expect("failed to spawn minkey-system-tray");

        let _ = ready_rx.recv();

        Self {
            hwnd_raw,
            stopped,
            event_wakeup: Some(event_wakeup),
            event_handle: Some(event_handle),
            join_handle: Some(join_handle),
        }
    }

    pub fn stop(&mut self) {
        self.stopped.store(true, Ordering::SeqCst);
        if let Some(tx) = self.event_wakeup.take() {
            let _ = tx.send(PlatformEvent::RequestQuit);
        }
        if let Some(eh) = self.event_handle.take() {
            let _ = eh.join();
        }
        let raw = self.hwnd_raw.swap(0, Ordering::SeqCst);
        if raw != 0 {
            let hwnd = HWND(raw as *mut core::ffi::c_void);
            unsafe {
                // Cancel any open `TrackPopupMenu` modal loop FIRST so `WM_TRAY_SHUTDOWN` never deadlocks!
                let _ = PostMessageW(hwnd, WM_CANCELMODE, WPARAM(0), LPARAM(0));
                let _ = PostMessageW(hwnd, WM_TRAY_SHUTDOWN, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(h) = self.join_handle.take() {
            let _ = h.join();
        }
        if let Ok(mut slot) = GLOBAL_TRAY_STATE.write() {
            *slot = None;
        }
        if let Ok(mut upd) = PENDING_UPDATE_INFO.write() {
            *upd = None;
        }
    }
}

impl Drop for SystemTrayRunner {
    fn drop(&mut self) {
        self.stop();
    }
}

fn truncate_utf16_no_split_surrogate(s: &str, max_units: usize) -> Vec<u16> {
    let mut out = Vec::with_capacity(max_units.min(s.len()));
    let mut buf = [0u16; 2];
    for ch in s.chars() {
        let encoded = ch.encode_utf16(&mut buf);
        if out.len() + encoded.len() > max_units {
            break;
        }
        out.extend_from_slice(encoded);
    }
    out
}

unsafe fn get_or_create_cached_badge_hicon(vietnamese: bool) -> Option<HICON> {
    let slot = if vietnamese {
        &TRAY_ICON_VI
    } else {
        &TRAY_ICON_EN
    };
    slot.with(|cell| {
        if let Some(existing) = *cell.borrow() {
            return Some(existing);
        }
        let created = unsafe { create_badge_hicon(vietnamese) };
        *cell.borrow_mut() = created;
        created
    })
}

unsafe fn refresh_tray_icon_in_tls(hwnd: HWND, state: &SharedState, force_add: bool) -> bool {
    let already_added = TRAY_ICON_ADDED.with(|c| *c.borrow());
    let ok = unsafe { add_or_update_tray_icon(hwnd, state, force_add || !already_added) };
    if ok {
        TRAY_ICON_ADDED.with(|c| *c.borrow_mut() = true);
    }
    ok
}

unsafe fn add_or_update_tray_icon(
    hwnd: HWND,
    state: &SharedState,
    is_initial_add: bool,
) -> bool {
    let cfg = state.engine_config();
    let badge_icon = unsafe { get_or_create_cached_badge_hicon(cfg.vietnamese_enabled) };

    let method_label = match cfg.input_method {
        InputMethod::Telex => "Telex",
        InputMethod::SimpleTelex => "Simple Telex",
        InputMethod::Vni => "VNI",
        InputMethod::Viqr => "VIQR",
        InputMethod::Custom => "Custom",
    };
    let mode_str = if let Some(bypass) = state.bypass_reason() {
        format!("MinKey — Tạm ngắt Hook ({bypass})\nClick phải để làm mới hoặc đổi quy tắc")
    } else if cfg.vietnamese_enabled {
        format!("MinKey by Quốc Minh — Tiếng Việt ({method_label})\nCtrl+Shift hoặc Alt+Z để chuyển")
    } else {
        "MinKey by Quốc Minh — Tiếng Anh (EN)\nCtrl+Shift hoặc Alt+Z để chuyển".to_string()
    };

    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ICON_ID,
        uFlags: NIF_MESSAGE
            | NIF_TIP
            | if badge_icon.is_some() {
                NIF_ICON
            } else {
                Default::default()
            },
        uCallbackMessage: WM_TRAY_CALLBACK,
        hIcon: badge_icon.unwrap_or_default(),
        ..Default::default()
    };

    let tip_utf16 = truncate_utf16_no_split_surrogate(&mode_str, 127);
    nid.szTip[..tip_utf16.len()].copy_from_slice(&tip_utf16);

    unsafe {
        let primary =
            Shell_NotifyIconW(if is_initial_add { NIM_ADD } else { NIM_MODIFY }, &nid).as_bool();
        if !primary && !is_initial_add {
            // If `NIM_MODIFY` failed (e.g. Explorer restarted or initial add missed), seamlessly fall back to `NIM_ADD`!
            Shell_NotifyIconW(NIM_ADD, &nid).as_bool()
        } else {
            primary
        }
    }
}

unsafe fn show_update_balloon(hwnd: HWND) {
    let info = PENDING_UPDATE_INFO
        .read()
        .ok()
        .and_then(|g| g.clone());
    let Some((version, summary)) = info else {
        return;
    };

    let title = format!("MinKey có phiên bản mới v{version}");
    let body = if summary.trim().is_empty() {
        "Nhấn vào thông báo này để xem thay đổi và tự động cập nhật ngay.".to_string()
    } else {
        format!("{summary}\nNhấn vào đây để cập nhật ngay!")
    };

    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ICON_ID,
        uFlags: NIF_INFO,
        dwInfoFlags: NIIF_INFO,
        ..Default::default()
    };

    let title_u16 = truncate_utf16_no_split_surrogate(&title, 63);
    nid.szInfoTitle[..title_u16.len()].copy_from_slice(&title_u16);

    let body_u16 = truncate_utf16_no_split_surrogate(&body, 255);
    nid.szInfo[..body_u16.len()].copy_from_slice(&body_u16);

    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
    }
}

unsafe fn remove_tray_icon(hwnd: HWND) {
    let nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ICON_ID,
        ..Default::default()
    };
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let taskbar_created = WM_TASKBAR_CREATED.load(Ordering::Relaxed);
    if taskbar_created != 0 && msg == taskbar_created {
        unsafe {
            let _ = PostMessageW(hwnd, WM_TRAY_REBUILD, WPARAM(0), LPARAM(0));
        }
        return LRESULT(0);
    }

    match msg {
        WM_TRAY_REFRESH => {
            if let Some(state) = GLOBAL_TRAY_STATE.read().ok().and_then(|g| g.as_ref().cloned()) {
                let ok = unsafe { refresh_tray_icon_in_tls(hwnd, &state, false) };
                if !ok {
                    unsafe {
                        let _ = SetTimer(hwnd, TRAY_RETRY_ADD_TIMER_ID, 1500, None);
                    }
                }
            }
            LRESULT(0)
        }
        WM_TRAY_REBUILD => {
            if let Some(state) = GLOBAL_TRAY_STATE.read().ok().and_then(|g| g.as_ref().cloned()) {
                let ok = unsafe { refresh_tray_icon_in_tls(hwnd, &state, true) };
                if ok {
                    unsafe {
                        let _ = KillTimer(hwnd, TRAY_RETRY_ADD_TIMER_ID);
                    }
                } else {
                    unsafe {
                        let _ = SetTimer(hwnd, TRAY_RETRY_ADD_TIMER_ID, 1500, None);
                    }
                }
            }
            LRESULT(0)
        }
        WM_TRAY_BALLOON => {
            unsafe { show_update_balloon(hwnd) };
            LRESULT(0)
        }
        WM_TRAY_SHUTDOWN => {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TRAY_CLICK_TIMER_ID {
                unsafe {
                    let _ = KillTimer(hwnd, TRAY_CLICK_TIMER_ID);
                }
                if let Some(state) = GLOBAL_TRAY_STATE.read().ok().and_then(|g| g.as_ref().cloned())
                {
                    state.toggle_vietnamese_mode();
                }
            } else if wparam.0 == TRAY_RETRY_ADD_TIMER_ID
                && let Some(state) = GLOBAL_TRAY_STATE.read().ok().and_then(|g| g.as_ref().cloned())
                && unsafe { refresh_tray_icon_in_tls(hwnd, &state, true) }
            {
                unsafe {
                    let _ = KillTimer(hwnd, TRAY_RETRY_ADD_TIMER_ID);
                }
            }
            LRESULT(0)
        }
        WM_TRAY_OPEN_DASHBOARD_EXTERNAL => {
            if let Ok(guard) = GLOBAL_TRAY_STATE.read()
                && let Some(state) = guard.as_ref()
            {
                state.emit(PlatformEvent::RequestOpenDashboard);
            }
            LRESULT(0)
        }
        WM_TRAY_CALLBACK => {
            let mouse_msg = (lparam.0 & 0xFFFF) as u32;
            let state_opt = GLOBAL_TRAY_STATE
                .read()
                .ok()
                .and_then(|g| g.as_ref().cloned());

            if let Some(state) = state_opt {
                match mouse_msg {
                    WM_LBUTTONUP => {
                        // Suppress the trailing `WM_LBUTTONUP` right after `WM_LBUTTONDBLCLK`, and
                        // debounce single-click toggle by `GetDoubleClickTime()` so double-clicking
                        // to open Dashboard never toggles VI/EN twice!
                        let suppressed = TRAY_SUPPRESS_NEXT_LUP.with(|c| {
                            let v = *c.borrow();
                            *c.borrow_mut() = false;
                            v
                        });
                        if !suppressed {
                            let dbl_ms = unsafe { GetDoubleClickTime() }.clamp(180, 400);
                            unsafe {
                                let _ = SetTimer(hwnd, TRAY_CLICK_TIMER_ID, dbl_ms, None);
                            }
                        }
                    }
                    WM_LBUTTONDBLCLK => {
                        unsafe {
                            let _ = KillTimer(hwnd, TRAY_CLICK_TIMER_ID);
                        }
                        TRAY_SUPPRESS_NEXT_LUP.with(|c| *c.borrow_mut() = true);
                        state.emit(PlatformEvent::RequestOpenDashboard);
                    }
                    WM_RBUTTONUP => {
                        unsafe { show_context_menu(hwnd, &state) };
                    }
                    NIN_BALLOONUSERCLICK => {
                        state.emit(PlatformEvent::RequestOpenUpdateDialog);
                    }
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe fn show_context_menu(hwnd: HWND, state: &SharedState) {
    let Ok(hmenu) = (unsafe { CreatePopupMenu() }) else {
        return;
    };

    let cfg = state.engine_config();
    let plat = state.platform_settings();

    let add_item = |id: usize, text: &str, checked: bool| {
        let wide: Vec<u16> = format!("{text}\0").encode_utf16().collect();
        let flags = MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED };
        unsafe {
            let _ = AppendMenuW(hmenu, flags, id, PCWSTR(wide.as_ptr()));
        }
    };
    let add_sep = || unsafe {
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);
    };

    if let Some((ver, _)) = PENDING_UPDATE_INFO.read().ok().and_then(|g| g.clone()) {
        add_item(
            CMD_OPEN_UPDATE,
            &format!("✨ Cập nhật lên MinKey v{ver}..."),
            false,
        );
        add_sep();
    }

    add_item(
        CMD_TOGGLE_VI,
        "Bật gõ Tiếng Việt (Ctrl+Shift / Alt+Z)",
        cfg.vietnamese_enabled,
    );
    add_sep();
    add_item(
        CMD_METHOD_TELEX,
        "Kiểu gõ Telex",
        cfg.input_method == InputMethod::Telex,
    );
    add_item(
        CMD_METHOD_SIMPLE_TELEX,
        "Kiểu gõ Simple Telex",
        cfg.input_method == InputMethod::SimpleTelex,
    );
    add_item(
        CMD_METHOD_VNI,
        "Kiểu gõ VNI",
        cfg.input_method == InputMethod::Vni,
    );
    add_item(
        CMD_METHOD_VIQR,
        "Kiểu gõ VIQR",
        cfg.input_method == InputMethod::Viqr,
    );
    add_item(
        CMD_METHOD_CUSTOM,
        "Kiểu gõ Tự định nghĩa (Custom)",
        cfg.input_method == InputMethod::Custom,
    );
    add_sep();
    add_item(
        CMD_TONE_MODERN,
        "Đặt dấu chuẩn mới (hoà, thuỷ)",
        cfg.tone_style == ToneStyle::Modern,
    );
    add_item(
        CMD_TONE_TRADITIONAL,
        "Đặt dấu chuẩn cũ (hòa, thủy)",
        cfg.tone_style == ToneStyle::Traditional,
    );
    add_sep();
    add_item(
        CMD_SMART_ENGLISH,
        "Tự khôi phục từ Tiếng Anh",
        cfg.smart_english_restore,
    );
    add_item(
        CMD_BROWSER_FIX,
        "Sửa lỗi gợi ý thanh địa chỉ trình duyệt",
        plat.injection_mode != InjectionMode::FastAtomic,
    );
    add_sep();
    add_item(
        CMD_REINSTALL_HOOK,
        "Làm mới bộ gõ (Khởi động lại Hook)",
        false,
    );
    add_item(CMD_OPEN_DASHBOARD, "Mở Bảng điều khiển MinKey...", false);
    add_item(CMD_QUIT, "Thoát MinKey", false);

    let mut pt = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let selected = TrackPopupMenu(
            hmenu,
            TPM_BOTTOMALIGN | TPM_LEFTALIGN | TPM_RETURNCMD,
            pt.x,
            pt.y,
            0,
            hwnd,
            None,
        );
        let _ = DestroyMenu(hmenu);
        // Required per Microsoft KB135788 so subsequent tray right-clicks dismiss reliably
        let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));

        let cmd = selected.0 as usize;
        match cmd {
            CMD_TOGGLE_VI => {
                let mut c = state.engine_config();
                c.vietnamese_enabled = !c.vietnamese_enabled;
                state.update_engine_config_from_tray(c);
            }
            CMD_METHOD_TELEX => {
                let mut c = state.engine_config();
                c.input_method = InputMethod::Telex;
                state.update_engine_config_from_tray(c);
            }
            CMD_METHOD_SIMPLE_TELEX => {
                let mut c = state.engine_config();
                c.input_method = InputMethod::SimpleTelex;
                state.update_engine_config_from_tray(c);
            }
            CMD_METHOD_VNI => {
                let mut c = state.engine_config();
                c.input_method = InputMethod::Vni;
                state.update_engine_config_from_tray(c);
            }
            CMD_METHOD_VIQR => {
                let mut c = state.engine_config();
                c.input_method = InputMethod::Viqr;
                state.update_engine_config_from_tray(c);
            }
            CMD_METHOD_CUSTOM => {
                let mut c = state.engine_config();
                c.input_method = InputMethod::Custom;
                state.update_engine_config_from_tray(c);
            }
            CMD_TONE_MODERN => {
                let mut c = state.engine_config();
                c.tone_style = ToneStyle::Modern;
                state.update_engine_config_from_tray(c);
            }
            CMD_TONE_TRADITIONAL => {
                let mut c = state.engine_config();
                c.tone_style = ToneStyle::Traditional;
                state.update_engine_config_from_tray(c);
            }
            CMD_SMART_ENGLISH => {
                let mut c = state.engine_config();
                c.smart_english_restore = !c.smart_english_restore;
                state.update_engine_config_from_tray(c);
            }
            CMD_BROWSER_FIX => {
                let mut p = state.platform_settings();
                p.injection_mode = if p.injection_mode == InjectionMode::FastAtomic {
                    InjectionMode::Auto
                } else {
                    InjectionMode::FastAtomic
                };
                state.update_platform_settings_from_tray(p);
            }
            CMD_REINSTALL_HOOK => {
                state.emit(PlatformEvent::RequestReinstallHook);
            }
            CMD_OPEN_DASHBOARD => {
                state.emit(PlatformEvent::RequestOpenDashboard);
            }
            CMD_OPEN_UPDATE => {
                state.emit(PlatformEvent::RequestOpenUpdateDialog);
            }
            CMD_QUIT => {
                state.emit(PlatformEvent::RequestQuit);
                let _ = PostMessageW(hwnd, WM_TRAY_SHUTDOWN, WPARAM(0), LPARAM(0));
            }
            _ => {}
        }
    }
}

/// Renders a crisp 4x-supersampled Glass Keycap squircle badge (`V` in Aurora Indigo-Cyan, `E` in Obsidian Slate)
/// with TrueType `Segoe UI Variable Display` typography. Returns premultiplied BGRA pixels (`size * size`).
pub fn render_tray_badge_bgra(vietnamese: bool, size: i32) -> Vec<u32> {
    let size = size.clamp(16, 128);
    let ss: i32 = 4;
    let hi = (size * ss) as usize;
    let hi_f = hi as f32;

    // 1. Rasterize ultra-sharp TrueType 'V' or 'E' glyph mask at 4x resolution via Win32 GDI
    let glyph_text = if vietnamese { "V" } else { "E" };
    let glyph_alpha = unsafe { rasterize_tray_glyph_alpha(glyph_text, hi as i32) };

    // 2. Render 4x supersampled Frosted Aurora Glass Keycap matching MinKey's official icon
    let mut hi_rgba = vec![[0.0_f32; 4]; hi * hi];
    let half = hi_f * 0.465;
    let cx = hi_f * 0.5;
    let cy = hi_f * 0.5;
    let exp = 4.5_f32;

    // Inner frosted glass keycap bounds (matching Mẫu 1's iconic tactile inset keycap)
    let key_half = hi_f * 0.345;
    let key_r = hi_f * 0.085;

    for y in 0..hi {
        let py = y as f32 + 0.5;
        let dy_n = (py - cy).abs() / half;
        let ty = py / hi_f;
        let k_dy = (py - cy).abs() - (key_half - key_r);

        for x in 0..hi {
            let px = x as f32 + 0.5;
            let dx_n = (px - cx).abs() / half;
            let tx = px / hi_f;

            // Outer superellipse squircle SDF (n = 4.5)
            let super_val = (dx_n.powf(exp) + dy_n.powf(exp)).powf(1.0 / exp);
            let outer_dist = (super_val - 1.0) * half;
            if outer_dist > 1.5 {
                continue;
            }
            let outer_a = ((1.2 - outer_dist) / 2.4).clamp(0.0, 1.0);

            // Diagonal backdrop gradient
            let diag = (tx * 0.55 + ty * 0.45).clamp(0.0, 1.0);
            let (mut r, mut g, mut b) = if vietnamese {
                // Royal Indigo (#3B2FC9) -> Violet (#6366F1) -> Cyber Cyan (#06B6D4)
                if diag < 0.5 {
                    let t = diag * 2.0;
                    (
                        59.0 + (99.0 - 59.0) * t,
                        47.0 + (102.0 - 47.0) * t,
                        201.0 + (241.0 - 201.0) * t,
                    )
                } else {
                    let t = (diag - 0.5) * 2.0;
                    (
                        99.0 + (6.0 - 99.0) * t,
                        102.0 + (182.0 - 102.0) * t,
                        241.0 + (212.0 - 241.0) * t,
                    )
                }
            } else {
                // Sleek Obsidian Slate (#334155 -> #0F172A)
                (
                    52.0 + (15.0 - 52.0) * diag,
                    65.0 + (23.0 - 65.0) * diag,
                    86.0 + (42.0 - 86.0) * diag,
                )
            };

            // Subtle outer glass rim highlight
            if outer_dist > -hi_f * 0.032 {
                let rim_t = ((outer_dist + hi_f * 0.032) / (hi_f * 0.032)).clamp(0.0, 1.0);
                let top_bias = (1.0 - ty * 0.65).clamp(0.2, 1.0);
                let boost = rim_t * top_bias * if vietnamese { 58.0 } else { 42.0 };
                r = (r + boost).min(255.0);
                g = (g + boost).min(255.0);
                b = (b + boost * 1.1).min(255.0);
            }

            // Inner sculpted frosted glass keycap layer
            let k_dx = (px - cx).abs() - (key_half - key_r);
            let key_dist = k_dx.max(0.0).hypot(k_dy.max(0.0)) + k_dx.max(k_dy).min(0.0) - key_r;
            if key_dist < 2.0 {
                let key_a = ((1.5 - key_dist) / 3.0).clamp(0.0, 1.0);
                // Translucent frosted glass tint over the Aurora / Obsidian backdrop
                let frost = if vietnamese {
                    0.22 + 0.10 * (1.0 - ty)
                } else {
                    0.12 + 0.07 * (1.0 - ty)
                };
                let fr = if vietnamese { 232.0 } else { 203.0 };
                let fg = if vietnamese { 238.0 } else { 213.0 };
                let fb = if vietnamese { 255.0 } else { 225.0 };
                let blend = key_a * frost;
                r = r * (1.0 - blend) + fr * blend;
                g = g * (1.0 - blend) + fg * blend;
                b = b * (1.0 - blend) + fb * blend;

                // Crisp specular keycap rim bevel
                let bevel_w = hi_f * 0.028;
                if key_dist > -bevel_w {
                    let bt = 1.0 - (key_dist.abs() / bevel_w).clamp(0.0, 1.0);
                    let spec = bt * key_a * if ty < 0.5 { 0.58 } else { 0.28 };
                    r = r * (1.0 - spec) + 255.0 * spec;
                    g = g * (1.0 - spec) + 255.0 * spec;
                    b = b * (1.0 - spec) + 255.0 * spec;
                }
            }

            // Soft drop shadow beneath glyph (offset down by ~2.5% of hi)
            let sh_off = (hi as f32 * 0.028).round() as usize;
            if y >= sh_off {
                let sh_a = glyph_alpha[(y - sh_off) * hi + x];
                if sh_a > 0.01 {
                    let dim = 1.0 - sh_a * 0.34;
                    r *= dim;
                    g *= dim;
                    b *= dim;
                }
            }

            // Foreground crisp TrueType glyph ('V' pure white, 'E' cool luminous slate-white)
            let ga = glyph_alpha[y * hi + x];
            if ga > 0.004 {
                let (gr, gg, gb) = if vietnamese {
                    (255.0, 255.0, 255.0)
                } else {
                    (226.0, 232.0, 240.0)
                };
                r = r * (1.0 - ga) + gr * ga;
                g = g * (1.0 - ga) + gg * ga;
                b = b * (1.0 - ga) + gb * ga;
            }

            // Store premultiplied float RGBA
            hi_rgba[y * hi + x] = [r * outer_a, g * outer_a, b * outer_a, outer_a];
        }
    }

    // 3. Downsample 4x4 supersampled blocks cleanly to target `size x size` premultiplied BGRA
    let out_size = size as usize;
    let mut out = vec![0u32; out_size * out_size];
    let inv = 1.0 / ((ss * ss) as f32);
    for oy in 0..out_size {
        for ox in 0..out_size {
            let mut sr = 0.0_f32;
            let mut sg = 0.0_f32;
            let mut sb = 0.0_f32;
            let mut sa = 0.0_f32;
            for sy in 0..(ss as usize) {
                let row = (oy * (ss as usize) + sy) * hi;
                for sx in 0..(ss as usize) {
                    let p = hi_rgba[row + ox * (ss as usize) + sx];
                    sr += p[0];
                    sg += p[1];
                    sb += p[2];
                    sa += p[3];
                }
            }
            let a = ((sa * inv * 255.0).round() as u32).min(255);
            let pr = ((sr * inv).round() as u32).min(a);
            let pg = ((sg * inv).round() as u32).min(a);
            let pb = ((sb * inv).round() as u32).min(a);
            out[oy * out_size + ox] = (a << 24) | (pr << 16) | (pg << 8) | pb;
        }
    }
    out
}

unsafe fn rasterize_tray_glyph_alpha(text: &str, hi_size: i32) -> Vec<f32> {
    let mut alpha = vec![0.0_f32; (hi_size * hi_size) as usize];
    let screen_dc = unsafe { GetDC(None) };
    let mem_dc = unsafe { CreateCompatibleDC(screen_dc) };
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: hi_size,
            biHeight: -hi_size,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut bits_ptr: *mut core::ffi::c_void = core::ptr::null_mut();
    let Ok(hbm) = (unsafe { CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0) })
    else {
        unsafe {
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(None, screen_dc);
        }
        return alpha;
    };

    if bits_ptr.is_null() {
        unsafe {
            let _ = DeleteObject(hbm);
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(None, screen_dc);
        }
        return alpha;
    }

    let old_bm = unsafe { SelectObject(mem_dc, hbm) };
    let font_h = -((hi_size as f32 * 0.62).round() as i32);
    let face_name = if is_segoe_variable_installed() {
        "Segoe UI Variable Display\0"
    } else {
        "Segoe UI\0"
    };
    let face_wide: Vec<u16> = face_name.encode_utf16().collect();
    let hfont = unsafe {
        CreateFontW(
            font_h,
            0,
            0,
            0,
            FW_BOLD.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            OUT_TT_PRECIS.0 as u32,
            CLIP_DEFAULT_PRECIS.0 as u32,
            ANTIALIASED_QUALITY.0 as u32,
            (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
            PCWSTR(face_wide.as_ptr()),
        )
    };

    let old_font = unsafe { SelectObject(mem_dc, hfont) };
    unsafe {
        let _ = SetBkMode(mem_dc, TRANSPARENT);
        let _ = SetTextColor(mem_dc, COLORREF(0x00FF_FFFF));
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let mut rc = RECT {
            left: 0,
            top: -(hi_size / 36),
            right: hi_size,
            bottom: hi_size,
        };
        let _ = DrawTextW(
            mem_dc,
            &mut wide,
            &mut rc,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_NOCLIP,
        );
    }

    let pixels = unsafe {
        std::slice::from_raw_parts(bits_ptr as *const u32, (hi_size * hi_size) as usize)
    };
    for (dst, &px) in alpha.iter_mut().zip(pixels.iter()) {
        // White text on black DIB -> luminance equals crisp AA coverage
        let r = ((px >> 16) & 0xFF) as f32;
        let g = ((px >> 8) & 0xFF) as f32;
        let b = (px & 0xFF) as f32;
        *dst = ((r + g + b) / (3.0 * 255.0)).clamp(0.0, 1.0);
    }

    unsafe {
        SelectObject(mem_dc, old_font);
        SelectObject(mem_dc, old_bm);
        let _ = DeleteObject(hfont);
        let _ = DeleteObject(hbm);
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);
    }
    alpha
}

/// Converts the 4x-supersampled Glass Keycap badge into a native Win32 32-bit ARGB `HICON`.
unsafe fn create_badge_hicon(vietnamese: bool) -> Option<HICON> {
    const SIZE: i32 = 32;
    let rendered = render_tray_badge_bgra(vietnamese, SIZE);

    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIZE,
            biHeight: -SIZE, // top-down DIB
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut bits_ptr: *mut core::ffi::c_void = core::ptr::null_mut();
    let Ok(hbm_color) =
        (unsafe { CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0) })
    else {
        return None;
    };

    if bits_ptr.is_null() {
        unsafe {
            let _ = DeleteObject(hbm_color);
        }
        return None;
    }

    let pixels = unsafe {
        std::slice::from_raw_parts_mut(bits_ptr as *mut u32, (SIZE * SIZE) as usize)
    };
    pixels.copy_from_slice(&rendered);

    let mask_bytes = [0u8; (SIZE * SIZE / 8) as usize];
    let hbm_mask = unsafe { CreateBitmap(SIZE, SIZE, 1, 1, Some(mask_bytes.as_ptr().cast())) };

    let icon_info = ICONINFO {
        fIcon: true.into(),
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: hbm_mask,
        hbmColor: hbm_color,
    };

    let hicon = unsafe { CreateIconIndirect(&icon_info).ok() };
    unsafe {
        let _ = DeleteObject(hbm_color);
        if !hbm_mask.is_invalid() {
            let _ = DeleteObject(hbm_mask);
        }
    }
    hicon
}

pub(crate) fn is_segoe_variable_installed() -> bool {
    *HAS_SEGOE_VARIABLE_DISPLAY.get_or_init(|| unsafe {
        extern "system" fn enum_cb(
            _lf: *const LOGFONTW,
            _tm: *const TEXTMETRICW,
            _font_type: u32,
            lparam: LPARAM,
        ) -> i32 {
            let found = lparam.0 as *mut bool;
            if !found.is_null() {
                unsafe {
                    *found = true;
                }
            }
            0 // stop enumeration on first match
        }

        let mut lf = LOGFONTW {
            lfCharSet: DEFAULT_CHARSET,
            ..Default::default()
        };
        let face: Vec<u16> = "Segoe UI Variable Display\0".encode_utf16().collect();
        let copy_len = face.len().min(lf.lfFaceName.len());
        lf.lfFaceName[..copy_len].copy_from_slice(&face[..copy_len]);

        let mut found = false;
        let hdc = GetDC(None);
        let _ = EnumFontFamiliesExW(
            hdc,
            &lf,
            Some(enum_cb),
            LPARAM((&mut found as *mut bool) as isize),
            0,
        );
        let _ = ReleaseDC(None, hdc);
        found
    })
}
