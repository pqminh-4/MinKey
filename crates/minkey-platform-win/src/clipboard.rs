use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, OnceLock, RwLock, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData,
    GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, RemoveClipboardFormatListener, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, HWND_MESSAGE,
    MSG, PostMessageW, PostQuitMessage, RegisterClassW, TranslateMessage, UnregisterClassW,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CLIPBOARDUPDATE, WM_DESTROY, WNDCLASSW,
};
use windows::core::PCWSTR;

use crate::state::SharedState;

const CF_BITMAP_ID: u32 = 2;
const CF_DIB_ID: u32 = 8;
const CF_UNICODETEXT_ID: u32 = 13;
const CF_HDROP_ID: u32 = 15;
const CF_DIBV5_ID: u32 = 17;
const MAX_CLIPBOARD_UTF16_UNITS: usize = 1_048_576;
const MAX_CLIPBOARD_RTF_BYTES: usize = 8 * 1024 * 1024;
const MAX_CACHED_SNIPPET_CLIPBOARD_UNITS: usize = 8_192;
const WM_CLIP_SHUTDOWN: u32 = WM_APP + 301;
const WM_CLIP_REFRESH: u32 = WM_APP + 302;

static CACHED_CLIPBOARD_TEXT: OnceLock<RwLock<String>> = OnceLock::new();
static CLIP_FORMATS: OnceLock<ExtraClipboardFormats> = OnceLock::new();
static GLOBAL_CLIP_STATE: RwLock<Option<Arc<SharedState>>> = RwLock::new(None);
static GLOBAL_CLIP_HWND: AtomicIsize = AtomicIsize::new(0);

struct ExtraClipboardFormats {
    png: u32,
    html: u32,
    rtf: u32,
    xml_spreadsheet: u32,
    exclude_monitor: u32,
    can_include_history: u32,
    can_upload_cloud: u32,
    viewer_ignore: u32,
}

fn extra_formats() -> &'static ExtraClipboardFormats {
    CLIP_FORMATS.get_or_init(|| unsafe {
        let reg = |name: &str| {
            let wide: Vec<u16> = format!("{name}\0").encode_utf16().collect();
            RegisterClipboardFormatW(PCWSTR(wide.as_ptr()))
        };
        ExtraClipboardFormats {
            png: reg("PNG"),
            html: reg("HTML Format"),
            rtf: reg("Rich Text Format"),
            xml_spreadsheet: reg("XML Spreadsheet"),
            exclude_monitor: reg("ExcludeClipboardContentFromMonitorProcessing"),
            can_include_history: reg("CanIncludeInClipboardHistory"),
            can_upload_cloud: reg("CanUploadClipboardContent"),
            viewer_ignore: reg("Clipboard Viewer Ignore"),
        }
    })
}

fn cache_slot() -> &'static RwLock<String> {
    CACHED_CLIPBOARD_TEXT.get_or_init(|| RwLock::new(String::new()))
}

fn clear_cached_clipboard_text() {
    if let Ok(mut guard) = cache_slot().write() {
        guard.clear();
    }
}

/// Returns the monotonic Windows clipboard sequence number (changes on every clipboard write).
pub fn clipboard_sequence_number() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

/// Returns `true` when the active clipboard item carries privacy / password-manager exclusion flags
/// (`ExcludeClipboardContentFromMonitorProcessing`, `Clipboard Viewer Ignore`, or
/// `CanIncludeInClipboardHistory == 0`) (`BUG-11`).
pub fn is_clipboard_excluded_from_monitoring() -> bool {
    let fmts = extra_formats();
    unsafe {
        if (fmts.exclude_monitor != 0 && IsClipboardFormatAvailable(fmts.exclude_monitor).is_ok())
            || (fmts.viewer_ignore != 0 && IsClipboardFormatAvailable(fmts.viewer_ignore).is_ok())
        {
            return true;
        }
        if fmts.can_include_history != 0
            && IsClipboardFormatAvailable(fmts.can_include_history).is_ok()
            && open_clipboard_with_retry()
        {
            let mut excluded = false;
            if let Ok(handle) = GetClipboardData(fmts.can_include_history)
                && !handle.0.is_null()
            {
                let hglobal = HGLOBAL(handle.0);
                if GlobalSize(hglobal) >= 4 {
                    let ptr = GlobalLock(hglobal) as *const u32;
                    if !ptr.is_null() {
                        excluded = *ptr == 0;
                        let _ = GlobalUnlock(hglobal);
                    }
                }
            }
            let _ = CloseClipboard();
            return excluded;
        }
    }
    false
}

