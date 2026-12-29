use std::env;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{
    CloseHandle, E_ACCESSDENIED, ERROR_MORE_DATA, GetLastError, HANDLE, HANDLE_FLAG_INHERIT,
    HLOCAL, LocalFree, SetHandleInformation, WAIT_OBJECT_0,
};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{
    DuplicateTokenEx, GetTokenInformation, SECURITY_ATTRIBUTES, SecurityImpersonation,
    TOKEN_ADJUST_DEFAULT, TOKEN_ADJUST_SESSIONID, TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE,
    TOKEN_ELEVATION, TOKEN_QUERY, TOKEN_USER, TokenElevation, TokenPrimary, TokenUser,
};
use windows::Win32::Storage::FileSystem::{ReadFile, WriteFile};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance,
    CoInitializeEx, CoTaskMemFree, CoUninitialize, IDispatch, IServiceProvider,
};
use windows::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};
use windows::Win32::System::Pipes::CreatePipe;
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
    CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessWithTokenW,
    GetCurrentProcess, GetExitCodeProcess, LOGON_WITH_PROFILE, OpenProcess, OpenProcessToken,
    PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, ResumeThread,
    STARTF_USESTDHANDLES, STARTUPINFOW, TerminateProcess, WaitForSingleObject,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Profile, FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, IShellBrowser,
    IShellDispatch2, IShellFolderViewDual, IShellWindows, KF_FLAG_DEFAULT,
    SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, SHGetKnownFolderPath, SID_STopLevelBrowser,
    SVGIO_BACKGROUND, SWC_DESKTOP, SWFO_NEEDDISPATCH, ShellExecuteExW, ShellExecuteW,
    ShellWindows,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetShellWindow, GetWindowThreadProcessId, SW_HIDE, SW_SHOWNORMAL,
};
use windows::core::{BSTR, GUID, Interface, PCWSTR, PWSTR, VARIANT};

const RUN_REG_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0";
const STARTUP_APPROVED_RUN_SUBKEY: &str =
    "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run\0";
const RUN_VALUE_NAME: &str = "MinKey\0";
const LEGACY_TASK_NAME: &str = "MinKeyAutoStart";

static STARTUP_UI_IS_VI: AtomicBool = AtomicBool::new(true);

/// Synchronizes startup / UAC error message language with the UI preference (`P1-04`).
pub fn set_startup_ui_is_vi(is_vi: bool) {
    STARTUP_UI_IS_VI.store(is_vi, Ordering::Relaxed);
}

#[inline]
fn s_vi() -> bool {
    STARTUP_UI_IS_VI.load(Ordering::Relaxed)
}

#[inline]
fn s_tr<'a>(vi: &'a str, en: &'a str) -> &'a str {
    if s_vi() { vi } else { en }
}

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

/// Builds a validated per-user Task Scheduler name for a given Windows SID string.
pub fn task_name_for_sid(sid: &str) -> String {
    let trimmed = sid.trim();
    if trimmed.starts_with("S-1-")
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return format!("MinKeyAutoStart_{trimmed}");
    }
    LEGACY_TASK_NAME.to_string()
}

/// Per-user Task Scheduler name (`MinKeyAutoStart_<SID>`) preventing multi-user collisions on shared PCs.
pub fn current_user_task_name() -> String {
    if let Some(sid) = current_windows_user_sid() {
        return task_name_for_sid(&sid);
    }
    LEGACY_TASK_NAME.to_string()
}

fn known_folder_path(folder_id: &GUID) -> Option<PathBuf> {
    unsafe {
        let pwstr = SHGetKnownFolderPath(folder_id, KF_FLAG_DEFAULT, None).ok()?;
        let s = pwstr.to_string().ok();
        CoTaskMemFree(Some(pwstr.0.cast()));
        s.filter(|p| !p.is_empty()).map(PathBuf::from)
    }
}

/// Resolves the logged-in desktop user's real `%USERPROFILE%` directory via `explorer.exe`'s
/// duplicated token so elevated runs still discover the active user's AI CLI installs & OAuth profiles.
pub fn query_explorer_user_profile_dir() -> Option<PathBuf> {
    if is_running_as_admin()
        && let Ok(raw_token) = unsafe { duplicate_explorer_primary_token() }
    {
        let res =
            unsafe { SHGetKnownFolderPath(&FOLDERID_Profile, KF_FLAG_DEFAULT, raw_token).ok() };
        unsafe {
            let _ = CloseHandle(raw_token);
        }
        if let Some(pwstr) = res {
            let s = unsafe { pwstr.to_string().ok() };
            unsafe { CoTaskMemFree(Some(pwstr.0.cast())) };
            if let Some(path) = s.filter(|p| !p.is_empty()) {
                return Some(PathBuf::from(path));
            }
        }
    }
    known_folder_path(&FOLDERID_Profile)
}

/// Returns the Windows user SID string of `explorer.exe`'s token, if available.
pub fn query_explorer_user_sid() -> Option<String> {
    let raw_token = unsafe { duplicate_explorer_primary_token() }.ok()?;
    let sid = unsafe { token_user_sid_string(raw_token) };
    unsafe {
        let _ = CloseHandle(raw_token);
    }
    sid
}

