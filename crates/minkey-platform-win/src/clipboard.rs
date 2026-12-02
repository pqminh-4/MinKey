use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};

const CF_BITMAP_ID: u32 = 2;
const CF_DIB_ID: u32 = 8;
const CF_UNICODETEXT_ID: u32 = 13;
const CF_HDROP_ID: u32 = 15;
const MAX_CLIPBOARD_UTF16_UNITS: usize = 1_048_576;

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

/// Returns `true` if the Windows Clipboard currently holds non-text rich data (images or copied files).
pub fn has_non_text_clipboard_content() -> bool {
    unsafe {
        IsClipboardFormatAvailable(CF_DIB_ID).is_ok()
            || IsClipboardFormatAvailable(CF_BITMAP_ID).is_ok()
            || IsClipboardFormatAvailable(CF_HDROP_ID).is_ok()
    }
}

/// Reads plain UTF-8 text from the Windows Clipboard (`CF_UNICODETEXT`) safely with bounded size & retry.
/// Returns `None` if Clipboard is locked by another process or holds non-text data.
pub fn read_clipboard_text() -> Option<String> {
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
            let alloc_units = (GlobalSize(hglobal) / std::mem::size_of::<u16>())
                .min(MAX_CLIPBOARD_UTF16_UNITS);
            let ptr = GlobalLock(hglobal) as *const u16;
            if !ptr.is_null() && alloc_units > 0 {
                let mut len = 0usize;
                while len < alloc_units && *ptr.add(len) != 0 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(ptr, len);
                result = Some(String::from_utf16_lossy(slice));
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

/// Writes UTF-8 text into the Windows Clipboard as `CF_UNICODETEXT`, freeing `HGLOBAL` on error.
pub fn write_clipboard_text(text: &str) -> bool {
    unsafe {
        if !open_clipboard_with_retry() {
            return false;
        }
        let _ = EmptyClipboard();

        let mut utf16: Vec<u16> = text.encode_utf16().collect();
        utf16.push(0);
        let byte_len = utf16.len() * std::mem::size_of::<u16>();

        let mut ok = false;
        if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, byte_len)
            && !hmem.0.is_null()
        {
            let dst = GlobalLock(hmem) as *mut u16;
            if !dst.is_null() {
                std::ptr::copy_nonoverlapping(utf16.as_ptr(), dst, utf16.len());
                let _ = GlobalUnlock(hmem);
                ok = SetClipboardData(CF_UNICODETEXT_ID, HANDLE(hmem.0)).is_ok();
            }
            // Per Win32 contract: if `SetClipboardData` did NOT take ownership, caller MUST free `hmem`.
            if !ok {
                let _ = GlobalFree(hmem);
            }
        }

        let _ = CloseClipboard();
        ok
    }
}