/// Lock-free / non-blocking read of the most recently observed clipboard text (capped at 8K UTF-16 units).
/// Safe to call inside `WH_KEYBOARD_LL` — NEVER calls `OpenClipboard`, NEVER sleeps, NEVER triggers `WM_RENDERFORMAT`!
pub fn read_cached_clipboard_text() -> String {
    cache_slot()
        .try_read()
        .map(|g| g.clone())
        .unwrap_or_default()
}

fn refresh_cached_clipboard_text() {
    // Only inspect clipboard when at least one enabled `{{clipboard}}` snippet exists (`BUG-11`):
    // avoids forcing Excel/Word delayed rendering and never touches secrets when unneeded!
    let should_monitor = GLOBAL_CLIP_STATE
        .read()
        .ok()
        .and_then(|g| g.as_ref().map(|s| s.has_clipboard_snippet()))
        .unwrap_or(false);
    if !should_monitor {
        clear_cached_clipboard_text();
        return;
    }

    // Honor password manager exclusion formats (1Password, Bitwarden, KeePass, Windows Hello)!
    if is_clipboard_excluded_from_monitoring() {
        clear_cached_clipboard_text();
        return;
    }

    let text = read_clipboard_text_capped(MAX_CACHED_SNIPPET_CLIPBOARD_UNITS).unwrap_or_default();
    if let Ok(mut guard) = cache_slot().write() {
        *guard = text;
    }
}

