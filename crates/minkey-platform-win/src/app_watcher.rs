use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, RwLock};
use std::thread::{self, JoinHandle};

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::System::Threading::{
    GetCurrentThreadId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::Accessibility::{
    AccessibleObjectFromWindow, HWINEVENTHOOK, IAccessible, SetWinEventHook, UnhookWinEvent,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, EVENT_SYSTEM_FOREGROUND, GUITHREADINFO, GetCursorPos, GetDesktopWindow,
    GetForegroundWindow, GetGUIThreadInfo, GetMessageW, GetSystemMetrics, GetWindowRect,
    GetWindowTextW, GetWindowThreadProcessId, MSG, OBJID_CARET, PostThreadMessageW, SM_CXSCREEN,
    SM_CYSCREEN, TranslateMessage, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_QUIT,
};
use windows::core::{PWSTR, VARIANT};

use crate::state::SharedState;

static GLOBAL_WATCHER_STATE: RwLock<Option<Arc<SharedState>>> = RwLock::new(None);

/// Metadata about the currently focused Windows application.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ForegroundAppInfo {
    pub hwnd: isize,
    pub pid: u32,
    /// Lowercase executable basename (e.g. `"chrome.exe"`, `"code.exe"`, `"notepad.exe"`).
    pub exe_name: String,
    /// Full executable image path on disk.
    pub exe_path: String,
    /// Active window title.
    pub window_title: String,
    /// Whether the window occupies the full primary screen (Game / Presentation mode).
    pub is_fullscreen: bool,
}

/// Per-application smart behavior rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AppInputRule {
    /// Remember the last `VI` or `EN` mode the user chose inside this specific app.
    #[default]
    RememberLast,
    /// Always switch to Vietnamese (`VI`) when entering this app.
    ForceVietnamese,
    /// Always switch to English (`EN`) when entering this app.
    ForceEnglish,
    /// Completely bypass MinKey processing (Game / Anti-Cheat / Terminal raw mode).
    BypassHook,
}

/// Queries metadata about the currently active foreground window.
pub fn query_foreground_app() -> Option<ForegroundAppInfo> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        Some(inspect_hwnd(hwnd))
    }
}

unsafe fn inspect_hwnd(hwnd: HWND) -> ForegroundAppInfo {
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }

    let mut exe_path = String::new();
    let mut exe_name = String::new();

    if pid != 0
        && let Ok(proc_handle) =
            unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
    {
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        if unsafe {
            QueryFullProcessImageNameW(
                proc_handle,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            )
        }
        .is_ok()
        {
            exe_path = String::from_utf16_lossy(&buf[..len as usize]);
            if let Some(name) = Path::new(&exe_path).file_name().and_then(|s| s.to_str()) {
                exe_name = name.to_ascii_lowercase();
            }
        }
        let _ = unsafe { CloseHandle(proc_handle) };
    }

    let mut title_buf = [0u16; 256];
    let title_len = unsafe { GetWindowTextW(hwnd, &mut title_buf) };
    let window_title = if title_len > 0 {
        String::from_utf16_lossy(&title_buf[..title_len as usize])
    } else {
        String::new()
    };

    let is_fullscreen = unsafe { check_is_fullscreen(hwnd, &exe_name) };

    ForegroundAppInfo {
        hwnd: hwnd.0 as isize,
        pid,
        exe_name,
        exe_path,
        window_title,
        is_fullscreen,
    }
}

unsafe fn check_is_fullscreen(hwnd: HWND, exe_name: &str) -> bool {
    if matches!(exe_name, "explorer.exe" | "") {
        return false;
    }
    let desktop = unsafe { GetDesktopWindow() };
    if hwnd == desktop {
        return false;
    }
    let mut rect = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() {
        return false;
    }
    let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let screen_h = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    screen_w > 0
        && screen_h > 0
        && rect.left <= 0
        && rect.top <= 0
        && (rect.right - rect.left) >= screen_w
        && (rect.bottom - rect.top) >= screen_h
}