unsafe fn token_user_sid_string(token: HANDLE) -> Option<String> {
    unsafe {
        let mut needed = 0u32;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut needed);
        if needed == 0 {
            return None;
        }
        let mut buf = vec![0u8; needed as usize];
        if GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr().cast()),
            needed,
            &mut needed,
        )
        .is_err()
        {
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

/// Returns `true` when running elevated under a different Windows user SID than the active
/// desktop `explorer.exe` user (Over-the-Shoulder UAC — `P1-06`).
pub fn is_over_the_shoulder_uac() -> bool {
    if !is_running_as_admin() {
        return false;
    }
    match (current_windows_user_sid(), query_explorer_user_sid()) {
        (Some(cur), Some(exp)) => !cur.eq_ignore_ascii_case(&exp),
        _ => false,
    }
}

/// Verifies that `exe_path` resides inside an authentic Administrator-write-protected Program Files
/// directory (`FOLDERID_ProgramFiles` / `FOLDERID_ProgramFilesX86` via `SHGetKnownFolderPath` —
/// NEVER spoofable env vars and NEVER writable `C:\Windows\Temp`!), rejecting relative paths,
/// `..` traversal components, and symlink escapes (`BUG-08`).
pub fn is_exe_in_admin_protected_dir(exe_path: &Path) -> bool {
    if !exe_path.is_absolute() {
        return false;
    }
    // Reject any path containing `..` traversal segments even before hitting the filesystem
    if exe_path
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return false;
    }

    // If the file exists on disk, REQUIRE `canonicalize()` to succeed (resolving junctions/symlinks)
    let resolved = if exe_path.exists() {
        let Ok(canon) = exe_path.canonicalize() else {
            return false;
        };
        canon
    } else {
        exe_path.to_path_buf()
    };

    let norm = normalize_win_path_for_prefix(&resolved);
    if norm.is_empty() || norm.starts_with(r"\\") {
        return false;
    }

    // Query authentic OS Program Files directories via `SHGetKnownFolderPath` (zero env var trust!)
    let mut protected_dirs: Vec<PathBuf> = Vec::with_capacity(2);
    for id in [&FOLDERID_ProgramFiles, &FOLDERID_ProgramFilesX86] {
        if let Some(dir) = known_folder_path(id) {
            protected_dirs.push(dir);
        }
    }
    if protected_dirs.is_empty() {
        protected_dirs.push(PathBuf::from(r"C:\Program Files"));
        protected_dirs.push(PathBuf::from(r"C:\Program Files (x86)"));
    }

    for dir_path in protected_dirs {
        let dir_canon = dir_path.canonicalize().unwrap_or(dir_path);
        let dir_norm = normalize_win_path_for_prefix(&dir_canon);
        if !dir_norm.is_empty() && norm.starts_with(&format!("{dir_norm}\\")) {
            return true;
        }
    }
    false
}

fn normalize_win_path_for_prefix(p: &Path) -> String {
    let s = p.to_string_lossy().replace('/', "\\").to_ascii_lowercase();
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

/// Launches `file_or_url` via Explorer's own COM `IShellDispatch2::ShellExecute`, executing directly
/// inside the medium-integrity `explorer.exe` shell (independent of the `seclogon` service, with
/// Explorer's authentic Standard User environment and working directory!).
fn shell_execute_via_explorer_com(
    file_or_url: &str,
    raw_args: &str,
    working_dir: Option<&Path>,
    hide_window: bool,
) -> Result<(), String> {
    let _com = ScopedComInit::enter();
    unsafe {
        let shell_windows: IShellWindows =
            CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)
                .map_err(|e| format!("IShellWindows: {e}"))?;

        let loc = VARIANT::from(0i32); // CSIDL_DESKTOP
        let empty = VARIANT::default();
        let mut hwnd_out = 0i32;
        let desktop_disp: IDispatch = shell_windows
            .FindWindowSW(&loc, &empty, SWC_DESKTOP, &mut hwnd_out, SWFO_NEEDDISPATCH)
            .map_err(|e| format!("FindWindowSW(DESKTOP): {e}"))?;

        let sp: IServiceProvider = desktop_disp
            .cast()
            .map_err(|e| format!("IServiceProvider: {e}"))?;
        let browser: IShellBrowser = sp
            .QueryService(&SID_STopLevelBrowser)
            .map_err(|e| format!("IShellBrowser: {e}"))?;
        let view = browser
            .QueryActiveShellView()
            .map_err(|e| format!("QueryActiveShellView: {e}"))?;
        let bg_disp: IDispatch = view
            .GetItemObject(SVGIO_BACKGROUND)
            .map_err(|e| format!("GetItemObject(BACKGROUND): {e}"))?;
        let folder_view: IShellFolderViewDual = bg_disp
            .cast()
            .map_err(|e| format!("IShellFolderViewDual: {e}"))?;
        let app_disp: IDispatch = folder_view
            .Application()
            .map_err(|e| format!("Application: {e}"))?;
        let shell_disp: IShellDispatch2 = app_disp
            .cast()
            .map_err(|e| format!("IShellDispatch2: {e}"))?;

        let file_bstr = BSTR::from(file_or_url);
        let args_var = if raw_args.is_empty() {
            VARIANT::default()
        } else {
            VARIANT::from(BSTR::from(raw_args))
        };
        let dir_var = match working_dir {
            Some(d) => VARIANT::from(BSTR::from(d.display().to_string().as_str())),
            None => known_folder_path(&FOLDERID_Profile)
                .map(|p| VARIANT::from(BSTR::from(p.display().to_string().as_str())))
                .unwrap_or_default(),
        };
        let op_var = VARIANT::from(BSTR::from("open"));
        let show_var = VARIANT::from(if hide_window {
            SW_HIDE.0
        } else {
            SW_SHOWNORMAL.0
        });

        shell_disp
            .ShellExecute(&file_bstr, &args_var, &dir_var, &op_var, &show_var)
            .map_err(|e| format!("IShellDispatch2::ShellExecute: {e}"))
    }
}

