use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, RwLock, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{BOOL, CloseHandle, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, GetDC, GetDeviceCaps, GetMonitorInfoW, LOGPIXELSX, MONITOR_DEFAULTTONEAREST,
    MONITORINFO, MonitorFromPoint, MonitorFromWindow, ReleaseDC,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoCreateInstance,
    CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Ole::{
    SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetLBound, SafeArrayGetUBound,
    SafeArrayUnaccessData,
};
use windows::Win32::System::Threading::{
    GetCurrentThreadId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::Accessibility::{
    AccessibleObjectFromEvent, AccessibleObjectFromWindow, CUIAutomation, HWINEVENTHOOK,
    IAccessible, IUIAutomation, IUIAutomationTextPattern2, SetWinEventHook, TextUnit_Character,
    UIA_TextPattern2Id, UnhookWinEvent,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, EVENT_OBJECT_FOCUS, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MOVESIZEEND,
    EnumChildWindows, GA_ROOT, GUITHREADINFO, GWL_STYLE, GetAncestor, GetCursorPos,
    GetDesktopWindow, GetForegroundWindow, GetGUIThreadInfo, GetMessageW, GetWindowLongW,
    GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsZoomed, MSG, OBJID_CARET,
    OBJID_CLIENT, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, TranslateMessage,
    WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_QUIT, WS_CAPTION, WS_THICKFRAME,
};
use windows::core::{Interface, PWSTR, VARIANT};

use crate::injector::is_browser_app;
use crate::state::{InputWindowContext, SharedState};

const ROLE_SYSTEM_WINDOW: i32 = 0x09;
const ROLE_SYSTEM_CLIENT: i32 = 0x0A;
const ROLE_SYSTEM_MENUITEM: i32 = 0x0C;
const ROLE_SYSTEM_DOCUMENT: i32 = 0x0F;
const ROLE_SYSTEM_PANE: i32 = 0x10;
const ROLE_SYSTEM_TOOLBAR: i32 = 0x16;
const ROLE_SYSTEM_LIST: i32 = 0x21;
const ROLE_SYSTEM_LISTITEM: i32 = 0x22;
const ROLE_SYSTEM_PAGETAB: i32 = 0x25;
const ROLE_SYSTEM_TEXT: i32 = 0x2A;
const ROLE_SYSTEM_COMBOBOX: i32 = 0x2E;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BrowserAutocompleteProbe {
    Omnibox,
    /// Autocomplete dropdown suggestion item (`LISTITEM`/`MENUITEM`/`LIST`): preserve existing Omnibox flag!
    PopupSuggestion,
    Other,
}

/// Returns `true` when an MSAA `EVENT_OBJECT_FOCUS` role represents a real input/document/tab
/// context shift inside a single-HWND host (Chromium, Electron, WinUI 3), while returning `false`
/// for transient autocomplete/IntelliSense/menu popups (`LISTITEM`, `MENUITEM`, `TOOLTIP`) so
/// typing mid-word never resets when suggestion lists appear.
pub fn is_focus_role_input_context_shift(role: i32) -> bool {
    matches!(
        role,
        ROLE_SYSTEM_DOCUMENT
            | ROLE_SYSTEM_TEXT
            | ROLE_SYSTEM_COMBOBOX
            | ROLE_SYSTEM_PANE
            | ROLE_SYSTEM_CLIENT
            | ROLE_SYSTEM_PAGETAB
            | ROLE_SYSTEM_WINDOW
    )
}

static GLOBAL_WATCHER_STATE: RwLock<Option<Arc<SharedState>>> = RwLock::new(None);
static LAST_FG_HWND: AtomicIsize = AtomicIsize::new(0);
static LAST_FOCUS_EVENT_HWND: AtomicIsize = AtomicIsize::new(0);
static LAST_FOCUS_EVENT_OBJ_CHILD: AtomicU64 = AtomicU64::new(0);
static LAST_FG_IS_FULLSCREEN: AtomicBool = AtomicBool::new(false);

/// Coalescing latest-only slot for cross-process MSAA `EVENT_OBJECT_FOCUS` probes.
/// Carries `(expected_fg_hwnd, target_hwnd, id_object, id_child, is_same_hwnd_shift, snapshot_key_seq)`
/// so stale background events never overwrite foreground state and async resets never wipe freshly typed keys!
struct FocusProbeRequest {
    expected_fg: isize,
    target_hwnd: isize,
    id_object: i32,
    id_child: i32,
    same_hwnd_shift: bool,
    snapshot_key_seq: u64,
}

struct FocusProbeQueue {
    latest: Mutex<Option<FocusProbeRequest>>,
    stopped: AtomicBool,
    cv: Condvar,
}

impl FocusProbeQueue {
    fn new() -> Self {
        Self {
            latest: Mutex::new(None),
            stopped: AtomicBool::new(false),
            cv: Condvar::new(),
        }
    }

    fn push(&self, req: FocusProbeRequest) {
        if let Ok(mut slot) = self.latest.lock() {
            *slot = Some(req);
            self.cv.notify_one();
        }
    }

    fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        self.cv.notify_all();
    }
}

static GLOBAL_FOCUS_QUEUE: RwLock<Option<Arc<FocusProbeQueue>>> = RwLock::new(None);

struct ScopedComInit(bool);

impl ScopedComInit {
    fn enter() -> Self {
        let ok = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };
        Self(ok)
    }
}

