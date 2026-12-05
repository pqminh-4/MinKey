use std::env;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{
    CloseHandle, E_ACCESSDENIED, ERROR_MORE_DATA, GetLastError, HANDLE, HLOCAL, LocalFree,
    WAIT_OBJECT_0,
};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{
    DuplicateTokenEx, GetTokenInformation, SecurityImpersonation, TOKEN_ADJUST_DEFAULT,
    TOKEN_ADJUST_SESSIONID, TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_ELEVATION, TOKEN_QUERY,
    TOKEN_USER, TokenElevation, TokenPrimary, TokenUser,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows::Win32::System::Recovery::UnregisterApplicationRestart;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_BINARY, REG_EXPAND_SZ,
    REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE, RegCloseKey, RegCreateKeyExW,
    RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::TaskScheduler::{
    IExecAction, ITaskService, TASK_CREATE_OR_UPDATE, TASK_LOGON_INTERACTIVE_TOKEN,
    TASK_RUNLEVEL_HIGHEST, TASK_RUNLEVEL_TYPE, TaskScheduler,
};
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, CreateProcessWithTokenW, GetCurrentProcess, GetExitCodeProcess,
    LOGON_WITH_PROFILE, OpenProcess, OpenProcessToken, PROCESS_CREATION_FLAGS,
    PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, STARTUPINFOW, WaitForSingleObject,
};
use windows::Win32::UI::Shell::{
    SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetShellWindow, GetWindowThreadProcessId, SW_HIDE, SW_SHOWNORMAL,
};
use windows::core::{BSTR, Interface, PCWSTR, PWSTR, VARIANT};

const RUN_REG_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0";
const STARTUP_APPROVED_RUN_SUBKEY: &str =
    "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run\0";
const RUN_VALUE_NAME: &str = "MinKey\0";
const LEGACY_TASK_NAME: &str = "MinKeyAutoStart";

/// Detailed Windows auto-start registration state for MinKey.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct AutoStartStatus {
    pub enabled: bool,
    /// `true` when registered via Windows Task Scheduler with `RunLevel = HighestAvailable` (no UAC on logon).
    pub elevated_task: bool,
    /// `true` when registered to pass `--minimized` so MinKey launches silently to System Tray.
    pub start_minimized: bool,
    /// `true` when an elevated task exists on disk but could not be inspected without Administrator privileges.
    #[serde(default)]
    pub elevated_task_access_denied: bool,
    /// `true` when BOTH a Scheduled Task AND a leftover `HKCU\...\Run\MinKey` entry exist simultaneously
    /// (which can cause Windows to launch a second instance at logon and wake up the Dashboard).
    #[serde(default)]
    pub has_duplicate_run_entry: bool,
}

impl AutoStartStatus {
    /// Returns `true` when Windows' actual auto-start registration is out of sync with the desired
    /// `(desired_elevated, desired_minimized)` configuration or still has a duplicate `HKCU\...\Run` entry.
    pub fn needs_sync(&self, desired_elevated: bool, desired_minimized: bool) -> bool {
        if !self.enabled {
            return false;
        }
        if self.has_duplicate_run_entry {
            return true;
        }
        if self.elevated_task != desired_elevated {
            return true;
        }
        if self.elevated_task_access_denied {
            return false;
        }
        self.start_minimized != desired_minimized
    }
}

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

/// Resolves an absolute binary path inside Windows' real `System32` directory (prevents CWD binary hijacking).
pub fn system32_binary(binary_name: &str) -> PathBuf {
    let mut buf = [0u16; 512];
    let len = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
    let base = if len > 0 && len < buf.len() {
        PathBuf::from(String::from_utf16_lossy(&buf[..len]))
    } else {
        PathBuf::from(r"C:\Windows\System32")
    };
    base.join(binary_name)
}

/// Checks whether the current MinKey process has Administrator (`TokenElevation`) privileges.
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

