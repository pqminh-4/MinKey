use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock, RwLock, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, CountClipboardFormats, EmptyClipboard,
    GetClipboardData, GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, RemoveClipboardFormatListener, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, HWND_MESSAGE,
    MSG, PostMessageW, PostQuitMessage, PostThreadMessageW, RegisterClassW, TranslateMessage,
    UnregisterClassW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CLIPBOARDUPDATE, WM_DESTROY,
    WM_QUIT, WNDCLASSW,
};
use windows::core::PCWSTR;

use crate::state::SharedState;

const CF_BITMAP_ID: u32 = 2;
const CF_DIB_ID: u32 = 8;
const CF_UNICODETEXT_ID: u32 = 13;
const CF_HDROP_ID: u32 = 15;
const CF_DIBV5_ID: u32 = 17;
const MAX_CLIPBOARD_UTF16_UNITS: usize = 1_048_576;
const MAX_CACHED_SNIPPET_CLIPBOARD_UNITS: usize = 8_192;
const WM_CLIP_SHUTDOWN: u32 = WM_APP + 301;
const WM_CLIP_REFRESH: u32 = WM_APP + 302;

static CACHED_CLIPBOARD_TEXT: OnceLock<RwLock<String>> = OnceLock::new();
static CLIP_FORMATS: OnceLock<ExtraClipboardFormats> = OnceLock::new();
static GLOBAL_CLIP_STATE: RwLock<Option<Arc<SharedState>>> = RwLock::new(None);
static CLIP_OWNER_HWND: AtomicIsize = AtomicIsize::new(0);

struct ExtraClipboardFormats {
    png: u32,
    xml_spreadsheet: u32,
    exclude_monitor: u32,
    can_include_history: u32,
    can_upload_cloud: u32,
    viewer_ignore: u32,
    /// MinKey-private marker distinguishing our own `Win+V`-quiet clipboard restore from real
    /// password-manager secret exclusions (prevents `commit_inline_replacement` / `capture_inline_selection`
    /// self-poisoning!).
    minkey_internal_restore: u32,
}