impl Drop for ScopedComInit {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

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
    /// Whether the window occupies the full screen in Game / Direct3D fullscreen mode.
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

/// Re-queries the active foreground window immediately and synchronizes `SharedState`.
/// Called on startup, session unlock, power resume, and manual hook refresh so `bypassed_now`
/// can never remain stuck after a missed WinEvent!
pub fn recheck_foreground_app(state: &SharedState) {
    if let Some(info) = query_foreground_app() {
        LAST_FG_HWND.store(info.hwnd, Ordering::Relaxed);
        LAST_FG_IS_FULLSCREEN.store(info.is_fullscreen, Ordering::Relaxed);
        state.handle_foreground_app_change(info);
    }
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

unsafe fn query_process_image_path(pid: u32) -> Option<(String, String)> {
    if pid == 0 {
        return None;
    }
    let proc_handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(
            proc_handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
    }
    .is_ok();
    let _ = unsafe { CloseHandle(proc_handle) };
    if !ok {
        return None;
    }
    let exe_path = String::from_utf16_lossy(&buf[..len as usize]);
    let exe_name = Path::new(&exe_path)
        .file_name()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    Some((exe_path, exe_name))
}

/// Unwraps UWP apps hosted inside `ApplicationFrameHost.exe` by finding the child `CoreWindow`
/// belonging to the real UWP process PID (`FEAT-12`).
unsafe fn resolve_uwp_child_pid(frame_hwnd: HWND, host_pid: u32) -> Option<u32> {
    struct SearchCtx {
        host_pid: u32,
        found_pid: u32,
    }
    unsafe extern "system" fn enum_cb(child: HWND, lparam: LPARAM) -> BOOL {
        let ctx = unsafe { &mut *(lparam.0 as *mut SearchCtx) };
        let mut child_pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(child, Some(&mut child_pid));
        }
        if child_pid != 0 && child_pid != ctx.host_pid {
            ctx.found_pid = child_pid;
            return BOOL(0); // stop on first real UWP app process child
        }
        BOOL(1)
    }

    let mut ctx = SearchCtx {
        host_pid,
        found_pid: 0,
    };
    let _ = unsafe {
        EnumChildWindows(
            frame_hwnd,
            Some(enum_cb),
            LPARAM((&mut ctx as *mut SearchCtx) as isize),
        )
    };
    (ctx.found_pid != 0).then_some(ctx.found_pid)
}

unsafe fn inspect_hwnd(hwnd: HWND) -> ForegroundAppInfo {
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }

    let (mut exe_path, mut exe_name) = unsafe { query_process_image_path(pid) }.unwrap_or_default();

    // Unwrap Windows 10/11 UWP apps hosted inside `ApplicationFrameHost.exe` (`FEAT-12`)
    if exe_name == "applicationframehost.exe"
        && let Some(uwp_pid) = unsafe { resolve_uwp_child_pid(hwnd, pid) }
        && let Some((uwp_path, uwp_name)) = unsafe { query_process_image_path(uwp_pid) }
        && !uwp_name.is_empty()
    {
        pid = uwp_pid;
        exe_path = uwp_path;
        exe_name = uwp_name;
    }

    let mut title_buf = [0u16; 256];
    let title_len = unsafe { GetWindowTextW(hwnd, &mut title_buf) };
    let window_title = if title_len > 0 {
        String::from_utf16_lossy(&title_buf[..title_len as usize])
    } else {
        String::new()
    };

    let is_fullscreen = unsafe { check_is_fullscreen(hwnd, pid, &exe_name) };

    ForegroundAppInfo {
        hwnd: hwnd.0 as isize,
        pid,
        exe_name,
        exe_path,
        window_title,
        is_fullscreen,
    }
}

pub fn is_non_game_productivity_app(exe_name: &str) -> bool {
    let lower = exe_name.to_ascii_lowercase();
    is_browser_app(&lower)
        || matches!(
            lower.as_str(),
            "code.exe"
                | "cursor.exe"
                | "windsurf.exe"
                | "antigravity.exe"
                | "devenv.exe"
                | "idea64.exe"
                | "pycharm64.exe"
                | "webstorm64.exe"
                | "rider64.exe"
                | "goland64.exe"
                | "clion64.exe"
                | "datagrip64.exe"
                | "windowsterminal.exe"
                | "wezterm-gui.exe"
                | "alacritty.exe"
                | "mstsc.exe"
                | "powerpnt.exe"
                | "winword.exe"
                | "excel.exe"
                | "onenote.exe"
                | "outlook.exe"
                | "olk.exe"
                | "notepad.exe"
                | "notepad++.exe"
                | "obsidian.exe"
                | "notion.exe"
                | "figma.exe"
                | "postman.exe"
                | "slack.exe"
                | "discord.exe"
                | "telegram.exe"
                | "zalo.exe"
                | "teams.exe"
                | "ms-teams.exe"
                | "lark.exe"
                | "messenger.exe"
                | "whatsapp.exe"
                | "spotify.exe"
                | "vlc.exe"
                | "potplayermini64.exe"
                | "applicationframehost.exe"
        )
}