/// Returns the authentic Windows user SID string (e.g. `S-1-5-21-...`) queried directly from the process token
/// (immune to `USERNAME`/`USERDOMAIN` spoofing and fully compatible with Microsoft/Entra ID & Vietnamese usernames).
pub fn current_windows_user_sid() -> Option<String> {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return None;
        }

        let mut needed = 0u32;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut needed);
        if needed == 0 {
            let _ = CloseHandle(token);
            return None;
        }

        let mut buf = vec![0u8; needed as usize];
        let ok = GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr().cast()),
            needed,
            &mut needed,
        )
        .is_ok();
        let _ = CloseHandle(token);
        if !ok {
            return None;
        }

        let user = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut sid_pwstr = PWSTR::null();
        if ConvertSidToStringSidW(user.User.Sid, &mut sid_pwstr).is_err() || sid_pwstr.0.is_null() {
            return None;
        }
        let sid_str = sid_pwstr.to_string().ok();
        let _ = LocalFree(HLOCAL(sid_pwstr.0.cast()));
        sid_str
    }
}

/// Per-user Task Scheduler name (`MinKeyAutoStart_<RID_OR_SID>`) preventing multi-user collisions on shared PCs.
pub fn current_user_task_name() -> String {
    if let Some(sid) = current_windows_user_sid() {
        let safe_sid: String = sid
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        if !safe_sid.is_empty() {
            return format!("MinKeyAutoStart_{safe_sid}");
        }
    }
    LEGACY_TASK_NAME.to_string()
}

/// Verifies that `exe_path` resides inside an Administrator-write-protected Windows directory
/// (`Program Files`, `Program Files (x86)`, or `Windows`) so registering a silent `HighestAvailable`
/// scheduled task can NEVER create a Medium-to-High Local Privilege Escalation vector!
pub fn is_exe_in_admin_protected_dir(exe_path: &Path) -> bool {
    let canonical = exe_path
        .canonicalize()
        .unwrap_or_else(|_| exe_path.to_path_buf());
    let norm = normalize_win_path_for_prefix(&canonical);

    for env_key in ["ProgramFiles", "ProgramFiles(x86)", "SystemRoot"] {
        if let Ok(dir) = env::var(env_key) {
            let dir_path = PathBuf::from(dir);
            let dir_canon = dir_path.canonicalize().unwrap_or(dir_path);
            let dir_norm = normalize_win_path_for_prefix(&dir_canon);
            if !dir_norm.is_empty() && norm.starts_with(&format!("{dir_norm}\\")) {
                return true;
            }
        }
    }
    false
}

fn normalize_win_path_for_prefix(p: &Path) -> String {
    let s = p.to_string_lossy().to_ascii_lowercase();
    let stripped = s.strip_prefix(r"\\?\").unwrap_or(&s);
    stripped.trim_end_matches('\\').to_string()
}

/// Returns `true` if the currently running binary is installed in an Admin-protected location
/// (`C:\Program Files\MinKey`) eligible for silent elevated Task Scheduler auto-start.
pub fn can_use_elevated_auto_start() -> bool {
    env::current_exe()
        .map(|p| is_exe_in_admin_protected_dir(&p))
        .unwrap_or(false)
}

/// Quotes a single Windows command-line argument safely per `CommandLineToArgvW` rules.
pub fn quote_windows_arg(arg: &str) -> Result<String, String> {
    if arg.contains('\0') {
        return Err("Tham số dòng lệnh không được chứa ký tự NUL.".to_string());
    }
    if arg.is_empty() {
        return Ok("\"\"".to_string());
    }
    let needs_quotes = arg.chars().any(|c| matches!(c, ' ' | '\t' | '\n' | '\x0b' | '"'));
    if !needs_quotes {
        return Ok(arg.to_string());
    }
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        if ch == '\\' {
            backslashes += 1;
        } else if ch == '"' {
            for _ in 0..(backslashes * 2 + 1) {
                out.push('\\');
            }
            out.push('"');
            backslashes = 0;
        } else {
            for _ in 0..backslashes {
                out.push('\\');
            }
            backslashes = 0;
            out.push(ch);
        }
    }
    for _ in 0..(backslashes * 2) {
        out.push('\\');
    }
    out.push('"');
    Ok(out)
}

