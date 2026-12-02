use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{
    GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
    RegSetValueExW,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::PCWSTR;

const RUN_REG_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0";
const RUN_VALUE_NAME: &str = "MinKey\0";

/// Checks whether the current MinKey process has Administrator (`TokenElevation`) privileges.
/// Required by Windows UIPI to type inside elevated windows (Admin Terminal, Regedit, Task Manager).
pub fn is_running_as_admin() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }

        let mut elevation = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut elevation as *mut TOKEN_ELEVATION).cast()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        )
        .is_ok();

        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}

/// Checks whether MinKey is registered under `HKCU\...\Run` AND points to the current executable path.
pub fn is_auto_start_enabled() -> bool {
    unsafe {
        let subkey_w: Vec<u16> = RUN_REG_SUBKEY.encode_utf16().collect();
        let val_w: Vec<u16> = RUN_VALUE_NAME.encode_utf16().collect();
        let mut hkey = HKEY::default();

        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey_w.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return false;
        }

        let mut buf = [0u8; 2048];
        let mut buf_len = buf.len() as u32;
        let query_ok = RegQueryValueExW(
            hkey,
            PCWSTR(val_w.as_ptr()),
            None,
            None,
            Some(buf.as_mut_ptr()),
            Some(&mut buf_len),
        )
        .is_ok();

        let _ = RegCloseKey(hkey);
        if !query_ok || buf_len < 2 {
            return false;
        }

        let wide_len = (buf_len as usize) / 2;
        let (chunks, _) = buf[..wide_len * 2].as_chunks::<2>();
        let wide: Vec<u16> = chunks
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .collect();
        let reg_val = String::from_utf16_lossy(&wide);
        let reg_trimmed = reg_val.trim_matches(|c| c == '\0' || c == '"' || c == ' ');

        match std::env::current_exe() {
            Ok(exe) => reg_trimmed.eq_ignore_ascii_case(&exe.display().to_string()),
            Err(_) => !reg_trimmed.is_empty(),
        }
    }
}

/// Enables or disables starting MinKey automatically on Windows user sign-in (`HKCU\...\Run`).
pub fn set_auto_start_enabled(enabled: bool) -> Result<(), String> {
    unsafe {
        let subkey_w: Vec<u16> = RUN_REG_SUBKEY.encode_utf16().collect();
        let val_w: Vec<u16> = RUN_VALUE_NAME.encode_utf16().collect();
        let mut hkey = HKEY::default();

        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey_w.as_ptr()),
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut hkey,
            None,
        )
        .ok()
        .map_err(|e| format!("Không thể mở khoá Registry khởi động: {e}"))?;

        let result = if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let quoted = format!("\"{}\"\0", exe.display());
            let data_w: Vec<u16> = quoted.encode_utf16().collect();
            let data_bytes =
                std::slice::from_raw_parts(data_w.as_ptr().cast::<u8>(), data_w.len() * 2);

            RegSetValueExW(
                hkey,
                PCWSTR(val_w.as_ptr()),
                0,
                REG_SZ,
                Some(data_bytes),
            )
            .ok()
            .map_err(|e| format!("Không thể ghi giá trị khởi động: {e}"))
        } else {
            let _ = RegDeleteValueW(hkey, PCWSTR(val_w.as_ptr()));
            Ok(())
        };

        let _ = RegCloseKey(hkey);
        result
    }
}

/// Requests standard Windows UAC elevation (`ShellExecuteW` with `"runas"`) to relaunch MinKey as Administrator.
pub fn request_relaunch_as_admin() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe_w: Vec<u16> = format!("{}\0", exe.display()).encode_utf16().collect();
    let verb_w: Vec<u16> = "runas\0".encode_utf16().collect();
    let params_w: Vec<u16> = "--relaunch\0".encode_utf16().collect();

    let hinst = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb_w.as_ptr()),
            PCWSTR(exe_w.as_ptr()),
            PCWSTR(params_w.as_ptr()),
            None,
            SW_SHOWNORMAL,
        )
    };

    if (hinst.0 as isize) <= 32 {
        Err("Người dùng đã từ chối hộp thoại UAC hoặc không thể nâng quyền.".to_string())
    } else {
        Ok(())
    }
}
