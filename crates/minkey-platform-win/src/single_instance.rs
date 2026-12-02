use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, LPARAM, WPARAM};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, WM_APP};
use windows::core::PCWSTR;

const SINGLE_INSTANCE_MUTEX_NAME: &str = "Local\\MinKey_Desktop_SingleInstance_v1\0";
pub const TRAY_WND_CLASS: &str = "MinKeyTrayHiddenWndClass\0";
pub const WM_TRAY_OPEN_DASHBOARD_EXTERNAL: u32 = WM_APP + 104;

/// Holds the OS-wide named mutex ensuring only one MinKey IME instance runs at a time.
pub struct SingleInstanceGuard {
    handle: HANDLE,
}

unsafe impl Send for SingleInstanceGuard {}
unsafe impl Sync for SingleInstanceGuard {}

impl SingleInstanceGuard {
    /// Attempts to acquire the single-instance lock.
    /// If `wait_for_relaunch` is `true` (e.g. after UAC elevation restart), polls up to 3s for the
    /// previous instance to finish exiting.
    /// Returns `None` if another instance is already active (and signals it to show its Dashboard!).
    pub fn try_acquire(wait_for_relaunch: bool) -> Option<Self> {
        let name_w: Vec<u16> = SINGLE_INSTANCE_MUTEX_NAME.encode_utf16().collect();
        let deadline = Instant::now() + Duration::from_millis(if wait_for_relaunch { 3000 } else { 0 });

        loop {
            let Ok(handle) = (unsafe { CreateMutexW(None, false, PCWSTR(name_w.as_ptr())) }) else {
                return None;
            };
            let last_err = unsafe { GetLastError() };
            if last_err != ERROR_ALREADY_EXISTS {
                return Some(Self { handle });
            }

            unsafe {
                let _ = CloseHandle(handle);
            }

            if Instant::now() >= deadline {
                // Signal the already-running instance's hidden tray window to open its Dashboard!
                signal_existing_instance_open_dashboard();
                return None;
            }
            thread::sleep(Duration::from_millis(80));
        }
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.handle.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.handle);
            }
        }
    }
}

pub fn signal_existing_instance_open_dashboard() {
    let class_w: Vec<u16> = TRAY_WND_CLASS.encode_utf16().collect();
    unsafe {
        if let Ok(hwnd) = FindWindowW(PCWSTR(class_w.as_ptr()), PCWSTR::null())
            && !hwnd.0.is_null()
        {
            let _ = PostMessageW(
                hwnd,
                WM_TRAY_OPEN_DASHBOARD_EXTERNAL,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}