/// Opens an `https://` or `http://` URL in the user's default browser **de-elevated** as Standard User
/// (never spawning an elevated Administrator browser or invoking `cmd.exe`!).
pub fn open_url_unelevated(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://"))
        || trimmed.chars().any(|c| c.is_control() || c == '"')
    {
        return Err("URL không hợp lệ (chỉ chấp nhận http:// hoặc https://).".to_string());
    }

    let explorer_exe = env::var("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(r"C:\Windows"))
        .join("explorer.exe");

    if is_running_as_admin() {
        let quoted_url = quote_windows_arg(trimmed)?;
        if spawn_unelevated_process(&explorer_exe, &quoted_url, false).is_ok() {
            return Ok(());
        }
    }

    // Standard-user path (or fallback if Explorer shell window is unavailable)
    let verb_w: Vec<u16> = "open\0".encode_utf16().collect();
    let url_w: Vec<u16> = format!("{trimmed}\0").encode_utf16().collect();
    let hinst = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb_w.as_ptr()),
            PCWSTR(url_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if (hinst.0 as isize) <= 32 {
        Err("Không thể mở trình duyệt mặc định.".to_string())
    } else {
        Ok(())
    }
}

/// Spawns `exe_path` with `raw_args` under the **medium-integrity Explorer shell token** when MinKey
/// is running elevated as Administrator (eliminating Medium-to-High privilege leakage to terminals/CLIs/browsers!).
pub fn spawn_unelevated_process(
    exe_path: &Path,
    raw_args: &str,
    hide_window: bool,
) -> Result<(), String> {
    unsafe {
        let shell_hwnd = GetShellWindow();
        if shell_hwnd.0.is_null() {
            return Err("Không tìm thấy cửa sổ Windows Explorer Shell.".to_string());
        }

        let mut shell_pid = 0u32;
        GetWindowThreadProcessId(shell_hwnd, Some(&mut shell_pid));
        if shell_pid == 0 {
            return Err("Không xác định được PID của Explorer.".to_string());
        }

        let shell_proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, shell_pid)
            .map_err(|e| format!("Không thể mở tiến trình Explorer: {e}"))?;

        let mut shell_token = HANDLE::default();
        let open_res = OpenProcessToken(shell_proc, TOKEN_DUPLICATE, &mut shell_token);
        let _ = CloseHandle(shell_proc);
        open_res.map_err(|e| format!("Không thể lấy token Explorer: {e}"))?;

        let mut primary_token = HANDLE::default();
        let dup_res = DuplicateTokenEx(
            shell_token,
            TOKEN_ASSIGN_PRIMARY
                | TOKEN_DUPLICATE
                | TOKEN_QUERY
                | TOKEN_ADJUST_DEFAULT
                | TOKEN_ADJUST_SESSIONID,
            None,
            SecurityImpersonation,
            TokenPrimary,
            &mut primary_token,
        );
        let _ = CloseHandle(shell_token);
        dup_res.map_err(|e| format!("Không thể nhân bản token Standard User: {e}"))?;

        let exe_quoted = quote_windows_arg(&exe_path.display().to_string())?;
        let full_cmd = if raw_args.trim().is_empty() {
            exe_quoted
        } else {
            format!("{exe_quoted} {raw_args}")
        };
        let mut cmd_w: Vec<u16> = format!("{full_cmd}\0").encode_utf16().collect();
        let exe_w: Vec<u16> = format!("{}\0", exe_path.display()).encode_utf16().collect();

        let si = STARTUPINFOW {
            cb: std::mem::size_of::<STARTUPINFOW>() as u32,
            ..Default::default()
        };
        let mut pi = PROCESS_INFORMATION::default();
        let flags = if hide_window {
            CREATE_NO_WINDOW
        } else {
            PROCESS_CREATION_FLAGS(0)
        };

        let create_res = CreateProcessWithTokenW(
            primary_token,
            LOGON_WITH_PROFILE,
            PCWSTR(exe_w.as_ptr()),
            PWSTR(cmd_w.as_mut_ptr()),
            flags,
            None,
            PCWSTR::null(),
            &si,
            &mut pi,
        );
        let _ = CloseHandle(primary_token);

        match create_res {
            Ok(()) => {
                if !pi.hThread.is_invalid() {
                    let _ = CloseHandle(pi.hThread);
                }
                if !pi.hProcess.is_invalid() {
                    let _ = CloseHandle(pi.hProcess);
                }
                Ok(())
            }
            Err(e) => Err(format!("Không thể khởi chạy tiến trình hạ quyền: {e}")),
        }
    }
}

fn paths_match_win(a: &str, b: &str) -> bool {
    let norm_a = normalize_win_path_for_prefix(Path::new(a.trim().trim_matches('"')));
    let norm_b = normalize_win_path_for_prefix(Path::new(b.trim().trim_matches('"')));
    !norm_a.is_empty() && norm_a == norm_b
}