/// Duplicates the medium-integrity primary token of the user's running `explorer.exe` shell.
unsafe fn duplicate_explorer_primary_token() -> Result<HANDLE, String> {
    unsafe {
        let shell_hwnd = GetShellWindow();
        if shell_hwnd.0.is_null() {
            return Err(s_tr(
                "Không tìm thấy cửa sổ Windows Explorer Shell.",
                "Windows Explorer shell window not found.",
            )
            .to_string());
        }

        let mut shell_pid = 0u32;
        GetWindowThreadProcessId(shell_hwnd, Some(&mut shell_pid));
        if shell_pid == 0 {
            return Err(s_tr(
                "Không xác định được PID của Explorer.",
                "Could not determine Explorer process ID.",
            )
            .to_string());
        }

        let shell_proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, shell_pid)
            .map_err(|e| {
                if s_vi() {
                    format!("Không thể mở tiến trình Explorer: {e}")
                } else {
                    format!("Cannot open Explorer process: {e}")
                }
            })?;

        let mut shell_token = HANDLE::default();
        let open_res = OpenProcessToken(shell_proc, TOKEN_DUPLICATE, &mut shell_token);
        let _ = CloseHandle(shell_proc);
        open_res.map_err(|e| {
            if s_vi() {
                format!("Không thể lấy token Explorer: {e}")
            } else {
                format!("Cannot open Explorer token: {e}")
            }
        })?;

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
        dup_res.map_err(|e| {
            if s_vi() {
                format!("Không thể nhân bản token Standard User: {e}")
            } else {
                format!("Cannot duplicate Standard User token: {e}")
            }
        })?;
        Ok(primary_token)
    }
}

/// Opens an `https://` or `http://` URL in the user's default browser **strictly de-elevated** as Standard User
/// (`BUG-09`: NEVER falls back to spawning an elevated Administrator browser!).
pub fn open_url_unelevated(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://"))
        || trimmed.chars().any(|c| c.is_control() || c == '"')
    {
        return Err(s_tr(
            "URL không hợp lệ (chỉ chấp nhận http:// hoặc https://).",
            "Invalid URL (only http:// or https:// is allowed).",
        )
        .to_string());
    }

    if is_running_as_admin() {
        // Primary: Explorer COM IShellDispatch2::ShellExecute (works even if `seclogon` is disabled!)
        if shell_execute_via_explorer_com(trimmed, "", None, false).is_ok() {
            return Ok(());
        }
        // Secondary: Explorer token + CreateProcessWithTokenW launching real `explorer.exe`
        let windows_dir = system32_binary("")
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let explorer_exe = windows_dir.join("explorer.exe");
        let quoted_url = quote_windows_arg(trimmed)?;
        return spawn_unelevated_via_token(&explorer_exe, &quoted_url, None, false).map_err(|e| {
            if s_vi() {
                format!(
                    "Không thể hạ quyền để mở trình duyệt dưới quyền Standard User ({e}). Vì lý do bảo mật, MinKey từ chối mở trình duyệt bằng quyền Administrator."
                )
            } else {
                format!(
                    "Cannot de-elevate to open browser as Standard User ({e}). For security, MinKey refuses to launch a browser as Administrator."
                )
            }
        });
    }

    // Standard-user path: safe direct ShellExecuteW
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
        Err(s_tr(
            "Không thể mở trình duyệt mặc định.",
            "Failed to open default browser.",
        )
        .to_string())
    } else {
        Ok(())
    }
}

/// Spawns `exe_path` with `raw_args` under Standard User privileges (`BUG-09`):
/// tries Explorer COM `IShellDispatch2::ShellExecute` first, then `CreateProcessWithTokenW`
/// with a clean Standard User `CreateEnvironmentBlock` and `%USERPROFILE%` CWD.
/// NEVER silently falls back to Administrator execution!
pub fn spawn_unelevated_process(
    exe_path: &Path,
    raw_args: &str,
    hide_window: bool,
) -> Result<(), String> {
    let exe_str = exe_path.display().to_string();
    if is_running_as_admin() {
        if shell_execute_via_explorer_com(&exe_str, raw_args, None, hide_window).is_ok() {
            return Ok(());
        }
        return spawn_unelevated_via_token(exe_path, raw_args, None, hide_window);
    }

    let mut cmd = std::process::Command::new(exe_path);
    if !raw_args.trim().is_empty() {
        use std::os::windows::process::CommandExt;
        cmd.raw_arg(raw_args);
        if hide_window {
            cmd.creation_flags(CREATE_NO_WINDOW.0);
        }
    } else if hide_window {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW.0);
    }
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("Không thể khởi chạy tiến trình: {e}"))
}

