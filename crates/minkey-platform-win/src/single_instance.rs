use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, LPARAM, WPARAM,
};
use windows::Win32::System::Threading::{
    CreateMutexW, OpenMutexW, SYNCHRONIZATION_ACCESS_RIGHTS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, FindWindowW, GetWindowThreadProcessId, PostMessageW, WM_APP,
};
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
    /// Non-blocking check whether another MinKey instance (including an elevated Administrator instance!)
    /// is already running in this user session. Used BEFORE auto-elevation to avoid unnecessary UAC prompts
    /// when the user simply clicks the Desktop shortcut to wake up an already-running tray instance.
    pub fn is_another_instance_running() -> bool {
        let name_w: Vec<u16> = SINGLE_INSTANCE_MUTEX_NAME.encode_utf16().collect();
        unsafe {
            match OpenMutexW(
                SYNCHRONIZATION_ACCESS_RIGHTS(0x0010_0000), // SYNCHRONIZE
                false,
                PCWSTR(name_w.as_ptr()),
            ) {
                Ok(h) => {
                    let _ = CloseHandle(h);
                    true
                }
                Err(err) => err.code() == ERROR_ACCESS_DENIED.to_hresult(),
            }
        }
    }

    /// Attempts to acquire the single-instance lock.
    /// If `wait_for_relaunch` is `true` (e.g. after UAC elevation restart), polls up to 3s for the
    /// previous instance to finish exiting.
    /// Returns `None` if another instance is already active (and signals it to show its Dashboard
    /// unless `signal_dashboard` is `false`, e.g. duplicate `--minimized` launch).
    pub fn try_acquire(wait_for_relaunch: bool) -> Option<Self> {
        Self::try_acquire_with_signal(wait_for_relaunch, true)
    }

    pub fn try_acquire_with_signal(wait_for_relaunch: bool, signal_dashboard: bool) -> Option<Self> {
        let name_w: Vec<u16> = SINGLE_INSTANCE_MUTEX_NAME.encode_utf16().collect();
        let deadline =
            Instant::now() + Duration::from_millis(if wait_for_relaunch { 3500 } else { 0 });

        loop {
            match unsafe { CreateMutexW(None, false, PCWSTR(name_w.as_ptr())) } {
                Ok(handle) => {
                    let last_err = unsafe { GetLastError() };
                    if last_err != ERROR_ALREADY_EXISTS {
                        return Some(Self { handle });
                    }
                    unsafe {
                        let _ = CloseHandle(handle);
                    }
                }
                Err(err) => {
                    // When an elevated Administrator MinKey already holds the mutex, a standard-user
                    // process receives ERROR_ACCESS_DENIED — treat identically to ERROR_ALREADY_EXISTS!
                    if err.code() != ERROR_ACCESS_DENIED.to_hresult() {
                        return None;
                    }
                }
            }

            if Instant::now() >= deadline {
                if signal_dashboard {
                    signal_existing_instance_open_dashboard();
                }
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
    // Retry up to 3 seconds (75 x 40ms) in case the primary instance acquired the mutex and is still creating its tray window on cold boot.
    for attempt in 0..75 {
        unsafe {
            if let Ok(hwnd) = FindWindowW(PCWSTR(class_w.as_ptr()), PCWSTR::null())
                && !hwnd.0.is_null()
            {
                let mut pid = 0u32;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                if pid != 0 {
                    let _ = AllowSetForegroundWindow(pid);
                }
                if PostMessageW(
                    hwnd,
                    WM_TRAY_OPEN_DASHBOARD_EXTERNAL,
                    WPARAM(0),
                    LPARAM(0),
                )
                .is_ok()
                {
                    return;
                }
            }
        }
        if attempt < 74 {
            thread::sleep(Duration::from_millis(40));
        }
    }
}