/// Checks Windows Task Scheduler via native COM `ITaskService` (no `schtasks.exe`, full Unicode support!),
/// then falls back to `HKCU\...\Run\MinKey`, while also detecting any leftover duplicate `Run` entry.
pub fn query_auto_start_status() -> AutoStartStatus {
    let current_exe = env::current_exe()
        .ok()
        .map(|p| p.display().to_string())
        .unwrap_or_default();

    let raw_run_reg = read_run_registry_value();
    let has_run_entry = raw_run_reg.is_some();

    match query_scheduled_task_info_com() {
        TaskQueryResult::Found(task) => {
            let matches_exe =
                current_exe.is_empty() || paths_match_win(&task.command, &current_exe);
            if matches_exe {
                return AutoStartStatus {
                    enabled: true,
                    elevated_task: task.highest_available,
                    start_minimized: has_cli_flag(&task.arguments, "--minimized"),
                    elevated_task_access_denied: false,
                    has_duplicate_run_entry: has_run_entry,
                };
            }
        }
        TaskQueryResult::AccessDenied => {
            return AutoStartStatus {
                enabled: true,
                elevated_task: true,
                start_minimized: true,
                elevated_task_access_denied: true,
                has_duplicate_run_entry: has_run_entry,
            };
        }
        TaskQueryResult::NotFound => {}
    }

    if let Some(raw_reg) = raw_run_reg
        && !is_run_registry_disabled_by_task_manager()
    {
        let (exe_path, minimized) = parse_run_registry_value(&raw_reg);
        let matches_exe =
            !exe_path.is_empty() && (current_exe.is_empty() || paths_match_win(&exe_path, &current_exe));
        if matches_exe {
            return AutoStartStatus {
                enabled: true,
                elevated_task: false,
                start_minimized: minimized,
                elevated_task_access_denied: false,
                has_duplicate_run_entry: false,
            };
        }
    }

    AutoStartStatus::default()
}

/// Silently self-heals any drift between the user's desired auto-start preferences and Windows' actual
/// Task Scheduler / `HKCU\...\Run` registration WITHOUT ever triggering a UAC prompt:
/// - Always removes duplicate `HKCU\...\Run\MinKey` entries when a Scheduled Task already exists.
/// - When running as Administrator, atomically migrates/updates Task Scheduler (`--minimized` + `HighestAvailable`)
///   or `HKCU\...\Run` to match the desired preferences.
/// - When running as Standard User on a `HKCU\...\Run` entry whose `--minimized` flag drifted (e.g. upgraded
///   from v0.1/v0.2), immediately updates `HKCU\...\Run` with `--minimized` so the next reboot stays silent.
pub fn reconcile_auto_start_silent(
    desired_elevated: bool,
    desired_minimized: bool,
) -> AutoStartStatus {
    let status = query_auto_start_status();
    if !status.enabled {
        return status;
    }

    if status.has_duplicate_run_entry {
        let _ = delete_run_registry_value();
    }

    let effective_elevated = desired_elevated && can_use_elevated_auto_start();
    let refreshed = if status.has_duplicate_run_entry {
        query_auto_start_status()
    } else {
        status
    };

    if !refreshed.needs_sync(effective_elevated, desired_minimized) {
        return refreshed;
    }

    if is_running_as_admin() {
        if let Ok(updated) =
            set_auto_start_configured(true, effective_elevated, desired_minimized)
        {
            return updated;
        }
        return query_auto_start_status();
    }

    // Standard User: we can still immediately heal `--minimized` in `HKCU\...\Run` without any UAC!
    if !refreshed.elevated_task
        && refreshed.start_minimized != desired_minimized
        && let Ok(exe) = env::current_exe()
        && write_run_registry_value(&exe.display().to_string(), desired_minimized).is_ok()
    {
        return query_auto_start_status();
    }

    refreshed
}

/// Updates only the `HKCU\...\Run\MinKey` `--minimized` flag for the current executable without requiring Admin/UAC.
pub fn update_run_registry_minimized_only(start_minimized: bool) -> Result<AutoStartStatus, String> {
    let exe =
        env::current_exe().map_err(|e| format!("Không xác định được đường dẫn ứng dụng: {e}"))?;
    write_run_registry_value(&exe.display().to_string(), start_minimized)?;
    Ok(query_auto_start_status())
}

/// Unregisters the current process from Windows Restart Manager so Windows 11's
/// "Automatically save my restartable apps" never launches a duplicate unminimized instance at logon.
pub fn disable_windows_restart_manager() {
    unsafe {
        let _ = UnregisterApplicationRestart();
    }
}