fn spawn_unelevated_via_token(
    exe_path: &Path,
    raw_args: &str,
    working_dir: Option<&Path>,
    hide_window: bool,
) -> Result<(), String> {
    // Validate & quote BEFORE allocating Win32 token/environment handles (`P3-07`)!
    let exe_quoted = quote_windows_arg(&exe_path.display().to_string())?;
    let full_cmd = if raw_args.trim().is_empty() {
        exe_quoted
    } else {
        format!("{exe_quoted} {raw_args}")
    };
    let mut cmd_w: Vec<u16> = format!("{full_cmd}\0").encode_utf16().collect();
    let exe_w: Vec<u16> = format!("{}\0", exe_path.display()).encode_utf16().collect();

    unsafe {
        let primary_token = duplicate_explorer_primary_token()?;

        let mut env_block: *mut core::ffi::c_void = core::ptr::null_mut();
        let has_clean_env = CreateEnvironmentBlock(&mut env_block, primary_token, false).is_ok()
            && !env_block.is_null();

        let cwd_path = working_dir
            .map(Path::to_path_buf)
            .or_else(query_explorer_user_profile_dir);
        let cwd_w: Option<Vec<u16>> = cwd_path.map(|p| {
            format!("{}\0", p.display())
                .encode_utf16()
                .collect::<Vec<u16>>()
        });

        let si = STARTUPINFOW {
            cb: std::mem::size_of::<STARTUPINFOW>() as u32,
            ..Default::default()
        };
        let mut pi = PROCESS_INFORMATION::default();
        let mut flags = PROCESS_CREATION_FLAGS(0);
        if hide_window {
            flags |= CREATE_NO_WINDOW;
        }
        if has_clean_env {
            flags |= CREATE_UNICODE_ENVIRONMENT;
        }

        let create_res = CreateProcessWithTokenW(
            primary_token,
            LOGON_WITH_PROFILE,
            PCWSTR(exe_w.as_ptr()),
            PWSTR(cmd_w.as_mut_ptr()),
            flags,
            if has_clean_env {
                Some(env_block as *const core::ffi::c_void)
            } else {
                None
            },
            cwd_w
                .as_ref()
                .map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr())),
            &si,
            &mut pi,
        );

        if has_clean_env {
            let _ = DestroyEnvironmentBlock(env_block);
        }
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

/// Runs a headless CLI binary (`exe_path` + `raw_args`) **strictly de-elevated** as Standard User
/// using Explorer's duplicated primary token, clean `CreateEnvironmentBlock`, Kill-On-Close Job Object,
/// redirected stdin/stdout/stderr pipes, and bounded timeout (`BUG-07`, `BUG-27`)!
/// Returns `(exit_code, stdout_bytes, stderr_bytes)`.
pub fn spawn_unelevated_command_captured(
    exe_path: &Path,
    raw_args: &str,
    working_dir: Option<&Path>,
    stdin_bytes: Option<&[u8]>,
    timeout: Duration,
) -> Result<(i32, Vec<u8>, Vec<u8>), String> {
    spawn_unelevated_command_captured_cancellable(
        exe_path,
        raw_args,
        working_dir,
        stdin_bytes,
        timeout,
        None,
    )
}