/// Schedules an asynchronous off-hook refresh of the cached `{{clipboard}}` snippet text
/// (called when the user enables or adds a `{{clipboard}}` snippet while clipboard already holds text — `P1-11`).
pub fn request_clipboard_cache_refresh() {
    let raw = GLOBAL_CLIP_HWND.load(Ordering::SeqCst);
    if raw != 0 {
        unsafe {
            let _ = PostMessageW(
                HWND(raw as *mut core::ffi::c_void),
                WM_CLIP_REFRESH,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

/// Background message-only window (`HWND_MESSAGE`) subscribed to `WM_CLIPBOARDUPDATE`
/// so `{{clipboard}}` snippet expansions never block the low-level keyboard hook thread.
pub struct ClipboardCacheRunner {
    hwnd_raw: Arc<AtomicIsize>,
    join_handle: Option<JoinHandle<()>>,
}

impl ClipboardCacheRunner {
    pub fn start(state: Arc<SharedState>) -> Self {
        if let Ok(mut slot) = GLOBAL_CLIP_STATE.write() {
            *slot = Some(state);
        }
        refresh_cached_clipboard_text();

        let hwnd_raw = Arc::new(AtomicIsize::new(0));
        let hwnd_clone = Arc::clone(&hwnd_raw);
        let (ready_tx, ready_rx) = mpsc::sync_channel::<()>(1);

        let join_handle = thread::Builder::new()
            .name("minkey-clipboard-cache".to_string())
            .spawn(move || unsafe {
                let hinstance = GetModuleHandleW(None).unwrap_or_default();
                let class_name: Vec<u16> = "MinKeyClipboardCacheWndClass\0".encode_utf16().collect();
                let wc = WNDCLASSW {
                    lpfnWndProc: Some(clipboard_cache_wnd_proc),
                    hInstance: hinstance.into(),
                    lpszClassName: PCWSTR(class_name.as_ptr()),
                    ..Default::default()
                };
                let _ = RegisterClassW(&wc);

                let Ok(hwnd) = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    PCWSTR(class_name.as_ptr()),
                    PCWSTR(class_name.as_ptr()),
                    WINDOW_STYLE(0),
                    0,
                    0,
                    0,
                    0,
                    HWND_MESSAGE,
                    None,
                    hinstance,
                    None,
                ) else {
                    let _ = ready_tx.send(());
                    return;
                };

                let _ = AddClipboardFormatListener(hwnd);
                GLOBAL_CLIP_HWND.store(hwnd.0 as isize, Ordering::SeqCst);
                hwnd_clone.store(hwnd.0 as isize, Ordering::SeqCst);
                let _ = ready_tx.send(());

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                let _ = UnregisterClassW(PCWSTR(class_name.as_ptr()), hinstance);
            })
            .expect("failed to spawn minkey-clipboard-cache");

        let _ = ready_rx.recv();

        Self {
            hwnd_raw,
            join_handle: Some(join_handle),
        }
    }

    pub fn stop(&mut self) {
        GLOBAL_CLIP_HWND.store(0, Ordering::SeqCst);
        let raw = self.hwnd_raw.swap(0, Ordering::SeqCst);
        if raw != 0 {
            unsafe {
                let _ = PostMessageW(
                    HWND(raw as *mut core::ffi::c_void),
                    WM_CLIP_SHUTDOWN,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
        if let Some(h) = self.join_handle.take() {
            let _ = h.join();
        }
        clear_cached_clipboard_text();
        if let Ok(mut slot) = GLOBAL_CLIP_STATE.write() {
            *slot = None;
        }
    }
}

impl Drop for ClipboardCacheRunner {
    fn drop(&mut self) {
        self.stop();
    }
}

unsafe extern "system" fn clipboard_cache_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CLIPBOARDUPDATE | WM_CLIP_REFRESH => {
            refresh_cached_clipboard_text();
            LRESULT(0)
        }
        WM_CLIP_SHUTDOWN => {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            unsafe {
                let _ = RemoveClipboardFormatListener(hwnd);
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe fn open_clipboard_with_retry() -> bool {
    for attempt in 0..4 {
        if unsafe { OpenClipboard(None) }.is_ok() {
            return true;
        }
        if attempt < 3 {
            thread::sleep(Duration::from_millis(8));
        }
    }
    false
}

/// Returns `true` if the Windows Clipboard holds genuinely irreplaceable non-text data
/// (images `CF_DIB`/`CF_DIBV5`/`CF_BITMAP`/`PNG`, files `CF_HDROP`, or Excel `XML Spreadsheet`),
/// excluding `HTML Format` / `Rich Text Format` which browsers & code editors always bundle with plain text (`BUG-12`).
pub fn has_irreplaceable_clipboard_content() -> bool {
    let fmts = extra_formats();
    unsafe {
        IsClipboardFormatAvailable(CF_DIB_ID).is_ok()
            || IsClipboardFormatAvailable(CF_DIBV5_ID).is_ok()
            || IsClipboardFormatAvailable(CF_BITMAP_ID).is_ok()
            || IsClipboardFormatAvailable(CF_HDROP_ID).is_ok()
            || (fmts.png != 0 && IsClipboardFormatAvailable(fmts.png).is_ok())
            || (fmts.xml_spreadsheet != 0
                && IsClipboardFormatAvailable(fmts.xml_spreadsheet).is_ok())
    }
}

/// Returns `true` if the Windows Clipboard currently holds any rich or non-text data (images, files, HTML, RTF, Excel).
pub fn has_non_text_clipboard_content() -> bool {
    let fmts = extra_formats();
    unsafe {
        has_irreplaceable_clipboard_content()
            || (fmts.html != 0 && IsClipboardFormatAvailable(fmts.html).is_ok())
            || (fmts.rtf != 0 && IsClipboardFormatAvailable(fmts.rtf).is_ok())
    }
}

/// Reads plain UTF-8 text from the Windows Clipboard (`CF_UNICODETEXT`) safely with bounded size & retry.
/// Returns `None` if Clipboard is locked by another process or holds non-text data.
pub fn read_clipboard_text() -> Option<String> {
    read_clipboard_text_capped(MAX_CLIPBOARD_UTF16_UNITS)
}

fn read_clipboard_text_capped(max_units: usize) -> Option<String> {
    unsafe {
        if IsClipboardFormatAvailable(CF_UNICODETEXT_ID).is_err() {
            return None;
        }
        if !open_clipboard_with_retry() {
            return None;
        }

        let mut result = None;
        if let Ok(handle) = GetClipboardData(CF_UNICODETEXT_ID)
            && !handle.0.is_null()
        {
            let hglobal = HGLOBAL(handle.0);
            let alloc_units =
                (GlobalSize(hglobal) / std::mem::size_of::<u16>()).min(max_units);
            let ptr = GlobalLock(hglobal) as *const u16;
            if !ptr.is_null() {
                if alloc_units > 0 {
                    let mut len = 0usize;
                    while len < alloc_units && *ptr.add(len) != 0 {
                        len += 1;
                    }
                    let slice = std::slice::from_raw_parts(ptr, len);
                    result = Some(String::from_utf16_lossy(slice));
                }
                let _ = GlobalUnlock(hglobal);
            }
        }

        let _ = CloseClipboard();
        result
    }
}

/// Empties the Windows Clipboard cleanly.
pub fn clear_clipboard() -> bool {
    unsafe {
        if !open_clipboard_with_retry() {
            return false;
        }
        let ok = EmptyClipboard().is_ok();
        let _ = CloseClipboard();
        ok
    }
}

/// Reads `Rich Text Format` (RTF) bytes from the Windows Clipboard when present (`P1-08`).
pub fn read_clipboard_rtf() -> Option<String> {
    let rtf_fmt = extra_formats().rtf;
    if rtf_fmt == 0 {
        return None;
    }
    unsafe {
        if IsClipboardFormatAvailable(rtf_fmt).is_err() {
            return None;
        }
        if !open_clipboard_with_retry() {
            return None;
        }

        let mut result = None;
        if let Ok(handle) = GetClipboardData(rtf_fmt)
            && !handle.0.is_null()
        {
            let hglobal = HGLOBAL(handle.0);
            let alloc_bytes = GlobalSize(hglobal).min(MAX_CLIPBOARD_RTF_BYTES);
            let ptr = GlobalLock(hglobal) as *const u8;
            if !ptr.is_null() {
                if alloc_bytes > 0 {
                    let mut len = 0usize;
                    while len < alloc_bytes && *ptr.add(len) != 0 {
                        len += 1;
                    }
                    let slice = std::slice::from_raw_parts(ptr, len);
                    result = Some(String::from_utf8_lossy(slice).into_owned());
                }
                let _ = GlobalUnlock(hglobal);
            }
        }

        let _ = CloseClipboard();
        result
    }
}

/// Writes both plain `CF_UNICODETEXT` and `Rich Text Format` (`RTF`) in a single atomic
/// Windows Clipboard transaction so formatted Word/Outlook/Excel text keeps its styling (`P1-08`).
pub fn write_clipboard_text_and_rtf(plain_text: &str, rtf_stream: &str) -> bool {
    let rtf_fmt = extra_formats().rtf;
    unsafe {
        if !open_clipboard_with_retry() {
            return false;
        }
        if EmptyClipboard().is_err() {
            let _ = CloseClipboard();
            return false;
        }

        let mut utf16: Vec<u16> = plain_text.encode_utf16().collect();
        utf16.push(0);
        let plain_bytes = std::slice::from_raw_parts(
            utf16.as_ptr().cast::<u8>(),
            utf16.len() * std::mem::size_of::<u16>(),
        );
        let plain_ok = set_clipboard_bytes(CF_UNICODETEXT_ID, plain_bytes);

        if plain_ok && rtf_fmt != 0 && !rtf_stream.is_empty() {
            let mut rtf_bytes = Vec::with_capacity(rtf_stream.len() + 1);
            rtf_bytes.extend_from_slice(rtf_stream.as_bytes());
            rtf_bytes.push(0);
            let _ = set_clipboard_bytes(rtf_fmt, &rtf_bytes);
        }

        let _ = CloseClipboard();
        plain_ok
    }
}

/// Writes UTF-8 text into the Windows Clipboard as `CF_UNICODETEXT`, freeing `HGLOBAL` on error.
pub fn write_clipboard_text(text: &str) -> bool {
    write_clipboard_text_inner(text, false)
}

/// Writes transient UTF-8 text into the Windows Clipboard while excluding it from
/// Windows 10/11 Clipboard History (`Win+V`), Cloud Sync, and clipboard monitors!
pub fn write_clipboard_text_transient(text: &str) -> bool {
    write_clipboard_text_inner(text, true)
}

unsafe fn set_clipboard_bytes(format_id: u32, data: &[u8]) -> bool {
    if format_id == 0 || data.is_empty() {
        return false;
    }
    let mut ok = false;
    if let Ok(hmem) = unsafe { GlobalAlloc(GMEM_MOVEABLE, data.len()) }
        && !hmem.0.is_null()
    {
        let dst = unsafe { GlobalLock(hmem) } as *mut u8;
        if !dst.is_null() {
            unsafe {
                std::ptr::copy_nonoverlapping(data.as_ptr(), dst, data.len());
                let _ = GlobalUnlock(hmem);
                ok = SetClipboardData(format_id, HANDLE(hmem.0)).is_ok();
            }
        }
        if !ok {
            unsafe {
                let _ = GlobalFree(hmem);
            }
        }
    }
    ok
}

fn write_clipboard_text_inner(text: &str, transient_exclude_history: bool) -> bool {
    unsafe {
        if !open_clipboard_with_retry() {
            return false;
        }
        if EmptyClipboard().is_err() {
            let _ = CloseClipboard();
            return false;
        }

        let mut utf16: Vec<u16> = text.encode_utf16().collect();
        utf16.push(0);
        let byte_slice = std::slice::from_raw_parts(
            utf16.as_ptr().cast::<u8>(),
            utf16.len() * std::mem::size_of::<u16>(),
        );
        let ok = set_clipboard_bytes(CF_UNICODETEXT_ID, byte_slice);

        if ok && transient_exclude_history {
            let fmts = extra_formats();
            let zero_dword = 0u32.to_le_bytes();
            let _ = set_clipboard_bytes(fmts.exclude_monitor, &zero_dword);
            let _ = set_clipboard_bytes(fmts.can_include_history, &zero_dword);
            let _ = set_clipboard_bytes(fmts.can_upload_cloud, &zero_dword);
        }

        let _ = CloseClipboard();
        ok
    }
}