fn extra_formats() -> &'static ExtraClipboardFormats {
    CLIP_FORMATS.get_or_init(|| unsafe {
        let reg = |name: &str| {
            let wide: Vec<u16> = format!("{name}\0").encode_utf16().collect();
            RegisterClipboardFormatW(PCWSTR(wide.as_ptr()))
        };
        ExtraClipboardFormats {
            png: reg("PNG"),
            xml_spreadsheet: reg("XML Spreadsheet"),
            exclude_monitor: reg("ExcludeClipboardContentFromMonitorProcessing"),
            can_include_history: reg("CanIncludeInClipboardHistory"),
            can_upload_cloud: reg("CanUploadClipboardContent"),
            viewer_ignore: reg("Clipboard Viewer Ignore"),
            minkey_internal_restore: reg("MinKeyInternalClipboardRestore"),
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

/// Triggers an asynchronous cache refresh on `ClipboardCacheRunner` (e.g. when the user adds or
/// enables a `{{clipboard}}` snippet at runtime so `{{clipboard}}` works immediately without re-copying).
pub fn request_clipboard_cache_refresh() {
    let raw = CLIP_OWNER_HWND.load(Ordering::SeqCst);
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

/// Returns the monotonic Windows clipboard sequence number (changes on every clipboard write).
pub fn clipboard_sequence_number() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

/// Evaluates exclusion formats while the caller ALREADY holds `OpenClipboard`.
unsafe fn is_open_clipboard_excluded_locked(fmts: &ExtraClipboardFormats) -> bool {
    unsafe {
        if (fmts.exclude_monitor != 0 && IsClipboardFormatAvailable(fmts.exclude_monitor).is_ok())
            || (fmts.viewer_ignore != 0 && IsClipboardFormatAvailable(fmts.viewer_ignore).is_ok())
        {
            return true;
        }
        // Our own restored user text carries `CanIncludeInClipboardHistory = 0` solely to prevent
        // duplicate `Win+V` entries — it is NOT a password-manager secret!
        if fmts.minkey_internal_restore != 0
            && IsClipboardFormatAvailable(fmts.minkey_internal_restore).is_ok()
        {
            return false;
        }
        if fmts.can_include_history != 0
            && IsClipboardFormatAvailable(fmts.can_include_history).is_ok()
        {
            if let Ok(handle) = GetClipboardData(fmts.can_include_history)
                && !handle.0.is_null()
            {
                let hglobal = HGLOBAL(handle.0);
                if GlobalSize(hglobal) >= 4 {
                    let ptr = GlobalLock(hglobal) as *const u32;
                    if !ptr.is_null() {
                        let excluded = *ptr == 0;
                        let _ = GlobalUnlock(hglobal);
                        return excluded;
                    }
                }
            }
            // Fail closed if `CanIncludeInClipboardHistory` exists but could not be inspected
            return true;
        }
    }
    false
}

/// Returns `true` when the active clipboard item carries privacy / password-manager exclusion flags
/// (`ExcludeClipboardContentFromMonitorProcessing`, `Clipboard Viewer Ignore`, or
/// `CanIncludeInClipboardHistory == 0` without MinKey's own restore marker). Fails closed on lock contention.
pub fn is_clipboard_excluded_from_monitoring() -> bool {
    let fmts = extra_formats();
    unsafe {
        if (fmts.exclude_monitor != 0 && IsClipboardFormatAvailable(fmts.exclude_monitor).is_ok())
            || (fmts.viewer_ignore != 0 && IsClipboardFormatAvailable(fmts.viewer_ignore).is_ok())
        {
            return true;
        }
        if fmts.minkey_internal_restore != 0
            && IsClipboardFormatAvailable(fmts.minkey_internal_restore).is_ok()
        {
            return false;
        }
        if fmts.can_include_history != 0
            && IsClipboardFormatAvailable(fmts.can_include_history).is_ok()
        {
            if !open_clipboard_with_retry() {
                // Fail closed when a password manager holds the clipboard lock!
                return true;
            }
            let excluded = is_open_clipboard_excluded_locked(fmts);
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
    // Only inspect clipboard when at least one enabled `{{clipboard}}` snippet exists:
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

    // Single atomic `OpenClipboard` lock checks exclusion flags AND reads `CF_UNICODETEXT` together,
    // eliminating the TOCTOU window where a password manager could write a secret between checks!
    let fmts = extra_formats();
    let text_opt = unsafe {
        let excluded_fast = (fmts.exclude_monitor != 0
            && IsClipboardFormatAvailable(fmts.exclude_monitor).is_ok())
            || (fmts.viewer_ignore != 0 && IsClipboardFormatAvailable(fmts.viewer_ignore).is_ok());
        if excluded_fast || !open_clipboard_with_retry() {
            None
        } else {
            let res = if is_open_clipboard_excluded_locked(fmts) {
                None
            } else {
                read_open_clipboard_utf16_locked(MAX_CACHED_SNIPPET_CLIPBOARD_UNITS)
            };
            let _ = CloseClipboard();
            res
        }
    };

    if let Ok(mut guard) = cache_slot().write() {
        *guard = text_opt.unwrap_or_default();
    }
}

/// Background message-only window (`HWND_MESSAGE`) subscribed to `WM_CLIPBOARDUPDATE`
/// so `{{clipboard}}` snippet expansions never block the low-level keyboard hook thread.
pub struct ClipboardCacheRunner {
    hwnd_raw: Arc<AtomicIsize>,
    win_tid: Arc<AtomicU32>,
    join_handle: Option<JoinHandle<()>>,
}

impl ClipboardCacheRunner {
    pub fn start(state: Arc<SharedState>) -> Self {
        if let Ok(mut slot) = GLOBAL_CLIP_STATE.write() {
            *slot = Some(state);
        }

        let hwnd_raw = Arc::new(AtomicIsize::new(0));
        let hwnd_clone = Arc::clone(&hwnd_raw);
        let win_tid = Arc::new(AtomicU32::new(0));
        let tid_clone = Arc::clone(&win_tid);
        let (ready_tx, ready_rx) = mpsc::sync_channel::<()>(1);

        let join_handle = thread::Builder::new()
            .name("minkey-clipboard-cache".to_string())
            .spawn(move || unsafe {
                let hinstance = GetModuleHandleW(None).unwrap_or_default();
                let class_name: Vec<u16> =
                    "MinKeyClipboardCacheWndClass\0".encode_utf16().collect();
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
                    let _ = UnregisterClassW(PCWSTR(class_name.as_ptr()), hinstance);
                    let _ = ready_tx.send(());
                    return;
                };

                let _ = AddClipboardFormatListener(hwnd);
                tid_clone.store(GetCurrentThreadId(), Ordering::SeqCst);
                hwnd_clone.store(hwnd.0 as isize, Ordering::SeqCst);
                CLIP_OWNER_HWND.store(hwnd.0 as isize, Ordering::SeqCst);
                refresh_cached_clipboard_text();
                let _ = ready_tx.send(());

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                CLIP_OWNER_HWND.store(0, Ordering::SeqCst);
                hwnd_clone.store(0, Ordering::SeqCst);
                tid_clone.store(0, Ordering::SeqCst);
                let _ = UnregisterClassW(PCWSTR(class_name.as_ptr()), hinstance);
            })
            .ok();

        if join_handle.is_some() {
            let _ = ready_rx.recv();
        } else {
            refresh_cached_clipboard_text();
        }

        Self {
            hwnd_raw,
            win_tid,
            join_handle,
        }
    }

    pub fn stop(&mut self) {
        let raw = self.hwnd_raw.swap(0, Ordering::SeqCst);
        let tid = self.win_tid.swap(0, Ordering::SeqCst);
        CLIP_OWNER_HWND.store(0, Ordering::SeqCst);
        if raw != 0 {
            unsafe {
                let posted = PostMessageW(
                    HWND(raw as *mut core::ffi::c_void),
                    WM_CLIP_SHUTDOWN,
                    WPARAM(0),
                    LPARAM(0),
                )
                .is_ok();
                if !posted && tid != 0 {
                    let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
                }
            }
        } else if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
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
    let res = catch_unwind(AssertUnwindSafe(|| match msg {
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
    }));
    res.unwrap_or(LRESULT(0))
}

unsafe fn open_clipboard_with_retry() -> bool {
    let owner_raw = CLIP_OWNER_HWND.load(Ordering::Relaxed);
    let owner = if owner_raw != 0 {
        HWND(owner_raw as *mut core::ffi::c_void)
    } else {
        HWND::default()
    };
    for attempt in 0..4 {
        if unsafe { OpenClipboard(owner) }.is_ok() {
            return true;
        }
        // Fallback to null HWND if `owner` belongs to a torn-down window
        if !owner.0.is_null() && unsafe { OpenClipboard(HWND::default()) }.is_ok() {
            return true;
        }
        if attempt < 3 {
            thread::sleep(Duration::from_millis(8));
        }
    }
    false
}

/// Returns `true` if the Windows Clipboard holds genuinely irreplaceable non-text data
/// (images `CF_DIB`/`CF_DIBV5`/`CF_BITMAP`/`PNG`, files `CF_HDROP`, Excel `XML Spreadsheet`,
/// OR custom application-only formats with no `CF_UNICODETEXT` such as Figma/Word/Photoshop objects).
pub fn has_irreplaceable_clipboard_content() -> bool {
    let fmts = extra_formats();
    unsafe {
        if IsClipboardFormatAvailable(CF_DIB_ID).is_ok()
            || IsClipboardFormatAvailable(CF_DIBV5_ID).is_ok()
            || IsClipboardFormatAvailable(CF_BITMAP_ID).is_ok()
            || IsClipboardFormatAvailable(CF_HDROP_ID).is_ok()
            || (fmts.png != 0 && IsClipboardFormatAvailable(fmts.png).is_ok())
            || (fmts.xml_spreadsheet != 0
                && IsClipboardFormatAvailable(fmts.xml_spreadsheet).is_ok())
        {
            return true;
        }
        // Preserve custom non-text clipboard objects (Figma vectors, Photoshop layers, Word shapes)
        // whenever formats exist on the clipboard without any `CF_UNICODETEXT` representation!
        CountClipboardFormats() > 0 && IsClipboardFormatAvailable(CF_UNICODETEXT_ID).is_err()
    }
}

unsafe fn read_open_clipboard_utf16_locked(max_units: usize) -> Option<String> {
    unsafe {
        if IsClipboardFormatAvailable(CF_UNICODETEXT_ID).is_err() {
            return None;
        }
        if let Ok(handle) = GetClipboardData(CF_UNICODETEXT_ID)
            && !handle.0.is_null()
        {
            let hglobal = HGLOBAL(handle.0);
            let alloc_units = (GlobalSize(hglobal) / std::mem::size_of::<u16>()).min(max_units);
            let ptr = GlobalLock(hglobal) as *const u16;
            if !ptr.is_null() {
                let mut result = None;
                if alloc_units > 0 {
                    let mut len = 0usize;
                    while len < alloc_units && *ptr.add(len) != 0 {
                        len += 1;
                    }
                    let slice = std::slice::from_raw_parts(ptr, len);
                    result = Some(String::from_utf16_lossy(slice));
                }
                let _ = GlobalUnlock(hglobal);
                return result;
            }
        }
        None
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
        let result = read_open_clipboard_utf16_locked(max_units);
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

/// Writes UTF-8 text into the Windows Clipboard as `CF_UNICODETEXT`, freeing `HGLOBAL` on error.
pub fn write_clipboard_text(text: &str) -> bool {
    write_clipboard_text_inner(text, ClipboardWriteKind::Normal)
}

/// Writes transient UTF-8 text (e.g. AI capture sentinel or temporary paste payload) into the
/// Windows Clipboard while excluding it from Windows `Win+V` Clipboard History, Cloud Sync,
/// and external clipboard monitors.
pub fn write_clipboard_text_transient(text: &str) -> bool {
    write_clipboard_text_inner(text, ClipboardWriteKind::TransientExcluded)
}

/// Restores the user's prior plain-text clipboard content without duplicating an entry in `Win+V`
/// Clipboard History or Cloud Sync, while NOT marking it as a password-manager secret so subsequent
/// AI captures, `commit_inline_replacement`, and `{{clipboard}}` snippets continue to work cleanly.
pub fn write_clipboard_text_restored(text: &str) -> bool {
    write_clipboard_text_inner(text, ClipboardWriteKind::QuietRestore)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ClipboardWriteKind {
    Normal,
    TransientExcluded,
    QuietRestore,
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

fn write_clipboard_text_inner(text: &str, kind: ClipboardWriteKind) -> bool {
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

        if ok {
            let fmts = extra_formats();
            let zero_dword = 0u32.to_le_bytes();
            match kind {
                ClipboardWriteKind::Normal => {}
                ClipboardWriteKind::TransientExcluded => {
                    let _ = set_clipboard_bytes(fmts.exclude_monitor, &zero_dword);
                    let _ = set_clipboard_bytes(fmts.can_include_history, &zero_dword);
                    let _ = set_clipboard_bytes(fmts.can_upload_cloud, &zero_dword);
                }
                ClipboardWriteKind::QuietRestore => {
                    let _ = set_clipboard_bytes(fmts.can_include_history, &zero_dword);
                    let _ = set_clipboard_bytes(fmts.can_upload_cloud, &zero_dword);
                    let _ = set_clipboard_bytes(fmts.minkey_internal_restore, &1u32.to_le_bytes());
                }
            }
        }

        let _ = CloseClipboard();
        ok
    }
}