unsafe fn check_is_fullscreen(hwnd: HWND, pid: u32, exe_name: &str) -> bool {
    if pid == std::process::id()
        || matches!(
            exe_name,
            "explorer.exe"
                | "searchhost.exe"
                | "shellexperiencehost.exe"
                | "startmenuexperiencehost.exe"
                | "lockapp.exe"
                | "minkey.exe"
                | "minkey-app.exe"
        )
        || (exe_name.starts_with("minkey_") && exe_name.ends_with("_portable.exe"))
    {
        return false;
    }
    // Check productivity apps BEFORE `QUNS_RUNNING_D3D_FULL_SCREEN` so a D3D game on Monitor 1
    // NEVER falsely bypasses F11 Chrome / Zen VS Code / maximized Discord on Monitor 2 (`BUG-25`)!
    if is_non_game_productivity_app(exe_name) {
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

    let hmon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetMonitorInfoW(hmon, &mut mi) }.as_bool() {
        return false;
    }
    let mon = mi.rcMonitor;

    let covers_monitor = rect.left <= mon.left
        && rect.top <= mon.top
        && rect.right >= mon.right
        && rect.bottom >= mon.bottom;
    if !covers_monitor {
        return false;
    }

    // 1. Direct3D exclusive fullscreen games (only when THIS foreground hwnd covers its monitor!)
    if let Ok(state) = unsafe { SHQueryUserNotificationState() }
        && state == QUNS_RUNNING_D3D_FULL_SCREEN
    {
        return true;
    }

    // Standard maximized windows (including custom-chrome Electron/Tauri apps on taskbarless monitors)
    if unsafe { IsZoomed(hwnd) }.as_bool() {
        return false;
    }

    let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32;
    let has_caption = (style & WS_CAPTION.0) == WS_CAPTION.0;
    let has_thick_frame = (style & WS_THICKFRAME.0) != 0;

    // Borderless fullscreen game window covering entire monitor without standard frame (also handles PPL games where `exe_name` is empty!)
    !has_caption && !has_thick_frame
}

/// Locates the best screen `(x, y)` coordinates near the active text caret (or mouse cursor fallback)
/// across multi-monitor setups with per-monitor DPI scaling and RAII COM initialization:
/// 1. Win32 `GetGUIThreadInfo` (Notepad, Win32, Office)
/// 2. Active Accessibility `OBJID_CARET` (`IAccessible::accLocation` — Chrome, Edge, VS Code, Firefox, Discord!)
/// 3. Mouse cursor fallback, clamped cleanly inside the caret's exact monitor `rcWork`!
pub fn query_caret_or_cursor_point() -> (i32, i32) {
    let _com = ScopedComInit::enter();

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
                        return anchor_hud_near_caret(pt.x, pt.y);
                    }
                }
            }

            // Tier 2: MSAA `OBJID_CARET` (`oleacc.dll`) for Chromium / Electron / Firefox!
            let mut acc_ptr: *mut core::ffi::c_void = core::ptr::null_mut();
            if AccessibleObjectFromWindow(
                fg,
                OBJID_CARET.0 as u32,
                &<IAccessible as Interface>::IID,
                &mut acc_ptr,
            )
            .is_ok()
                && !acc_ptr.is_null()
            {
                let accessible: IAccessible = Interface::from_raw(acc_ptr);
                let mut px = 0i32;
                let mut py = 0i32;
                let mut pw = 0i32;
                let mut ph = 0i32;
                let var_self = VARIANT::from(0i32);
                if accessible
                    .accLocation(&mut px, &mut py, &mut pw, &mut ph, &var_self)
                    .is_ok()
                    && (px != 0 || py != 0)
                    && (pw > 0 || ph > 0)
                {
                    return anchor_hud_near_caret(px + pw, py);
                }
            }
            // Tier 2.5: Windows UI Automation (`IUIAutomationTextPattern2::GetCaretRange`) on dedicated MTA thread
            if let Some((cx, cy)) = query_uia_caret_point_mta() {
                return anchor_hud_near_caret(cx, cy);
            }
        }

        // Tier 3: Mouse cursor position fallback
        let mut cursor = POINT::default();
        let _ = GetCursorPos(&mut cursor);
        anchor_hud_near_caret(cursor.x + 6, cursor.y)
    }
}

type UiaCaretReplyTx = mpsc::SyncSender<Option<(i32, i32)>>;
static UIA_MTA_TX: OnceLock<mpsc::SyncSender<UiaCaretReplyTx>> = OnceLock::new();