/// Locates the best screen `(x, y)` coordinates near the active text caret (or mouse cursor fallback)
/// across multi-monitor setups, using 3 tiers:
/// 1. Win32 `GetGUIThreadInfo` (Notepad, Win32, Office)
/// 2. Active Accessibility `OBJID_CARET` (`IAccessible::accLocation` — Chrome, Edge, VS Code, Firefox, Discord!)
/// 3. Mouse cursor fallback, clamped cleanly inside the target monitor's `rcWork`!
pub fn query_caret_or_cursor_point() -> (i32, i32) {
    unsafe {
        let fg = GetForegroundWindow();
        if !fg.0.is_null() {
            // Tier 1: Fast Win32 GUIThreadInfo caret
            let thread_id = GetWindowThreadProcessId(fg, None);
            let mut gui_info = GUITHREADINFO {
                cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            if GetGUIThreadInfo(thread_id, &mut gui_info).is_ok() {
                let caret_hwnd = if !gui_info.hwndCaret.0.is_null() {
                    gui_info.hwndCaret
                } else {
                    gui_info.hwndFocus
                };
                if !caret_hwnd.0.is_null()
                    && (gui_info.rcCaret.right > 0 || gui_info.rcCaret.bottom > 0)
                {
                    let mut pt = POINT {
                        x: gui_info.rcCaret.right,
                        y: gui_info.rcCaret.top,
                    };
                    if ClientToScreen(caret_hwnd, &mut pt).as_bool() && (pt.x != 0 || pt.y != 0) {
                        return clamp_hud_to_monitor(pt.x + 8, pt.y - 38);
                    }
                }
            }

            // Tier 2: MSAA `OBJID_CARET` (`oleacc.dll`) for Chromium / Electron / Firefox!
            let mut acc_ptr: *mut core::ffi::c_void = core::ptr::null_mut();
            if AccessibleObjectFromWindow(
                fg,
                OBJID_CARET.0 as u32,
                &<IAccessible as windows::core::Interface>::IID,
                &mut acc_ptr,
            )
            .is_ok()
                && !acc_ptr.is_null()
            {
                let accessible: IAccessible = windows::core::Interface::from_raw(acc_ptr);
                let mut px = 0i32;
                let mut py = 0i32;
                let mut pw = 0i32;
                let mut ph = 0i32;
                let var_self = VARIANT::from(0i32); // CHILDID_SELF = 0 (`VT_I4` = 0)
                if accessible
                    .accLocation(&mut px, &mut py, &mut pw, &mut ph, &var_self)
                    .is_ok()
                    && (px != 0 || py != 0)
                {
                    return clamp_hud_to_monitor(px + pw + 8, py - 38);
                }
            }
        }

        // Tier 3: Mouse cursor position fallback
        let mut cursor = POINT::default();
        let _ = GetCursorPos(&mut cursor);
        clamp_hud_to_monitor(cursor.x + 14, cursor.y - 38)
    }
}

/// Clamps the Spatial Glass HUD window `(x, y)` inside the nearest monitor's work area (`rcWork`),
/// supporting negative coordinates on multi-monitor desktops!
pub fn clamp_hud_to_monitor(x: i32, y: i32) -> (i32, i32) {
    const HUD_W: i32 = 224;
    const HUD_H: i32 = 72;
    unsafe {
        let hmon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            let work = mi.rcWork;
            let cx = x.clamp(work.left + 8, (work.right - HUD_W - 8).max(work.left + 8));
            let cy = if y < work.top + 8 {
                // If caret is at the very top edge of screen, flip HUD below the caret!
                (y + 64).min(work.bottom - HUD_H - 8)
            } else {
                y.clamp(work.top + 8, (work.bottom - HUD_H - 8).max(work.top + 8))
            };
            return (cx, cy);
        }
    }
    (x, y.max(8))
}

/// Background listener for `EVENT_SYSTEM_FOREGROUND` window switches.
pub struct AppWatcherRunner {
    thread_id: Arc<AtomicU32>,
    join_handle: Option<JoinHandle<()>>,
}

impl AppWatcherRunner {
    pub fn start(state: Arc<SharedState>) -> Self {
        // Seed initial foreground app immediately
        if let Some(initial) = query_foreground_app() {
            state.handle_foreground_app_change(initial);
        }

        if let Ok(mut slot) = GLOBAL_WATCHER_STATE.write() {
            *slot = Some(Arc::clone(&state));
        }

        let thread_id = Arc::new(AtomicU32::new(0));
        let tid_clone = Arc::clone(&thread_id);

        let handle = thread::Builder::new()
            .name("minkey-app-watcher".to_string())
            .spawn(move || unsafe {
                let current_tid = GetCurrentThreadId();
                tid_clone.store(current_tid, Ordering::SeqCst);

                let hook: HWINEVENTHOOK = SetWinEventHook(
                    EVENT_SYSTEM_FOREGROUND,
                    EVENT_SYSTEM_FOREGROUND,
                    None,
                    Some(win_event_proc),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                );

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).into() {
                    if msg.message == WM_QUIT {
                        break;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                if !hook.is_invalid() {
                    let _ = UnhookWinEvent(hook);
                }
            })
            .expect("failed to spawn minkey-app-watcher thread");

        Self {
            thread_id,
            join_handle: Some(handle),
        }
    }

    pub fn stop(&mut self) {
        let tid = self.thread_id.load(Ordering::SeqCst);
        if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(handle) = self.join_handle.take() {
            let _ = handle.join();
        }
        if let Ok(mut slot) = GLOBAL_WATCHER_STATE.write() {
            *slot = None;
        }
    }
}

impl Drop for AppWatcherRunner {
    fn drop(&mut self) {
        self.stop();
    }
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _id_event_thread: u32,
    _event_time: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND && !hwnd.0.is_null() {
        let info = unsafe { inspect_hwnd(hwnd) };
        if let Ok(guard) = GLOBAL_WATCHER_STATE.read()
            && let Some(state) = guard.as_ref()
        {
            state.handle_foreground_app_change(info);
        }
    }
}