/// Checks whether MinKey is registered to auto-start on Windows sign-in (via Task Scheduler OR Registry).
pub fn is_auto_start_enabled() -> bool {
    query_auto_start_status().enabled
}

/// Executes the elevated helper subcommand `--apply-autostart-task` / `--remove-autostart-task`
/// directly inside an elevated `minkey-app.exe` process via COM `ITaskService` (zero `%TEMP%` XML files!).
pub fn try_handle_autostart_helper_cli(args: &[String]) -> Option<i32> {
    if args.iter().any(|a| a == "--apply-autostart-task") {
        let minimized = args.iter().any(|a| a == "--minimized");
        let res = apply_elevated_task_in_process(minimized);
        return Some(if res.is_ok() { 0 } else { 1 });
    }
    if args.iter().any(|a| a == "--remove-autostart-task") {
        let res = delete_scheduled_task_com();
        return Some(if res.is_ok() { 0 } else { 1 });
    }
    None
}

fn apply_elevated_task_in_process(start_minimized: bool) -> Result<(), String> {
    let exe = env::current_exe().map_err(|e| format!("Không xác định được đường dẫn ứng dụng: {e}"))?;
    if !is_exe_in_admin_protected_dir(&exe) {
        return Err(
            "Bảo mật Windows: Chỉ cho phép tự khởi động quyền Administrator khi MinKey được cài đặt trong Program Files (bản cài đặt NSIS/MSI). Bản Portable trong thư mục người dùng có thể dùng tự khởi động thông thường."
                .to_string(),
        );
    }
    let user_id = current_windows_user_sid().unwrap_or_else(current_windows_user_id_fallback);
    let xml = build_scheduled_task_xml(&user_id, &exe.display().to_string(), start_minimized);
    register_scheduled_task_com(&xml)
}

/// Configures Windows auto-start securely via Task Scheduler 2.0 COM API (`ITaskService`) or `HKCU\...\Run`.
pub fn set_auto_start_configured(
    enabled: bool,
    run_as_admin: bool,
    start_minimized: bool,
) -> Result<AutoStartStatus, String> {
    if !enabled {
        delete_run_registry_value()?;
        match query_scheduled_task_info_com() {
            TaskQueryResult::Found(_) | TaskQueryResult::AccessDenied => {
                delete_scheduled_task_with_elevation()?;
            }
            TaskQueryResult::NotFound => {}
        }
        return Ok(AutoStartStatus::default());
    }

    let exe =
        env::current_exe().map_err(|e| format!("Không xác định được đường dẫn ứng dụng: {e}"))?;
    let exe_str = exe.display().to_string();

    if run_as_admin {
        if !is_exe_in_admin_protected_dir(&exe) {
            return Err(
                "Để chống leo thang đặc quyền (LPE), tự khởi động quyền Administrator không UAC chỉ hỗ trợ khi MinKey được cài đặt trong Program Files (bộ cài NSIS/MSI). Với bản Portable, hãy tắt tuỳ chọn tự động nâng quyền Admin hoặc cài đặt qua file setup."
                    .to_string(),
            );
        }

        if is_running_as_admin() {
            apply_elevated_task_in_process(start_minimized)?;
        } else {
            let helper_args = if start_minimized {
                "--apply-autostart-task --minimized"
            } else {
                "--apply-autostart-task"
            };
            run_self_elevated_helper(helper_args)?;
        }

        // Remove legacy HKCU\...\Run entry so Windows never launches MinKey twice at logon
        let run_cleanup_ok = delete_run_registry_value().is_ok();
        Ok(AutoStartStatus {
            enabled: true,
            elevated_task: true,
            start_minimized,
            elevated_task_access_denied: false,
            has_duplicate_run_entry: !run_cleanup_ok,
        })
    } else {
        match query_scheduled_task_info_com() {
            TaskQueryResult::Found(_) | TaskQueryResult::AccessDenied => {
                delete_scheduled_task_with_elevation()?;
            }
            TaskQueryResult::NotFound => {}
        }
        write_run_registry_value(&exe_str, start_minimized)?;
        Ok(AutoStartStatus {
            enabled: true,
            elevated_task: false,
            start_minimized,
            elevated_task_access_denied: false,
            has_duplicate_run_entry: false,
        })
    }
}