/// Queries the UI Automation caret on a dedicated **MTA** (`COINIT_MULTITHREADED`) worker thread with
/// a cached `CUIAutomation` instance (honoring MSDN's MTA requirement for UIA clients and preventing
/// cross-apartment deadlocks when MinKey's own STA window is focused).
fn query_uia_caret_point_mta() -> Option<(i32, i32)> {
    let tx = UIA_MTA_TX.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<mpsc::SyncSender<Option<(i32, i32)>>>(2);
        let _ = thread::Builder::new()
            .name("minkey-uia-mta".to_string())
            .spawn(move || unsafe {
                let com_ok = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
                let uia: Option<IUIAutomation> =
                    CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok();
                while let Ok(reply) = rx.recv() {
                    let pt = uia.as_ref().and_then(|u| query_uia_caret_point_with(u));
                    let _ = reply.send(pt);
                }
                drop(uia);
                if com_ok {
                    CoUninitialize();
                }
            });
        tx
    });
    let (reply_tx, reply_rx) = mpsc::sync_channel(1);
    if tx.try_send(reply_tx).is_err() {
        return None;
    }
    reply_rx
        .recv_timeout(Duration::from_millis(80))
        .ok()
        .flatten()
}

unsafe fn extract_first_uia_rect(
    range: &windows::Win32::UI::Accessibility::IUIAutomationTextRange,
) -> Option<(i32, i32)> {
    unsafe {
        let sa = range.GetBoundingRectangles().ok()?;
        if sa.is_null() {
            return None;
        }
        let mut result = None;
        if let (Ok(lb), Ok(ub)) = (SafeArrayGetLBound(sa, 1), SafeArrayGetUBound(sa, 1))
            && ub - lb + 1 >= 4
        {
            let mut data_ptr: *mut core::ffi::c_void = core::ptr::null_mut();
            if SafeArrayAccessData(sa, &mut data_ptr).is_ok() && !data_ptr.is_null() {
                let coords = std::slice::from_raw_parts(data_ptr as *const f64, 4);
                let left = coords[0].round() as i32;
                let top = coords[1].round() as i32;
                let width = coords[2].round() as i32;
                let height = coords[3].round() as i32;
                if (left != 0 || top != 0) && (width > 0 || height > 0) {
                    result = Some((left + width.max(0), top));
                }
                let _ = SafeArrayUnaccessData(sa);
            }
        }
        let _ = SafeArrayDestroy(sa);
        result
    }
}

/// Queries the active text caret bounding rectangle via UI Automation `IUIAutomationTextPattern2`,
/// falling back to `ExpandToEnclosingUnit(TextUnit_Character)` for degenerate carets on empty lines / EOL.
unsafe fn query_uia_caret_point_with(uia: &IUIAutomation) -> Option<(i32, i32)> {
    unsafe {
        let elem = uia.GetFocusedElement().ok()?;
        let pat2: IUIAutomationTextPattern2 = elem.GetCurrentPatternAs(UIA_TextPattern2Id).ok()?;
        let mut is_active = BOOL(0);
        let range = pat2.GetCaretRange(&mut is_active).ok()?;
        if !is_active.as_bool() {
            return None;
        }
        if let Some(pt) = extract_first_uia_rect(&range) {
            return Some(pt);
        }
        // Degenerate caret at empty line / end-of-line: expand by 1 character unit and re-query
        if range.ExpandToEnclosingUnit(TextUnit_Character).is_ok() {
            return extract_first_uia_rect(&range);
        }
        None
    }
}

/// Resolves the target monitor and DPI from the RAW caret coordinate `(raw_x, raw_y)` BEFORE
/// applying DPI-scaled HUD offsets — preventing wrong-monitor jumps on vertically stacked screens!
fn anchor_hud_near_caret(raw_x: i32, raw_y: i32) -> (i32, i32) {
    let dpi = get_monitor_dpi_at_point(raw_x, raw_y);
    let scale = (dpi as f32 / 96.0).clamp(1.0, 2.5);
    let hud_w = (182.0 * scale).round() as i32;
    let hud_h = (74.0 * scale).round() as i32;
    let dx = (8.0 * scale).round() as i32;
    let dy_above = (48.0 * scale).round() as i32;
    let dy_below = (24.0 * scale).round() as i32;

    unsafe {
        let hmon = MonitorFromPoint(POINT { x: raw_x, y: raw_y }, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            let work = mi.rcWork;
            let desired_x = raw_x + dx;
            let desired_y = raw_y - dy_above;
            let cx = desired_x.clamp(work.left + 8, (work.right - hud_w - 8).max(work.left + 8));
            let cy = if desired_y < work.top + 8 {
                (raw_y + dy_below).clamp(work.top + 8, (work.bottom - hud_h - 8).max(work.top + 8))
            } else {
                desired_y.clamp(work.top + 8, (work.bottom - hud_h - 8).max(work.top + 8))
            };
            return (cx, cy);
        }
    }

    (raw_x + dx, raw_y - dy_above)
}

/// Queries the effective DPI of the monitor nearest to screen coordinate `(x, y)`.
pub fn get_monitor_dpi_at_point(x: i32, y: i32) -> i32 {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut dpi_x = 0u32;
        let mut dpi_y = 0u32;
        if GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_ok() && dpi_x >= 96
        {
            return dpi_x as i32;
        }
        let dc = GetDC(None);
        let fallback = GetDeviceCaps(dc, LOGPIXELSX).max(96);
        let _ = ReleaseDC(None, dc);
        fallback
    }
}