/// Cancellable variant of [`spawn_unelevated_command_captured`]. Spawns the child `CREATE_SUSPENDED`
/// so it is assigned to the Kill-On-Close Job Object BEFORE any grandchild can spawn, then polls
/// `cancel_flag` at 50ms cadence to terminate the entire process tree immediately on cancellation.
pub fn spawn_unelevated_command_captured_cancellable(
    exe_path: &Path,
    raw_args: &str,
    working_dir: Option<&Path>,
    stdin_bytes: Option<&[u8]>,
    timeout: Duration,
    cancel_flag: Option<&AtomicBool>,
) -> Result<(i32, Vec<u8>, Vec<u8>), String> {
    if cancel_flag.is_some_and(|f| f.load(Ordering::Relaxed)) {
        return Err("Đã huỷ tác vụ AI CLI.".to_string());
    }

    // Validate & quote executable path BEFORE allocating any Win32 token/pipe/env handles (`P3-07`)!
    let exe_quoted = quote_windows_arg(&exe_path.display().to_string())?;
    let full_cmd = if raw_args.trim().is_empty() {
        exe_quoted
    } else {
        format!("{exe_quoted} {raw_args}")
    };
    let mut cmd_w: Vec<u16> = format!("{full_cmd}\0").encode_utf16().collect();
    let exe_w: Vec<u16> = format!("{}\0", exe_path.display()).encode_utf16().collect();

    unsafe {
        let primary_token = duplicate_explorer_primary_token().map_err(|e| {
            format!(
                "Không thể hạ quyền xuống Standard User để chạy AI CLI ({e}). Vì lý do bảo mật, MinKey từ chối thực thi CLI trong thư mục người dùng bằng quyền Administrator."
            )
        })?;

        let sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: core::ptr::null_mut(),
            bInheritHandle: true.into(),
        };

        let mut stdin_rd = HANDLE::default();
        let mut stdin_wr = HANDLE::default();
        let mut stdout_rd = HANDLE::default();
        let mut stdout_wr = HANDLE::default();
        let mut stderr_rd = HANDLE::default();
        let mut stderr_wr = HANDLE::default();

        let pipes_ok = CreatePipe(&mut stdin_rd, &mut stdin_wr, Some(&sa), 0).is_ok()
            && CreatePipe(&mut stdout_rd, &mut stdout_wr, Some(&sa), 0).is_ok()
            && CreatePipe(&mut stderr_rd, &mut stderr_wr, Some(&sa), 0).is_ok();
        if !pipes_ok {
            for h in [
                stdin_rd, stdin_wr, stdout_rd, stdout_wr, stderr_rd, stderr_wr, primary_token,
            ] {
                if !h.is_invalid() && !h.0.is_null() {
                    let _ = CloseHandle(h);
                }
            }
            return Err("Không thể khởi tạo pipe I/O cho tiến trình AI CLI hạ quyền.".to_string());
        }

        // Prevent parent ends of pipes from being inherited by child
        let _ = SetHandleInformation(stdin_wr, HANDLE_FLAG_INHERIT.0, Default::default());
        let _ = SetHandleInformation(stdout_rd, HANDLE_FLAG_INHERIT.0, Default::default());
        let _ = SetHandleInformation(stderr_rd, HANDLE_FLAG_INHERIT.0, Default::default());

        let mut env_block: *mut core::ffi::c_void = core::ptr::null_mut();
        let has_clean_env = CreateEnvironmentBlock(&mut env_block, primary_token, false).is_ok()
            && !env_block.is_null();

        let cwd_path = working_dir
            .map(Path::to_path_buf)
            .or_else(query_explorer_user_profile_dir);
        let cwd_w: Option<Vec<u16>> = cwd_path.map(|p| {
            format!("{}\0", p.display())
                .encode_utf16()
                .collect::<Vec<u16>>()
        });

        let si = STARTUPINFOW {
            cb: std::mem::size_of::<STARTUPINFOW>() as u32,
            dwFlags: STARTF_USESTDHANDLES,
            hStdInput: stdin_rd,
            hStdOutput: stdout_wr,
            hStdError: stderr_wr,
            ..Default::default()
        };
        let mut pi = PROCESS_INFORMATION::default();
        let mut flags = CREATE_NO_WINDOW | CREATE_SUSPENDED;
        if has_clean_env {
            flags |= CREATE_UNICODE_ENVIRONMENT;
        }

        let create_res = CreateProcessWithTokenW(
            primary_token,
            LOGON_WITH_PROFILE,
            PCWSTR(exe_w.as_ptr()),
            PWSTR(cmd_w.as_mut_ptr()),
            flags,
            if has_clean_env {
                Some(env_block as *const core::ffi::c_void)
            } else {
                None
            },
            cwd_w
                .as_ref()
                .map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr())),
            &si,
            &mut pi,
        );

        if has_clean_env {
            let _ = DestroyEnvironmentBlock(env_block);
        }
        let _ = CloseHandle(primary_token);
        let _ = CloseHandle(stdin_rd);
        let _ = CloseHandle(stdout_wr);
        let _ = CloseHandle(stderr_wr);

        if let Err(e) = create_res {
            let _ = CloseHandle(stdin_wr);
            let _ = CloseHandle(stdout_rd);
            let _ = CloseHandle(stderr_rd);
            return Err(format!(
                "Không thể khởi chạy AI CLI dưới quyền Standard User ({e})."
            ));
        }

        // Attach suspended child to Kill-On-Close Job Object BEFORE resuming so no grandchild can escape!
        let job = CreateJobObjectW(None, PCWSTR::null()).ok();
        if let Some(j) = job {
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let _ = SetInformationJobObject(
                j,
                JobObjectExtendedLimitInformation,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            let _ = AssignProcessToJobObject(j, pi.hProcess);
        }
        let _ = ResumeThread(pi.hThread);

        // Spawn reader threads BEFORE writing stdin to prevent pipe buffer deadlocks
        let out_raw = stdout_rd.0 as isize;
        let err_raw = stderr_rd.0 as isize;
        let out_thread = std::thread::spawn(move || read_pipe_bounded(out_raw, 4 * 1024 * 1024));
        let err_thread = std::thread::spawn(move || read_pipe_bounded(err_raw, 1024 * 1024));

        if let Some(bytes) = stdin_bytes {
            let mut written_total = 0usize;
            while written_total < bytes.len() {
                let mut written = 0u32;
                if WriteFile(stdin_wr, Some(&bytes[written_total..]), Some(&mut written), None)
                    .is_err()
                    || written == 0
                {
                    break;
                }
                written_total += written as usize;
            }
        }
        let _ = CloseHandle(stdin_wr);

        let deadline = Instant::now() + timeout;
        let mut timed_out = false;
        let mut cancelled = false;
        loop {
            if cancel_flag.is_some_and(|f| f.load(Ordering::Relaxed)) {
                cancelled = true;
                break;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                timed_out = true;
                break;
            }
            let slice_ms = if cancel_flag.is_some() {
                remaining.as_millis().min(50) as u32
            } else {
                remaining.as_millis().min(u32::MAX as u128) as u32
            };
            let wait_res = WaitForSingleObject(pi.hProcess, slice_ms);
            if wait_res == WAIT_OBJECT_0 {
                break;
            }
        }

        let mut exit_code = 1u32;
        if cancelled || timed_out {
            let _ = TerminateProcess(pi.hProcess, 124);
        } else {
            let _ = GetExitCodeProcess(pi.hProcess, &mut exit_code);
        }

        // Closing Job Object kills any orphaned grandchild holding stdout/stderr handles (`BUG-27`)!
        if let Some(j) = job {
            let _ = CloseHandle(j);
        }
        if !pi.hThread.is_invalid() {
            let _ = CloseHandle(pi.hThread);
        }
        if !pi.hProcess.is_invalid() {
            let _ = CloseHandle(pi.hProcess);
        }

        // Bounded drain wait so a stubborn handle can never hang past 1.5s
        let drain_deadline = Instant::now() + Duration::from_millis(1500);
        while (!out_thread.is_finished() || !err_thread.is_finished())
            && Instant::now() < drain_deadline
        {
            std::thread::sleep(Duration::from_millis(15));
        }

        let stdout_bytes = if out_thread.is_finished() {
            out_thread.join().unwrap_or_default()
        } else {
            Vec::new()
        };
        let stderr_bytes = if err_thread.is_finished() {
            err_thread.join().unwrap_or_default()
        } else {
            Vec::new()
        };

        if cancelled {
            return Err(s_tr("Đã huỷ tác vụ AI CLI.", "AI CLI task cancelled.").to_string());
        }
        if timed_out {
            return Err(s_tr(
                "AI CLI quá thời gian chờ phản hồi.",
                "AI CLI timed out waiting for a response.",
            )
            .to_string());
        }

        Ok((exit_code as i32, stdout_bytes, stderr_bytes))
    }
}

