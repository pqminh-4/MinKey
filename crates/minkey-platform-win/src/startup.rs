use std::env;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{
    GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
    RegSetValueExW,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetExitCodeProcess, OpenProcessToken, WaitForSingleObject,
};
use windows::Win32::UI::Shell::{
    SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};
use windows::core::PCWSTR;

const RUN_REG_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0";
const RUN_VALUE_NAME: &str = "MinKey\0";
const TASK_NAME: &str = "MinKeyAutoStart";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Detailed Windows auto-start registration state for MinKey.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct AutoStartStatus {
    pub enabled: bool,
    /// `true` when registered via Windows Task Scheduler with `RunLevel = HighestAvailable` (no UAC on logon).
    pub elevated_task: bool,
    /// `true` when registered to pass `--minimized` so MinKey launches silently to System Tray.
    pub start_minimized: bool,
}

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

/// Checks Windows Task Scheduler (`\MinKeyAutoStart`) first, then falls back to `HKCU\...\Run\MinKey`.
pub fn query_auto_start_status() -> AutoStartStatus {
    let current_exe = env::current_exe()
        .ok()
        .map(|p| p.display().to_string())
        .unwrap_or_default();

    if let Some(task) = query_scheduled_task_info() {
        let matches_exe =
            current_exe.is_empty() || task.command.eq_ignore_ascii_case(&current_exe);
        if matches_exe {
            return AutoStartStatus {
                enabled: true,
                elevated_task: task.highest_available,
                start_minimized: task.arguments.contains("--minimized"),
            };
        }
    }

    if let Some(raw_reg) = read_run_registry_value() {
        let (exe_path, minimized) = parse_run_registry_value(&raw_reg);
        let matches_exe =
            !exe_path.is_empty() && (current_exe.is_empty() || exe_path.eq_ignore_ascii_case(&current_exe));
        if matches_exe {
            return AutoStartStatus {
                enabled: true,
                elevated_task: false,
                start_minimized: minimized,
            };
        }
    }

    AutoStartStatus::default()
}

/// Checks whether MinKey is registered to auto-start on Windows sign-in (via Task Scheduler OR Registry).
pub fn is_auto_start_enabled() -> bool {
    query_auto_start_status().enabled
}

/// Configures Windows auto-start:
/// - `enabled = true, run_as_admin = true`: registers Windows Task Scheduler `\MinKeyAutoStart`
///   with `RunLevel = HighestAvailable` (auto-elevated on sign-in with zero UAC prompt!) and removes
///   any legacy `HKCU\...\Run\MinKey` entry to prevent double launch.
/// - `enabled = true, run_as_admin = false`: registers `HKCU\...\Run\MinKey` (with optional `--minimized`)
///   and removes any old Task Scheduler task.
/// - `enabled = false`: cleanly removes both Task Scheduler task and `HKCU\...\Run\MinKey`.
pub fn set_auto_start_configured(
    enabled: bool,
    run_as_admin: bool,
    start_minimized: bool,
) -> Result<AutoStartStatus, String> {
    if !enabled {
        let _ = delete_run_registry_value();
        if scheduled_task_exists() {
            delete_scheduled_task()?;
        }
        return Ok(AutoStartStatus::default());
    }

    let exe = env::current_exe().map_err(|e| format!("Không xác định được đường dẫn ứng dụng: {e}"))?;
    let exe_str = exe.display().to_string();

    if run_as_admin {
        let user_id = current_windows_user_id();
        let xml = build_scheduled_task_xml(&user_id, &exe_str, start_minimized);
        register_scheduled_task_from_xml(&xml)?;
        // Remove legacy HKCU\...\Run entry so Windows does not launch MinKey twice at logon.
        let _ = delete_run_registry_value();
        Ok(AutoStartStatus {
            enabled: true,
            elevated_task: true,
            start_minimized,
        })
    } else {
        if scheduled_task_exists() {
            delete_scheduled_task()?;
        }
        write_run_registry_value(&exe_str, start_minimized)?;
        Ok(AutoStartStatus {
            enabled: true,
            elevated_task: false,
            start_minimized,
        })
    }
}

/// Backwards-compatible wrapper that enables silent Registry auto-start or disables all auto-start entries.
pub fn set_auto_start_enabled(enabled: bool) -> Result<(), String> {
    set_auto_start_configured(enabled, false, true).map(|_| ())
}