/// Clamps the Spatial Glass HUD window `(x, y)` inside the nearest monitor's work area (`rcWork`),
/// supporting negative coordinates on multi-monitor desktops and DPI-scaled HUD dimensions!
pub fn clamp_hud_to_monitor(x: i32, y: i32) -> (i32, i32) {
    let dpi = get_monitor_dpi_at_point(x, y);
    let scale = (dpi as f32 / 96.0).clamp(1.0, 2.5);
    let hud_w = (182.0 * scale).round() as i32;
    let hud_h = (74.0 * scale).round() as i32;
    clamp_hud_to_monitor_sized(x, y, hud_w, hud_h)
}

/// Clamps a window of explicit physical size `(hud_w, hud_h)` inside the nearest monitor's `rcWork`.
pub fn clamp_hud_to_monitor_sized(x: i32, y: i32, hud_w: i32, hud_h: i32) -> (i32, i32) {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            let work = mi.rcWork;
            let cx = x.clamp(work.left + 8, (work.right - hud_w - 8).max(work.left + 8));
            let cy = if y < work.top + 8 {
                let flip = ((hud_h as f32) * 0.9).round() as i32;
                (y + flip).clamp(work.top + 8, (work.bottom - hud_h - 8).max(work.top + 8))
            } else {
                y.clamp(work.top + 8, (work.bottom - hud_h - 8).max(work.top + 8))
            };
            return (cx, cy);
        }
    }
    (x, y)
}

/// Classifies an MSAA accessible name (using full Unicode `.to_lowercase()` so Vietnamese `'Đ'` → `'đ'`)
/// strictly as a browser Omnibox / Address bar, excluding web form fields like `"Email address"` or `"Địa chỉ nhà"` (`BUG-14`).
pub fn classify_browser_omnibox_name(name: &str) -> bool {
    let lower = name.trim().to_lowercase();
    if lower.is_empty() {
        return false;
    }
    // Reject obvious web form address inputs
    if lower.contains("email")
        || lower.contains("e-mail")
        || lower.contains("shipping")
        || lower.contains("billing")
        || lower.contains("street")
        || lower.contains("home address")
        || lower.contains("địa chỉ nhà")
        || lower.contains("địa chỉ giao")
        || lower.contains("địa chỉ nhận")
    {
        return false;
    }
    lower.contains("address and search bar")
        || lower.contains("thanh địa chỉ")
        || lower.contains("omnibox")
        || lower.contains("search with")
        || lower.contains("tìm kiếm hoặc nhập")
        || lower.contains("url bar")
        || lower.contains("address bar")
        || lower == "address"
        || lower == "địa chỉ"
}