fn read_pipe_bounded(handle_raw: isize, max_bytes: usize) -> Vec<u8> {
    let handle = HANDLE(handle_raw as *mut core::ffi::c_void);
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    unsafe {
        loop {
            let mut n = 0u32;
            if ReadFile(handle, Some(&mut buf), Some(&mut n), None).is_err() || n == 0 {
                break;
            }
            let take = (n as usize).min(max_bytes.saturating_sub(out.len()));
            if take > 0 {
                out.extend_from_slice(&buf[..take]);
            }
            if out.len() >= max_bytes {
                break;
            }
        }
        let _ = CloseHandle(handle);
    }
    out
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

    match query_scheduled_task_info_com(false) {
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
            // Only attribute an inaccessible Admin task to THIS binary when installed in Program Files!
            // Portable executables must NOT assume an installed Admin task belongs to them or delete their own HKCU\Run (`BUG-29`).
            if can_use_elevated_auto_start() {
                return AutoStartStatus {
                    enabled: true,
                    elevated_task: true,
                    start_minimized: true,
                    elevated_task_access_denied: true,
                    has_duplicate_run_entry: has_run_entry,
                };
            }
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
/// Honors optional `--target-sid <SID>` for Over-the-Shoulder UAC (`BUG-16`).
pub fn try_handle_autostart_helper_cli(args: &[String]) -> Option<i32> {
    let target_sid = parse_cli_arg_value(args, "--target-sid");
    if args.iter().any(|a| a == "--apply-autostart-task") {
        let minimized = args.iter().any(|a| a == "--minimized");
        let res = apply_elevated_task_in_process_for_sid(minimized, target_sid.as_deref());
        return Some(if res.is_ok() { 0 } else { 1 });
    }
    if args.iter().any(|a| a == "--remove-autostart-task") {
        let res = delete_scheduled_task_com_for_sid(target_sid.as_deref());
        return Some(if res.is_ok() { 0 } else { 1 });
    }
    None
}

fn parse_cli_arg_value(args: &[String], flag: &str) -> Option<String> {
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == flag {
            return iter.next().cloned();
        }
        if let Some(rest) = arg.strip_prefix(&format!("{flag}=")) {
            return Some(rest.to_string());
        }
    }
    None
}

fn is_valid_windows_sid(sid: &str) -> bool {
    sid.starts_with("S-1-")
        && sid.len() >= 8
        && sid.len() <= 128
        && sid.chars().all(|c| c.is_ascii_digit() || c == '-' || c == 'S')
}

fn apply_elevated_task_in_process_for_sid(
    start_minimized: bool,
    target_sid: Option<&str>,
) -> Result<(), String> {
    let exe = env::current_exe().map_err(|e| {
        if s_vi() {
            format!("Không xác định được đường dẫn ứng dụng: {e}")
        } else {
            format!("Cannot determine executable path: {e}")
        }
    })?;
    if !is_exe_in_admin_protected_dir(&exe) {
        return Err(s_tr(
            "Bảo mật Windows: Chỉ cho phép tự khởi động quyền Administrator khi MinKey được cài đặt trong Program Files (bản cài đặt NSIS/MSI). Bản Portable trong thư mục người dùng có thể dùng tự khởi động thông thường.",
            "Windows Security: Administrator auto-start is only allowed when MinKey is installed in Program Files (NSIS/MSI installer). Portable builds can use standard user auto-start.",
        )
        .to_string());
    }
    let validated_sid = target_sid
        .map(str::trim)
        .filter(|s| is_valid_windows_sid(s));
    let user_id = validated_sid
        .map(ToString::to_string)
        .or_else(current_windows_user_sid)
        .unwrap_or_else(current_windows_user_id_fallback);
    let task_name = validated_sid
        .map(task_name_for_sid)
        .unwrap_or_else(current_user_task_name);
    let xml = build_scheduled_task_xml(&user_id, &exe.display().to_string(), start_minimized);
    register_scheduled_task_com(&task_name, &xml)
}

/// Configures Windows auto-start securely via Task Scheduler 2.0 COM API (`ITaskService`) or `HKCU\...\Run`.
pub fn set_auto_start_configured(
    enabled: bool,
    run_as_admin: bool,
    start_minimized: bool,
) -> Result<AutoStartStatus, String> {
    if !enabled {
        delete_run_registry_value()?;
        // Include disabled tasks when disabling so orphaned disabled tasks are cleaned too (`BUG-29`)!
        match query_scheduled_task_info_com(true) {
            TaskQueryResult::Found(_) | TaskQueryResult::AccessDenied => {
                delete_scheduled_task_with_elevation()?;
            }
            TaskQueryResult::NotFound => {}
        }
        return Ok(AutoStartStatus::default());
    }

    let exe = env::current_exe().map_err(|e| {
        if s_vi() {
            format!("Không xác định được đường dẫn ứng dụng: {e}")
        } else {
            format!("Cannot determine executable path: {e}")
        }
    })?;
    let exe_str = exe.display().to_string();

    if run_as_admin {
        if !is_exe_in_admin_protected_dir(&exe) {
            return Err(s_tr(
                "Để chống leo thang đặc quyền (LPE), tự khởi động quyền Administrator không UAC chỉ hỗ trợ khi MinKey được cài đặt trong Program Files (bộ cài NSIS/MSI). Với bản Portable, hãy tắt tuỳ chọn tự động nâng quyền Admin hoặc cài đặt qua file setup.",
                "To prevent local privilege escalation (LPE), UAC-free Administrator auto-start is only supported when MinKey is installed in Program Files. For Portable builds, disable auto-elevate or use the setup installer.",
            )
            .to_string());
        }

        if is_running_as_admin() {
            apply_elevated_task_in_process_for_sid(start_minimized, None)?;
        } else {
            let mut helper_args = String::from("--apply-autostart-task");
            if start_minimized {
                helper_args.push_str(" --minimized");
            }
            if let Some(sid) = current_windows_user_sid()
                && is_valid_windows_sid(&sid)
            {
                helper_args.push_str(" --target-sid ");
                helper_args.push_str(&sid);
            }
            run_self_elevated_helper(&helper_args)?;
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
        match query_scheduled_task_info_com(true) {
            TaskQueryResult::Found(_) | TaskQueryResult::AccessDenied => {
                if can_use_elevated_auto_start() || is_running_as_admin() {
                    delete_scheduled_task_with_elevation()?;
                }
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
    if !paths_match_win(&reg_exe, &old_exe.display().to_string()) {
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
        Err(s_tr(
            "Người dùng đã từ chối hộp thoại UAC hoặc không thể nâng quyền.",
            "UAC elevation prompt was cancelled or failed.",
        )
        .to_string())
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
        unsafe { CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER) }.map_err(|e| {
            if s_vi() {
                format!("Không thể khởi tạo COM Task Scheduler: {e}")
            } else {
                format!("Failed to initialize Task Scheduler COM: {e}")
            }
        })?;
    let empty = VARIANT::default();
    unsafe { service.Connect(&empty, &empty, &empty, &empty) }.map_err(|e| {
        if s_vi() {
            format!("Không thể kết nối dịch vụ Task Scheduler: {e}")
        } else {
            format!("Failed to connect to Task Scheduler service: {e}")
        }
    })?;
    let root_path = BSTR::from("\\");
    unsafe { service.GetFolder(&root_path) }.map_err(|e| {
        if s_vi() {
            format!("Không thể truy cập thư mục gốc Task Scheduler: {e}")
        } else {
            format!("Failed to access Task Scheduler root folder: {e}")
        }
    })
}

fn query_scheduled_task_info_com(include_disabled: bool) -> TaskQueryResult {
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
                // Skip tasks manually disabled in Windows Task Scheduler unless querying for cleanup
                if !include_disabled
                    && unsafe { task.Enabled() }.map(|b| !b.as_bool()).unwrap_or(false)
                {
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

fn register_scheduled_task_com(task_name: &str, xml: &str) -> Result<(), String> {
    let _com = ScopedComInit::enter();
    let root = unsafe { connect_task_root_folder() }?;

    let bstr_name = BSTR::from(task_name);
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
    .map_err(|e| {
        if s_vi() {
            format!("Không thể đăng ký tác vụ Task Scheduler quyền Admin qua COM: {e}")
        } else {
            format!("Failed to register elevated Task Scheduler task via COM: {e}")
        }
    })?;

    // Clean up legacy shared task name when migrating to per-user SID task
    if task_name != LEGACY_TASK_NAME {
        let legacy = BSTR::from(LEGACY_TASK_NAME);
        let _ = unsafe { root.DeleteTask(&legacy, 0) };
    }
    Ok(())
}

fn delete_scheduled_task_com_for_sid(target_sid: Option<&str>) -> Result<(), String> {
    let _com = ScopedComInit::enter();
    let root = unsafe { connect_task_root_folder() }?;

    let mut names = vec![current_user_task_name(), LEGACY_TASK_NAME.to_string()];
    if let Some(sid) = target_sid.map(str::trim).filter(|s| is_valid_windows_sid(s)) {
        let target_name = task_name_for_sid(sid);
        if !names.contains(&target_name) {
            names.insert(0, target_name);
        }
    }

    let mut last_err: Option<String> = None;
    for name in names {
        let bstr = BSTR::from(name.as_str());
        if let Err(err) = unsafe { root.DeleteTask(&bstr, 0) } {
            let hr = err.code().0 as u32;
            // Ignore ERROR_FILE_NOT_FOUND (`0x80070002`) AND ERROR_PATH_NOT_FOUND (`0x80070003`) (`BUG-29`)
            if hr != 0x8007_0002 && hr != 0x8007_0003 {
                last_err = Some(if s_vi() {
                    format!("Không thể xoá tác vụ Task Scheduler ({name}): {err}")
                } else {
                    format!("Failed to delete Task Scheduler task ({name}): {err}")
                });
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
        delete_scheduled_task_com_for_sid(None)
    } else {
        let mut params = String::from("--remove-autostart-task");
        if let Some(sid) = current_windows_user_sid()
            && is_valid_windows_sid(&sid)
        {
            params.push_str(" --target-sid ");
            params.push_str(&sid);
        }
        run_self_elevated_helper(&params)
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
            return Err(s_tr(
                "Cần xác nhận hộp thoại UAC (Yes) 1 lần để cấu hình tự khởi động quyền Administrator.",
                "One-time UAC confirmation (Yes) is required to configure Administrator auto-start.",
            )
            .to_string());
        }
        if sei.hProcess.is_invalid() {
            return Err(s_tr(
                "Không thể theo dõi tiến trình nâng quyền khi cấu hình Task Scheduler.",
                "Unable to monitor elevated helper process while configuring Task Scheduler.",
            )
            .to_string());
        }
        let wait = WaitForSingleObject(sei.hProcess, 60_000);
        if wait != WAIT_OBJECT_0 {
            let _ = CloseHandle(sei.hProcess);
            return Err(s_tr(
                "Hết thời gian chờ cấu hình Task Scheduler quyền Administrator.",
                "Timed out configuring Administrator Task Scheduler task.",
            )
            .to_string());
        }
        let mut code = 1u32;
        let _ = GetExitCodeProcess(sei.hProcess, &mut code);
        let _ = CloseHandle(sei.hProcess);
        if code != 0 {
            return Err(if s_vi() {
                format!(
                    "Windows Task Scheduler trả về mã lỗi ({code}) khi cấu hình tác vụ tự khởi động."
                )
            } else {
                format!("Windows Task Scheduler returned error code ({code}) while configuring auto-start.")
            });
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
        .map_err(|e| {
            if s_vi() {
                format!("Không thể mở khoá Registry khởi động: {e}")
            } else {
                format!("Cannot open startup Registry key: {e}")
            }
        })?;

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
        .map_err(|e| {
            if s_vi() {
                format!("Không thể ghi giá trị khởi động: {e}")
            } else {
                format!("Cannot write startup Registry value: {e}")
            }
        });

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

        let open_err = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey_w.as_ptr()),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        );
        if open_err.is_ok() {
            let err = RegDeleteValueW(hkey, PCWSTR(val_w.as_ptr()));
            let _ = RegCloseKey(hkey);
            // Ignore ERROR_FILE_NOT_FOUND (2)
            if err.0 != 0 && err.0 != 2 {
                let _ = GetLastError();
                return Err(if s_vi() {
                    format!("Không thể xoá giá trị khởi động Registry (mã {}).", err.0)
                } else {
                    format!("Cannot delete startup Registry value (code {}).", err.0)
                });
            }
        } else if open_err.0 != 2 {
            // Only ignore ERROR_FILE_NOT_FOUND (2); surface real permission / GPO failures (`BUG-29`)!
            return Err(if s_vi() {
                format!(
                    "Không thể mở khoá Registry khởi động để xoá (mã {}).",
                    open_err.0
                )
            } else {
                format!(
                    "Cannot open startup Registry key for removal (code {}).",
                    open_err.0
                )
            });
        }
        clear_startup_approved_run_value();
        Ok(())
    }
}