/// Requests standard Windows UAC elevation (`ShellExecuteW` with `"runas"`) to relaunch MinKey as Administrator,
/// preserving extra flags such as `--minimized`.
pub fn request_relaunch_as_admin_with_args(extra_args: &[&str]) -> Result<(), String> {
    let exe = env::current_exe().map_err(|e| e.to_string())?;
    let exe_w: Vec<u16> = format!("{}\0", exe.display()).encode_utf16().collect();
    let verb_w: Vec<u16> = "runas\0".encode_utf16().collect();

    let mut args = vec!["--relaunch"];
    for &a in extra_args {
        if !a.is_empty() && a != "--relaunch" {
            args.push(a);
        }
    }
    let params_str = format!("{}\0", args.join(" "));
    let params_w: Vec<u16> = params_str.encode_utf16().collect();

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

/// Requests standard Windows UAC elevation (`ShellExecuteW` with `"runas"`) with `--relaunch`.
pub fn request_relaunch_as_admin() -> Result<(), String> {
    request_relaunch_as_admin_with_args(&[])
}

/// Escapes special XML characters safely for Windows Task Scheduler 1.2 XML.
pub fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn unescape_xml(input: &str) -> String {
    input
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// Builds a valid Windows Task Scheduler 1.2 XML payload for `\MinKeyAutoStart`
/// with `LogonTrigger`, `RunLevel = HighestAvailable`, battery-safe settings, and unlimited runtime.
pub fn build_scheduled_task_xml(user_id: &str, exe_path: &str, start_minimized: bool) -> String {
    let uid = escape_xml(user_id.trim());
    let cmd = escape_xml(exe_path.trim());
    let args_tag = if start_minimized {
        "\n      <Arguments>--minimized</Arguments>"
    } else {
        ""
    };
    let trigger_user = if uid.is_empty() {
        String::new()
    } else {
        format!("\n      <UserId>{uid}</UserId>")
    };
    let principal_user = if uid.is_empty() {
        String::new()
    } else {
        format!("\n      <UserId>{uid}</UserId>")
    };

    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Author>Quoc Minh</Author>
    <Description>MinKey - Next-Gen Vietnamese IME (Auto-start with Administrator privileges)</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>{trigger_user}
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">{principal_user}
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>false</AllowHardTerminate>
    <StartWhenAvailable>true</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <IdleSettings>
      <StopOnIdleEnd>false</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <WakeToRun>false</WakeToRun>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>7</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{cmd}</Command>{args_tag}
    </Exec>
  </Actions>
</Task>
"#
    )
}

/// Parses a `HKCU\...\Run` command line such as `"C:\Path\minkey-app.exe" --minimized`
/// into `(exe_path, has_minimized_flag)`.
pub fn parse_run_registry_value(raw: &str) -> (String, bool) {
    let trimmed = raw.trim_matches(|c| c == '\0' || c == ' ');
    if let Some(after_open) = trimmed.strip_prefix('"')
        && let Some(close_idx) = after_open.find('"')
    {
        let exe = after_open[..close_idx].trim().to_string();
        let rest = after_open[close_idx + 1..].trim();
        return (exe, rest.contains("--minimized"));
    }

    let mut parts = trimmed.split_whitespace();
    let exe = parts.next().unwrap_or("").to_string();
    let has_min = parts.any(|p| p.eq_ignore_ascii_case("--minimized"));
    (exe, has_min)
}

fn current_windows_user_id() -> String {
    let user = env::var("USERNAME").unwrap_or_default();
    let domain = env::var("USERDOMAIN").unwrap_or_default();
    if !domain.is_empty() && !user.is_empty() {
        format!("{domain}\\{user}")
    } else {
        user
    }
}

#[derive(Debug, Clone)]
struct ParsedTaskInfo {
    command: String,
    arguments: String,
    highest_available: bool,
}

fn scheduled_task_exists() -> bool {
    Command::new("schtasks.exe")
        .args(["/Query", "/TN", TASK_NAME])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn query_scheduled_task_info() -> Option<ParsedTaskInfo> {
    let out = Command::new("schtasks.exe")
        .args(["/Query", "/TN", TASK_NAME, "/XML"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }

    let xml = decode_schtasks_output(&out.stdout);
    let command = extract_xml_tag(&xml, "Command")
        .map(|s| unescape_xml(s.trim().trim_matches('"')))
        .unwrap_or_default();
    if command.is_empty() {
        return None;
    }
    let arguments = extract_xml_tag(&xml, "Arguments")
        .map(|s| unescape_xml(s.trim()))
        .unwrap_or_default();
    let highest_available = extract_xml_tag(&xml, "RunLevel")
        .map(|s| s.trim().eq_ignore_ascii_case("HighestAvailable"))
        .unwrap_or(false);

    Some(ParsedTaskInfo {
        command,
        arguments,
        highest_available,
    })
}

fn decode_schtasks_output(bytes: &[u8]) -> String {
    // Handle UTF-16LE BOM if Task Scheduler emits UTF-16 XML on stdout
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let (chunks, _) = bytes[2..].as_chunks::<2>();
        let units: Vec<u16> = chunks.iter().map(|&c| u16::from_le_bytes(c)).collect();
        return String::from_utf16_lossy(&units);
    }
    String::from_utf8_lossy(bytes).into_owned()
}

fn extract_xml_tag<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    Some(&xml[start..end])
}

fn write_utf16le_bom_file(path: &Path, content: &str) -> Result<(), String> {
    let mut bytes = Vec::with_capacity(2 + content.len() * 2);
    bytes.extend_from_slice(&[0xFF, 0xFE]); // UTF-16LE BOM
    for unit in content.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    fs::write(path, bytes).map_err(|e| format!("Không thể ghi file XML Task Scheduler tạm: {e}"))
}

fn register_scheduled_task_from_xml(xml: &str) -> Result<(), String> {
    let tmp_path = env::temp_dir().join(format!("minkey_task_{}.xml", std::process::id()));
    write_utf16le_bom_file(&tmp_path, xml)?;

    let res = if is_running_as_admin() {
        let out = Command::new("schtasks.exe")
            .args([
                "/Create",
                "/TN",
                TASK_NAME,
                "/XML",
                &tmp_path.display().to_string(),
                "/F",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Không thể gọi schtasks.exe: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            Err(format!("Không thể tạo tác vụ Task Scheduler quyền Admin: {err}"))
        }
    } else {
        let params = format!("/Create /TN \"{TASK_NAME}\" /XML \"{}\" /F", tmp_path.display());
        run_elevated_schtasks(&params)
    };

    let _ = fs::remove_file(&tmp_path);
    res
}

fn delete_scheduled_task() -> Result<(), String> {
    if is_running_as_admin() {
        let out = Command::new("schtasks.exe")
            .args(["/Delete", "/TN", TASK_NAME, "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Không thể gọi schtasks.exe: {e}"))?;
        if out.status.success() || !scheduled_task_exists() {
            Ok(())
        } else {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            Err(format!("Không thể xoá tác vụ Task Scheduler: {err}"))
        }
    } else {
        let params = format!("/Delete /TN \"{TASK_NAME}\" /F");
        run_elevated_schtasks(&params)
    }
}

/// Runs `schtasks.exe` via standard Windows UAC (`ShellExecuteExW` with `"runas"`) and waits for
/// completion so the caller knows immediately whether the user approved UAC and the task succeeded.
fn run_elevated_schtasks(params: &str) -> Result<(), String> {
    let verb_w: Vec<u16> = "runas\0".encode_utf16().collect();
    let file_w: Vec<u16> = "schtasks.exe\0".encode_utf16().collect();
    let params_w: Vec<u16> = format!("{params}\0").encode_utf16().collect();

    let mut sei = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: PCWSTR(verb_w.as_ptr()),
        lpFile: PCWSTR(file_w.as_ptr()),
        lpParameters: PCWSTR(params_w.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };

    unsafe {
        if ShellExecuteExW(&mut sei).is_err() {
            return Err(
                "Cần xác nhận hộp thoại UAC (Yes) 1 lần để đăng ký tự khởi động quyền Administrator."
                    .to_string(),
            );
        }
        if !sei.hProcess.is_invalid() {
            let _ = WaitForSingleObject(sei.hProcess, 60_000);
            let mut code = 1u32;
            let _ = GetExitCodeProcess(sei.hProcess, &mut code);
            let _ = CloseHandle(sei.hProcess);
            if code != 0 {
                return Err(format!(
                    "Windows Task Scheduler trả về mã lỗi ({code}) khi cấu hình tác vụ tự khởi động."
                ));
            }
        }
    }
    Ok(())
}

fn read_run_registry_value() -> Option<String> {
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
            return None;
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
            return None;
        }

        let wide_len = (buf_len as usize) / 2;
        let (chunks, _) = buf[..wide_len * 2].as_chunks::<2>();
        let wide: Vec<u16> = chunks.iter().map(|&c| u16::from_le_bytes(c)).collect();
        Some(String::from_utf16_lossy(&wide))
    }
}