/// Determines via MSAA whether the newly focused browser UI element is genuinely a browser chrome
/// address/search bar (NEVER a web ARIA combobox or web form input inside `ROLE_SYSTEM_DOCUMENT` — `BUG-14`).
/// Probes the newly focused MSAA element in a single cross-process COM round-trip, returning
/// `(is_browser_autocomplete, is_input_context_shift)`.
/// - `is_browser_autocomplete`: `true` ONLY for browser chrome Omnibox/address bar edits (never web content!).
/// - `is_input_context_shift`: `true` when focus moved to an input/document/pane/tab control (never popup lists).
unsafe fn probe_focused_element_msaa(
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    check_browser_autocomplete: bool,
) -> (BrowserAutocompleteProbe, bool) {
    let (acc, var_child) = if id_object == OBJID_CLIENT.0 && id_child == 0 {
        // Active foreground probe (e.g. after Alt+Tab into an already-focused browser Omnibox!):
        // walk `accFocus()` recursively up to 6 hops to reach the leaf focused element!
        let mut acc_ptr: *mut core::ffi::c_void = core::ptr::null_mut();
        if unsafe {
            AccessibleObjectFromWindow(
                hwnd,
                OBJID_CLIENT.0 as u32,
                &<IAccessible as Interface>::IID,
                &mut acc_ptr,
            )
        }
        .is_err()
            || acc_ptr.is_null()
        {
            return (BrowserAutocompleteProbe::Other, false);
        }
        let mut cur_acc: IAccessible = unsafe { Interface::from_raw(acc_ptr) };
        let mut cur_var = VARIANT::from(0i32);
        for _ in 0..6 {
            let Ok(focus_var) = (unsafe { cur_acc.accFocus() }) else {
                break;
            };
            if let Ok(focused_disp) = windows::Win32::System::Com::IDispatch::try_from(&focus_var)
                && let Ok(next_acc) = focused_disp.cast::<IAccessible>()
            {
                if next_acc == cur_acc {
                    break;
                }
                cur_acc = next_acc;
                cur_var = VARIANT::from(0i32);
            } else {
                cur_var = focus_var;
                break;
            }
        }
        (cur_acc, cur_var)
    } else {
        let mut acc_opt: Option<IAccessible> = None;
        let mut var_child = VARIANT::default();
        if unsafe {
            AccessibleObjectFromEvent(
                hwnd,
                id_object as u32,
                id_child as u32,
                &mut acc_opt,
                &mut var_child,
            )
        }
        .is_err()
        {
            return (BrowserAutocompleteProbe::Other, false);
        }
        let Some(acc) = acc_opt else {
            return (BrowserAutocompleteProbe::Other, false);
        };
        (acc, var_child)
    };

    let role = unsafe { acc.get_accRole(&var_child) }
        .ok()
        .and_then(|v| i32::try_from(&v).ok())
        .unwrap_or(0);

    let is_context_shift = is_focus_role_input_context_shift(role);
    if !check_browser_autocomplete {
        return (BrowserAutocompleteProbe::Other, is_context_shift);
    }
    // Autocomplete popup items (`LISTITEM`/`MENUITEM`/`LIST`) must NOT turn off `AutocompleteSafe`!
    if matches!(
        role,
        ROLE_SYSTEM_LISTITEM | ROLE_SYSTEM_MENUITEM | ROLE_SYSTEM_LIST
    ) {
        return (BrowserAutocompleteProbe::PopupSuggestion, is_context_shift);
    }
    if role != ROLE_SYSTEM_TEXT && role != ROLE_SYSTEM_COMBOBOX {
        return (BrowserAutocompleteProbe::Other, is_context_shift);
    }

    let mut in_browser_toolbar = false;
    let mut cursor_acc = acc.clone();
    let var_self = VARIANT::from(0i32);
    for depth in 0..6 {
        let Ok(parent_disp) = (unsafe { cursor_acc.accParent() }) else {
            break;
        };
        let Ok(parent_acc) = parent_disp.cast::<IAccessible>() else {
            break;
        };
        let parent_role = unsafe { parent_acc.get_accRole(&var_self) }
            .ok()
            .and_then(|v| i32::try_from(&v).ok())
            .unwrap_or(0);
        if parent_role == ROLE_SYSTEM_DOCUMENT {
            return (BrowserAutocompleteProbe::Other, is_context_shift);
        }
        if depth < 4 && parent_role == ROLE_SYSTEM_TOOLBAR {
            in_browser_toolbar = true;
        }
        cursor_acc = parent_acc;
    }

    if in_browser_toolbar {
        return (BrowserAutocompleteProbe::Omnibox, is_context_shift);
    }

    if let Ok(name_bstr) = unsafe { acc.get_accName(&var_child) }
        && classify_browser_omnibox_name(&name_bstr.to_string())
    {
        return (BrowserAutocompleteProbe::Omnibox, is_context_shift);
    }

    (BrowserAutocompleteProbe::Other, is_context_shift)
}

/// Lightweight periodic check invoked from Watchdog timer to detect programmatic fullscreen transitions
/// (`Alt+Enter`, DXGI `SetFullscreenState`, `SetWindowPos`) that do not emit `EVENT_SYSTEM_MOVESIZEEND`.
pub(crate) fn recheck_fullscreen_if_changed(state: &SharedState) {
    let fg = unsafe { GetForegroundWindow() };
    if fg.0.is_null() {
        return;
    }
    let fg_raw = fg.0 as isize;
    if fg_raw != LAST_FG_HWND.load(Ordering::Relaxed) {
        return;
    }
    let cur = state.current_external_app();
    let is_fs = unsafe { check_is_fullscreen(fg, cur.pid, &cur.exe_name) };
    let prev_fs = LAST_FG_IS_FULLSCREEN.load(Ordering::Relaxed);
    if prev_fs != is_fs {
        let info = unsafe { inspect_hwnd(fg) };
        LAST_FG_IS_FULLSCREEN.store(info.is_fullscreen, Ordering::Relaxed);
        state.handle_foreground_app_change(info);
    }
}

/// Background listener for `EVENT_SYSTEM_FOREGROUND`, `EVENT_SYSTEM_MOVESIZEEND`, and `EVENT_OBJECT_FOCUS`.
pub struct AppWatcherRunner {
    thread_id: Arc<AtomicU32>,
    focus_queue: Arc<FocusProbeQueue>,
    focus_worker: Option<JoinHandle<()>>,
    join_handle: Option<JoinHandle<()>>,
}