/// Backwards-compatible wrapper that enables silent Registry auto-start or disables all auto-start entries.
pub fn set_auto_start_enabled(enabled: bool) -> Result<(), String> {
    set_auto_start_configured(enabled, false, true).map(|_| ())
}

/// If `HKCU\...\Run\MinKey` currently points to `old_exe` (e.g. a replaced Portable `.exe`),
/// updates it to `current_exe()` preserving the existing `--minimized` preference.
pub fn migrate_run_registry_if_pointing_to(old_exe: &Path) -> bool {
    let Some(raw) = read_run_registry_value() else {
        return false;
    };
    let (reg_exe, minimized) = parse_run_registry_value(&raw);
    if !reg_exe.eq_ignore_ascii_case(&old_exe.display().to_string()) {
        return false;
    }
    if let Ok(cur) = env::current_exe() {
        return write_run_registry_value(&cur.display().to_string(), minimized).is_ok();
    }
    false
}

/// Requests standard Windows UAC elevation (`ShellExecuteW` with `"runas"`) to relaunch MinKey as Administrator,
/// safely quoting any extra arguments such as `--minimized`.
pub fn request_relaunch_as_admin_with_args(extra_args: &[&str]) -> Result<(), String> {
    let exe = env::current_exe().map_err(|e| e.to_string())?;
    let exe_w: Vec<u16> = format!("{}\0", exe.display()).encode_utf16().collect();
    let verb_w: Vec<u16> = "runas\0".encode_utf16().collect();

    let mut args = vec!["--relaunch".to_string()];
    for &a in extra_args {
        if !a.is_empty() && a != "--relaunch" {
            args.push(quote_windows_arg(a)?);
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

/// Builds a valid Windows Task Scheduler 1.2 XML payload with:
/// - Quoted `<Command>` when path contains whitespace (mitigates CWE-428)
/// - `<Priority>5</Priority>` (Normal priority class so `WH_KEYBOARD_LL` is never CPU/IO starved!)
/// - `LogonTrigger`, `RunLevel = HighestAvailable`, battery-safe & unlimited runtime.
pub fn build_scheduled_task_xml(user_id: &str, exe_path: &str, start_minimized: bool) -> String {
    let uid = escape_xml(user_id.trim());
    let trimmed_exe = exe_path.trim().trim_matches('"');
    let cmd_raw = if trimmed_exe.contains(' ') {
        format!("\"{trimmed_exe}\"")
    } else {
        trimmed_exe.to_string()
    };
    let cmd = escape_xml(&cmd_raw);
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
    let principal_inner = if uid.is_empty() {
        "      <RunLevel>HighestAvailable</RunLevel>".to_string()
    } else {
        format!(
            "      <UserId>{uid}</UserId>\n      <LogonType>InteractiveToken</LogonType>\n      <RunLevel>HighestAvailable</RunLevel>"
        )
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
    <Principal id="Author">
{principal_inner}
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
    <Priority>5</Priority>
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
    let first_nul = raw.split('\0').next().unwrap_or(raw);
    let trimmed = first_nul.trim();
    if let Some(after_open) = trimmed.strip_prefix('"')
        && let Some(close_idx) = after_open.find('"')
    {
        let exe = after_open[..close_idx].trim().to_string();
        let rest = after_open[close_idx + 1..].trim();
        return (exe, has_cli_flag(rest, "--minimized"));
    }

    let mut parts = trimmed.split_whitespace();
    let exe = parts.next().unwrap_or("").to_string();
    let has_min = parts.any(|p| p.eq_ignore_ascii_case("--minimized"));
    (exe, has_min)
}

fn has_cli_flag(args: &str, flag: &str) -> bool {
    args.split_whitespace().any(|tok| tok.eq_ignore_ascii_case(flag))
}

fn current_windows_user_id_fallback() -> String {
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

enum TaskQueryResult {
    Found(ParsedTaskInfo),
    AccessDenied,
    NotFound,
}

unsafe fn connect_task_root_folder() -> Result<windows::Win32::System::TaskScheduler::ITaskFolder, String> {
    let service: ITaskService =
        unsafe { CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER) }
            .map_err(|e| format!("Không thể khởi tạo COM Task Scheduler: {e}"))?;
    let empty = VARIANT::default();
    unsafe { service.Connect(&empty, &empty, &empty, &empty) }
        .map_err(|e| format!("Không thể kết nối dịch vụ Task Scheduler: {e}"))?;
    let root_path = BSTR::from("\\");
    unsafe { service.GetFolder(&root_path) }
        .map_err(|e| format!("Không thể truy cập thư mục gốc Task Scheduler: {e}"))
}

fn query_scheduled_task_info_com() -> TaskQueryResult {
    let _com = ScopedComInit::enter();
    let Ok(root) = (unsafe { connect_task_root_folder() }) else {
        return TaskQueryResult::NotFound;
    };

    let task_names = [current_user_task_name(), LEGACY_TASK_NAME.to_string()];
    let mut saw_access_denied = false;

    for name in task_names {
        let bstr_name = BSTR::from(name.as_str());
        match unsafe { root.GetTask(&bstr_name) } {
            Ok(task) => {
                // Skip tasks manually disabled in Windows Task Scheduler
                if unsafe { task.Enabled() }.map(|b| !b.as_bool()).unwrap_or(false) {
                    continue;
                }
                if let Ok(def) = unsafe { task.Definition() } {
                    let highest_available = unsafe { def.Principal() }
                        .and_then(|p| {
                            let mut rl = TASK_RUNLEVEL_TYPE::default();
                            unsafe { p.RunLevel(&mut rl) }.map(|()| rl)
                        })
                        .map(|rl| rl == TASK_RUNLEVEL_HIGHEST)
                        .unwrap_or(false);

                    if let Ok(actions) = unsafe { def.Actions() }
                        && let Ok(action) = unsafe { actions.get_Item(1) }
                        && let Ok(exec) = action.cast::<IExecAction>()
                    {
                        let mut path_bstr = BSTR::default();
                        let command = if unsafe { exec.Path(&mut path_bstr) }.is_ok() {
                            path_bstr.to_string().trim().trim_matches('"').to_string()
                        } else {
                            String::new()
                        };
                        let mut args_bstr = BSTR::default();
                        let arguments = if unsafe { exec.Arguments(&mut args_bstr) }.is_ok() {
                            args_bstr.to_string()
                        } else {
                            String::new()
                        };
                        if !command.is_empty() {
                            return TaskQueryResult::Found(ParsedTaskInfo {
                                command,
                                arguments,
                                highest_available,
                            });
                        }
                    }
                }
            }
            Err(err) => {
                if err.code() == E_ACCESSDENIED {
                    saw_access_denied = true;
                }
            }
        }
    }

    if saw_access_denied {
        TaskQueryResult::AccessDenied
    } else {
        TaskQueryResult::NotFound
    }
}

fn register_scheduled_task_com(xml: &str) -> Result<(), String> {
    let _com = ScopedComInit::enter();
    let root = unsafe { connect_task_root_folder() }?;

    let task_name = current_user_task_name();
    let bstr_name = BSTR::from(task_name.as_str());
    let bstr_xml = BSTR::from(xml);
    let empty = VARIANT::default();

    unsafe {
        root.RegisterTask(
            &bstr_name,
            &bstr_xml,
            TASK_CREATE_OR_UPDATE.0,
            &empty,
            &empty,
            TASK_LOGON_INTERACTIVE_TOKEN,
            &empty,
        )
    }
    .map_err(|e| format!("Không thể đăng ký tác vụ Task Scheduler quyền Admin qua COM: {e}"))?;

    // Clean up legacy shared task name when migrating to per-user SID task
    if task_name != LEGACY_TASK_NAME {
        let legacy = BSTR::from(LEGACY_TASK_NAME);
        let _ = unsafe { root.DeleteTask(&legacy, 0) };
    }
    Ok(())
}

fn delete_scheduled_task_com() -> Result<(), String> {
    let _com = ScopedComInit::enter();
    let root = unsafe { connect_task_root_folder() }?;

    let mut last_err: Option<String> = None;
    for name in [current_user_task_name(), LEGACY_TASK_NAME.to_string()] {
        let bstr = BSTR::from(name.as_str());
        if let Err(err) = unsafe { root.DeleteTask(&bstr, 0) } {
            // Ignore ERROR_FILE_NOT_FOUND (`0x80070002`)
            if err.code().0 as u32 != 0x8007_0002 {
                last_err = Some(format!("Không thể xoá tác vụ Task Scheduler ({name}): {err}"));
            }
        }
    }
    if let Some(e) = last_err {
        Err(e)
    } else {
        Ok(())
    }
}

fn delete_scheduled_task_with_elevation() -> Result<(), String> {
    if is_running_as_admin() {
        delete_scheduled_task_com()
    } else {
        run_self_elevated_helper("--remove-autostart-task")
    }
}

/// Elevates MinKey's own executable with an internal helper flag (`--apply-autostart-task` / `--remove-autostart-task`)
/// so Task Scheduler COM registration runs purely in-memory inside the elevated binary (zero `%TEMP%` XML files!).
fn run_self_elevated_helper(params: &str) -> Result<(), String> {
    let exe =
        env::current_exe().map_err(|e| format!("Không xác định được đường dẫn ứng dụng: {e}"))?;
    let verb_w: Vec<u16> = "runas\0".encode_utf16().collect();
    let file_w: Vec<u16> = format!("{}\0", exe.display()).encode_utf16().collect();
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
                "Cần xác nhận hộp thoại UAC (Yes) 1 lần để cấu hình tự khởi động quyền Administrator."
                    .to_string(),
            );
        }
        if sei.hProcess.is_invalid() {
            return Err(
                "Không thể theo dõi tiến trình nâng quyền khi cấu hình Task Scheduler.".to_string(),
            );
        }
        let wait = WaitForSingleObject(sei.hProcess, 60_000);
        if wait != WAIT_OBJECT_0 {
            let _ = CloseHandle(sei.hProcess);
            return Err("Hết thời gian chờ cấu hình Task Scheduler quyền Administrator.".to_string());
        }
        let mut code = 1u32;
        let _ = GetExitCodeProcess(sei.hProcess, &mut code);
        let _ = CloseHandle(sei.hProcess);
        if code != 0 {
            return Err(format!(
                "Windows Task Scheduler trả về mã lỗi ({code}) khi cấu hình tác vụ tự khởi động."
            ));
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

        let mut val_type = REG_VALUE_TYPE::default();
        let mut buf_len = 0u32;
        let size_status = RegQueryValueExW(
            hkey,
            PCWSTR(val_w.as_ptr()),
            None,
            Some(&mut val_type),
            None,
            Some(&mut buf_len),
        );
        if (size_status.is_err() && size_status != ERROR_MORE_DATA)
            || buf_len < 2
            || (val_type != REG_SZ && val_type != REG_EXPAND_SZ)
        {
            let _ = RegCloseKey(hkey);
            return None;
        }

        let mut buf = vec![0u8; buf_len as usize];
        let query_ok = RegQueryValueExW(
            hkey,
            PCWSTR(val_w.as_ptr()),
            None,
            Some(&mut val_type),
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
        let wide: Vec<u16> = chunks
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .take_while(|&u| u != 0)
            .collect();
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
        if res.is_ok() {
            clear_startup_approved_run_value();
        }
        res
    }
}

/// Checks whether Windows Task Manager → Startup Apps has explicitly disabled `HKCU\...\Run\MinKey`
/// (first byte of `StartupApproved\Run\MinKey` binary blob is odd, e.g. `0x03`).
fn is_run_registry_disabled_by_task_manager() -> bool {
    unsafe {
        let subkey_w: Vec<u16> = STARTUP_APPROVED_RUN_SUBKEY.encode_utf16().collect();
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

        let mut val_type = REG_VALUE_TYPE::default();
        let mut buf = [0u8; 32];
        let mut buf_len = buf.len() as u32;
        let ok = RegQueryValueExW(
            hkey,
            PCWSTR(val_w.as_ptr()),
            None,
            Some(&mut val_type),
            Some(buf.as_mut_ptr()),
            Some(&mut buf_len),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);

        ok && val_type == REG_BINARY && buf_len >= 1 && (buf[0] & 1) == 1
    }
}

fn clear_startup_approved_run_value() {
    unsafe {
        let subkey_w: Vec<u16> = STARTUP_APPROVED_RUN_SUBKEY.encode_utf16().collect();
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
            let err = RegDeleteValueW(hkey, PCWSTR(val_w.as_ptr()));
            let _ = RegCloseKey(hkey);
            // Ignore ERROR_FILE_NOT_FOUND (2)
            if err.0 != 0 && err.0 != 2 {
                let _ = GetLastError();
                return Err(format!("Không thể xoá giá trị khởi động Registry (mã {}).", err.0));
            }
        }
        clear_startup_approved_run_value();
        Ok(())
    }
}