fn write_run_registry_value(exe_str: &str, start_minimized: bool) -> Result<(), String> {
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

        let cmd = if start_minimized {
            format!("\"{exe_str}\" --minimized\0")
        } else {
            format!("\"{exe_str}\"\0")
        };
        let data_w: Vec<u16> = cmd.encode_utf16().collect();
        let data_bytes = std::slice::from_raw_parts(data_w.as_ptr().cast::<u8>(), data_w.len() * 2);

        let res = RegSetValueExW(
            hkey,
            PCWSTR(val_w.as_ptr()),
            0,
            REG_SZ,
            Some(data_bytes),
        )
        .ok()
        .map_err(|e| format!("Không thể ghi giá trị khởi động: {e}"));

        let _ = RegCloseKey(hkey);
        res
    }
}

fn delete_run_registry_value() -> Result<(), String> {
    unsafe {
        let subkey_w: Vec<u16> = RUN_REG_SUBKEY.encode_utf16().collect();
        let val_w: Vec<u16> = RUN_VALUE_NAME.encode_utf16().collect();
        let mut hkey = HKEY::default();

        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey_w.as_ptr()),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        )
        .is_ok()
        {
            let _ = RegDeleteValueW(hkey, PCWSTR(val_w.as_ptr()));
            let _ = RegCloseKey(hkey);
        }
        Ok(())
    }
}