impl AppWatcherRunner {
    pub fn start(state: Arc<SharedState>) -> Self {
        recheck_foreground_app(&state);

        let focus_queue = Arc::new(FocusProbeQueue::new());
        if let Ok(mut slot) = GLOBAL_FOCUS_QUEUE.write() {
            *slot = Some(Arc::clone(&focus_queue));
        }

        if let Ok(mut slot) = GLOBAL_WATCHER_STATE.write() {
            *slot = Some(Arc::clone(&state));
        }

        // Dedicated off-thread COM/MSAA worker so a frozen browser tab can NEVER stall `EVENT_SYSTEM_FOREGROUND`!
        let fq_worker = Arc::clone(&focus_queue);
        let state_for_focus = Arc::clone(&state);
        let focus_worker = thread::Builder::new()
            .name("minkey-msaa-focus".to_string())
            .spawn(move || {
                let _com = ScopedComInit::enter();
                loop {
                    let req = {
                        let mut guard = fq_worker.latest.lock().unwrap_or_else(|p| p.into_inner());
                        while guard.is_none() && !fq_worker.stopped.load(Ordering::Relaxed) {
                            guard = fq_worker.cv.wait(guard).unwrap_or_else(|p| p.into_inner());
                        }
                        if fq_worker.stopped.load(Ordering::Relaxed) {
                            break;
                        }
                        guard.take()
                    };
                    if let Some(req) = req
                        && state_for_focus.current_fg_hwnd() == req.expected_fg
                    {
                        let is_browser = state_for_focus.is_current_app_browser();
                        if is_browser
                            || (req.same_hwnd_shift && state_for_focus.has_pending_buffer())
                        {
                            let hwnd = HWND(req.target_hwnd as *mut core::ffi::c_void);
                            let (probe_kind, is_context_shift) = unsafe {
                                probe_focused_element_msaa(
                                    hwnd,
                                    req.id_object,
                                    req.id_child,
                                    is_browser,
                                )
                            };
                            if state_for_focus.current_fg_hwnd() == req.expected_fg {
                                if is_browser && state_for_focus.is_current_app_browser() {
                                    match probe_kind {
                                        BrowserAutocompleteProbe::Omnibox => {
                                            state_for_focus.set_browser_autocomplete_focused(true);
                                        }
                                        BrowserAutocompleteProbe::PopupSuggestion => {
                                            // Keep Omnibox AutocompleteSafe active while autocomplete dropdown is highlighted!
                                        }
                                        BrowserAutocompleteProbe::Other => {
                                            state_for_focus.set_browser_autocomplete_focused(false);
                                        }
                                    }
                                }
                                if req.same_hwnd_shift && is_context_shift {
                                    let _ = state_for_focus.reset_word_buffer_if_key_seq_unchanged(
                                        req.snapshot_key_seq,
                                    );
                                }
                            }
                        }
                    }
                }
            })
            .ok();

        let thread_id = Arc::new(AtomicU32::new(0));
        let tid_clone = Arc::clone(&thread_id);
        let (ready_tx, ready_rx) = mpsc::sync_channel::<()>(1);

        let handle = thread::Builder::new()
            .name("minkey-app-watcher".to_string())
            .spawn(move || unsafe {
                let current_tid = GetCurrentThreadId();
                let mut init_msg = MSG::default();
                let _ = PeekMessageW(&mut init_msg, None, 0, 0, PM_NOREMOVE);

                let fg_hook: HWINEVENTHOOK = SetWinEventHook(
                    EVENT_SYSTEM_FOREGROUND,
                    EVENT_SYSTEM_FOREGROUND,
                    None,
                    Some(win_event_proc),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                );

                let focus_hook: HWINEVENTHOOK = SetWinEventHook(
                    EVENT_OBJECT_FOCUS,
                    EVENT_OBJECT_FOCUS,
                    None,
                    Some(win_event_proc),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                );

                let move_hook: HWINEVENTHOOK = SetWinEventHook(
                    EVENT_SYSTEM_MOVESIZEEND,
                    EVENT_SYSTEM_MOVESIZEEND,
                    None,
                    Some(win_event_proc),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                );

                tid_clone.store(current_tid, Ordering::SeqCst);
                let _ = ready_tx.send(());

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    if msg.message == WM_QUIT {
                        break;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                tid_clone.store(0, Ordering::SeqCst);
                for h in [fg_hook, focus_hook, move_hook] {
                    if !h.is_invalid() {
                        let _ = UnhookWinEvent(h);
                    }
                }
            })
            .ok();

        if handle.is_some() {
            let _ = ready_rx.recv();
        }

        Self {
            thread_id,
            focus_queue,
            focus_worker,
            join_handle: handle,
        }
    }

    pub fn stop(&mut self) {
        self.focus_queue.stop();
        if let Ok(mut slot) = GLOBAL_FOCUS_QUEUE.write() {
            *slot = None;
        }
        let tid = self.thread_id.swap(0, Ordering::SeqCst);
        if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(handle) = self.join_handle.take() {
            let _ = handle.join();
        }
        if let Some(fw) = self.focus_worker.take() {
            // Bounded wait so a hung external browser COM call can never hang MinKey shutdown!
            let deadline = Instant::now() + std::time::Duration::from_millis(200);
            while !fw.is_finished() && Instant::now() < deadline {
                thread::sleep(std::time::Duration::from_millis(10));
            }
            if fw.is_finished() {
                let _ = fw.join();
            }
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
    id_object: i32,
    id_child: i32,
    _id_event_thread: u32,
    _event_time: u32,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        win_event_proc_inner(event, hwnd, id_object, id_child);
    }));
}

unsafe fn win_event_proc_inner(event: u32, hwnd: HWND, id_object: i32, id_child: i32) {
    if hwnd.0.is_null() {
        return;
    }

    let state = {
        let Ok(guard) = GLOBAL_WATCHER_STATE.read() else {
            return;
        };
        let Some(s) = guard.as_ref() else {
            return;
        };
        Arc::clone(s)
    };

    if event == EVENT_SYSTEM_FOREGROUND {
        // Check live foreground BEFORE mutating `LAST_FG_HWND` or `active_input_hwnd` to prevent
        // a stale queued foreground event from leaving `fg_exe_pending` stuck `true`!
        let live_before = unsafe { GetForegroundWindow() };
        let target_hwnd = if !live_before.0.is_null() && live_before != hwnd {
            live_before
        } else {
            hwnd
        };
        let fg_raw = target_hwnd.0 as isize;
        LAST_FG_HWND.store(fg_raw, Ordering::Relaxed);
        LAST_FOCUS_EVENT_HWND.store(0, Ordering::Relaxed);
        LAST_FOCUS_EVENT_OBJ_CHILD.store(0, Ordering::Relaxed);
        state.sync_input_context(InputWindowContext {
            fg_hwnd: fg_raw,
            focus_hwnd: None,
            caret_hwnd: None,
            click_seq: Some(crate::hook::current_mouse_click_seq()),
        });
        crate::hook::reconcile_modifier_state_from_os();
        let info = unsafe { inspect_hwnd(target_hwnd) };
        let live_after = unsafe { GetForegroundWindow() };
        if !live_after.0.is_null() && live_after != target_hwnd {
            // Re-inspect the actual current foreground window instead of abandoning `fg_exe_pending`!
            let latest_raw = live_after.0 as isize;
            LAST_FG_HWND.store(latest_raw, Ordering::Relaxed);
            let latest_info = unsafe { inspect_hwnd(live_after) };
            LAST_FG_IS_FULLSCREEN.store(latest_info.is_fullscreen, Ordering::Relaxed);
            state.handle_foreground_app_change(latest_info);
            return;
        }
        let is_browser = is_browser_app(&info.exe_name);
        LAST_FG_IS_FULLSCREEN.store(info.is_fullscreen, Ordering::Relaxed);
        state.handle_foreground_app_change(info);
        if is_browser
            && let Ok(guard) = GLOBAL_FOCUS_QUEUE.read()
            && let Some(queue) = guard.as_ref()
        {
            queue.push(FocusProbeRequest {
                expected_fg: fg_raw,
                target_hwnd: fg_raw,
                id_object: OBJID_CLIENT.0,
                id_child: 0,
                same_hwnd_shift: false,
                snapshot_key_seq: state.current_input_key_seq(),
            });
        }
    } else if event == EVENT_OBJECT_FOCUS {
        let fg = unsafe { GetForegroundWindow() };
        if fg.0.is_null() {
            return;
        }
        let fg_raw = fg.0 as isize;
        let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
        if root != fg && hwnd != fg {
            return;
        }

        let target_raw = hwnd.0 as isize;
        let obj_child_sig = ((id_object as u32 as u64) << 32) | (id_child as u32 as u64);
        let prev_focus = LAST_FOCUS_EVENT_HWND.swap(target_raw, Ordering::Relaxed);
        let prev_sig = LAST_FOCUS_EVENT_OBJ_CHILD.swap(obj_child_sig, Ordering::Relaxed);

        // 1. Different child Win32 `HWND` inside the active window: synchronous atomic reset!
        if prev_focus != 0 && prev_focus != target_raw {
            state.sync_input_context(InputWindowContext {
                fg_hwnd: fg_raw,
                focus_hwnd: Some(target_raw),
                caret_hwnd: None,
                click_seq: Some(crate::hook::current_mouse_click_seq()),
            });
        }

        // 2. Same-HWND focus transition (Chromium/Electron/WinUI 3 tabs, chats, webviews) or browser Omnibox probe:
        // offloaded to `minkey-msaa-focus` with a `snapshot_key_seq` guard so popup lists don't disrupt typing
        // and delayed probes NEVER wipe a newly typed character!
        let same_hwnd_shift = prev_focus == target_raw && prev_sig != obj_child_sig;
        let is_browser = state.is_current_app_browser();
        let needs_probe = fg_raw == state.current_fg_hwnd()
            && (is_browser || (same_hwnd_shift && state.has_pending_buffer()));
        if !needs_probe {
            return;
        }
        if let Ok(guard) = GLOBAL_FOCUS_QUEUE.read()
            && let Some(queue) = guard.as_ref()
        {
            queue.push(FocusProbeRequest {
                expected_fg: fg_raw,
                target_hwnd: target_raw,
                id_object,
                id_child,
                same_hwnd_shift,
                snapshot_key_seq: state.current_input_key_seq(),
            });
        }
    } else if event == EVENT_SYSTEM_MOVESIZEEND
        && hwnd.0 as isize == LAST_FG_HWND.load(Ordering::Relaxed)
    {
        let fg = unsafe { GetForegroundWindow() };
        if fg == hwnd {
            let info = unsafe { inspect_hwnd(hwnd) };
            let prev_fs = LAST_FG_IS_FULLSCREEN.swap(info.is_fullscreen, Ordering::Relaxed);
            if prev_fs != info.is_fullscreen {
                state.handle_foreground_app_change(info);
            }
        }
    }
}
