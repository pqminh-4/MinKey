use std::env;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;

use crate::provider::{AiError, AiExecutionResult, CancelToken, sanitize_model_output};

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MAX_CLI_OUTPUT_BYTES: usize = 4 * 1024 * 1024;
static CODEX_TMP_SEQ: AtomicU64 = AtomicU64::new(1);

/// Strict allowlist for CLI `--model` / `-m` arguments to prevent shell metacharacter & flag injection.
pub fn validate_cli_model_arg(model: &str) -> Result<Option<&str>, AiError> {
    let trimmed = model.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("default") {
        return Ok(None);
    }
    if trimmed.len() > 128
        || trimmed.starts_with('-')
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ':' | '/'))
    {
        return Err(AiError::localized(
            "Tên Model CLI không hợp lệ (không bắt đầu bằng '-' và chỉ cho phép chữ, số, . _ - : /).",
            "Invalid CLI model name (must not start with '-' and may only contain letters, digits, or . _ - : /).",
        ));
    }
    Ok(Some(trimmed))
}

struct TempFileGuard(PathBuf);

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// RAII Windows Job Object guard (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) so dropping on timeout or cancellation
/// terminates the entire CLI process tree (including orphaned grandchild `node.exe` processes!).
#[cfg(target_os = "windows")]
struct KillTreeJobGuard(windows::Win32::Foundation::HANDLE);

#[cfg(target_os = "windows")]
unsafe impl Send for KillTreeJobGuard {}

#[cfg(target_os = "windows")]
impl KillTreeJobGuard {
    fn attach_pid(pid: u32) -> Option<Self> {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject,
        };
        use windows::Win32::System::Threading::{
            OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
        };

        unsafe {
            let job = CreateJobObjectW(None, None).ok()?;
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
            .is_err()
            {
                let _ = CloseHandle(job);
                return None;
            }
            if let Ok(proc_h) = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, false, pid) {
                let assigned = AssignProcessToJobObject(job, proc_h).is_ok();
                let _ = CloseHandle(proc_h);
                if assigned {
                    return Some(Self(job));
                }
            }
            let _ = CloseHandle(job);
            None
        }
    }
}

#[cfg(target_os = "windows")]
impl Drop for KillTreeJobGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

fn base64_encode_bytes(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 {
            u32::from(chunk[1])
        } else {
            0
        };
        let b2 = if chunk.len() > 2 {
            u32::from(chunk[2])
        } else {
            0
        };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// Encodes a PowerShell script as UTF-16LE Base64 for `-EncodedCommand`, and embeds arbitrary file paths
/// via `[Text.Encoding]::UTF8.GetString([Convert]::FromBase64String(...))` — 100% immune to ASCII and
/// Windows PowerShell 5.1 Unicode curly-quote (`‘` `’` `‚` `‛`) injection!
pub fn encode_powershell_command(script: &str) -> String {
    let mut utf16_bytes = Vec::with_capacity(script.len() * 2);
    for unit in script.encode_utf16() {
        utf16_bytes.extend_from_slice(&unit.to_le_bytes());
    }
    base64_encode_bytes(&utf16_bytes)
}

fn ps_path_expr_from_utf8(path: &str) -> String {
    let b64 = base64_encode_bytes(path.as_bytes());
    format!("[System.Text.Encoding]::UTF8.GetString([System.Convert]::FromBase64String('{b64}'))")
}

/// Availability status of official Google Gemini / Antigravity CLI & OpenAI Codex CLI on this machine.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CliLoginStatus {
    pub gemini_cli_installed: bool,
    pub gemini_cli_path: Option<String>,
    pub codex_cli_installed: bool,
    pub codex_cli_path: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GoogleCliKind {
    /// Official Antigravity CLI (`agy.exe`) — current Google CLI for individual Google accounts.
    Antigravity,
    /// Legacy `@google/gemini-cli` (`gemini.cmd`) — fallback for Google Workspace / API-backed setups.
    LegacyGemini,
}

fn find_google_cli() -> Option<(GoogleCliKind, PathBuf)> {
    if let Some(agy) = find_cli_binary("agy") {
        return Some((GoogleCliKind::Antigravity, agy));
    }
    if let Some(gemini) = find_cli_binary("gemini") {
        return Some((GoogleCliKind::LegacyGemini, gemini));
    }
    None
}

/// Inspects `PATH`, `%USERPROFILE%\.gemini\bin`, `%APPDATA%\npm`, and `%LOCALAPPDATA%\pnpm`
/// for official Google (`agy` / `gemini`) and OpenAI (`codex`) CLI executables.
pub fn detect_cli_status() -> CliLoginStatus {
    let google = find_google_cli();
    let codex = find_cli_binary("codex");
    CliLoginStatus {
        gemini_cli_installed: google.is_some(),
        gemini_cli_path: google.map(|(_, p)| p.display().to_string()),
        codex_cli_installed: codex.is_some(),
        codex_cli_path: codex.map(|p| p.display().to_string()),
    }
}

pub fn find_cli_binary(name: &str) -> Option<PathBuf> {
    let candidates: Vec<String> = if cfg!(windows) {
        // Never pick extensionless POSIX shims on Windows (npm installs both `foo` and `foo.cmd`!)
        vec![
            format!("{name}.exe"),
            format!("{name}.cmd"),
            format!("{name}.bat"),
        ]
    } else {
        vec![name.to_string()]
    };
    find_binary_candidates(&candidates)
}

#[cfg(target_os = "windows")]
fn find_exe_only(name: &str) -> Option<PathBuf> {
    find_binary_candidates(&[format!("{name}.exe")])
}

fn find_binary_candidates(candidates: &[String]) -> Option<PathBuf> {
    if let Some(path_var) = env::var_os("PATH") {
        for dir in env::split_paths(&path_var) {
            // Skip empty or relative PATH entries (e.g. `.`) to prevent CWD binary hijacking!
            if !dir.is_absolute() {
                continue;
            }
            for cand in candidates {
                let p = dir.join(cand);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }

    let mut home_dirs: Vec<PathBuf> = Vec::new();
    #[cfg(target_os = "windows")]
    if let Some(explorer_home) = minkey_platform_win::query_explorer_user_profile_dir() {
        home_dirs.push(explorer_home);
    }
    if let Some(env_home) = env::var_os("USERPROFILE").or_else(|| env::var_os("HOME")) {
        let p = PathBuf::from(env_home);
        if !home_dirs.iter().any(|h| h == &p) {
            home_dirs.push(p);
        }
    }

    for home in &home_dirs {
        for rel_dir in [
            PathBuf::from(".gemini").join("bin"),
            PathBuf::from("AppData").join("Roaming").join("npm"),
            PathBuf::from("AppData").join("Local").join("pnpm"),
        ] {
            let dir = home.join(rel_dir);
            for cand in candidates {
                let p = dir.join(cand);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }

    if let Some(appdata) = env::var_os("APPDATA") {
        let npm_dir = PathBuf::from(&appdata).join("npm");
        for cand in candidates {
            let p = npm_dir.join(cand);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    if let Some(local) = env::var_os("LOCALAPPDATA") {
        let pnpm_dir = PathBuf::from(&local).join("pnpm");
        for cand in candidates {
            let p = pnpm_dir.join(cand);
            if p.is_file() {
                return Some(p);
            }
        }
    }

    None
}

/// Opens a visible **de-elevated** Standard-User PowerShell window (from `System32`, using Base64
/// `-EncodedCommand`) guiding the user through official Google / ChatGPT browser OAuth login.
pub fn launch_cli_login_terminal(cli_provider: &str) -> Result<(), String> {
    launch_cli_login_terminal_localized(cli_provider, true)
}

/// Localized variant of [`launch_cli_login_terminal`] (`P1-04`).
pub fn launch_cli_login_terminal_localized(cli_provider: &str, is_vi: bool) -> Result<(), String> {
    let script = match cli_provider {
        "gemini_cli" => match find_google_cli() {
            Some((GoogleCliKind::Antigravity, path)) => {
                let bin_expr = ps_path_expr_from_utf8(&path.display().to_string());
                format!(
                    "$bin = {bin_expr}; Write-Host 'MinKey da phat hien Google Antigravity CLI (agy)!' -ForegroundColor Cyan; Write-Host 'Neu chua dang nhap, hay lam theo huong dan tren man hinh hoac go /quit de thoat.' -ForegroundColor Gray; & $bin"
                )
            }
            Some((GoogleCliKind::LegacyGemini, path)) => {
                let bin_expr = ps_path_expr_from_utf8(&path.display().to_string());
                format!(
                    "$bin = {bin_expr}; Write-Host 'Luu y: Google da chuyen tai khoan ca nhan sang Antigravity CLI (https://antigravity.google).' -ForegroundColor Yellow; Start-Process 'https://antigravity.google'; Write-Host 'Hoac ban van co the dang nhap gemini CLI (Workspace/API) ben duoi:' -ForegroundColor Cyan; & $bin"
                )
            }
            None => {
                "Write-Host 'Dang mo trang chinh chu Google Antigravity (https://antigravity.google) de cai dat agy CLI...' -ForegroundColor Cyan; Start-Process 'https://antigravity.google'; Write-Host 'Sau khi cai xong Antigravity, bam nut Lam moi trong MinKey de tu dong nhan dien agy.exe!' -ForegroundColor Green".to_string()
            }
        },
        "codex_cli" => {
            if let Some(path) = find_cli_binary("codex") {
                let bin_expr = ps_path_expr_from_utf8(&path.display().to_string());
                format!(
                    "$bin = {bin_expr}; Write-Host 'Dang mo OpenAI Codex CLI de dang nhap tai khoan ChatGPT...' -ForegroundColor Cyan; & $bin login"
                )
            } else {
                "if (Get-Command npm -ErrorAction SilentlyContinue) { Write-Host 'Dang cai dat OpenAI Codex CLI chinh chu (@openai/codex)...' -ForegroundColor Cyan; npm install -g @openai/codex; if ($LASTEXITCODE -eq 0) { codex login } } else { Write-Host 'Chua phat hien Node.js / npm tren may. Dang mo trang tai Node.js LTS (https://nodejs.org)...' -ForegroundColor Yellow; Start-Process 'https://nodejs.org' }".to_string()
            }
        }
        _ => {
            return Err(if is_vi {
                "Provider CLI không hợp lệ."
            } else {
                "Invalid CLI provider."
            }
            .to_string());
        }
    };

    #[cfg(target_os = "windows")]
    {
        let ps_exe = minkey_platform_win::system32_binary(r"WindowsPowerShell\v1.0\powershell.exe");
        let encoded = encode_powershell_command(&script);
        let raw_args = format!("-NoExit -EncodedCommand {encoded}");
        // Strictly de-elevate when running as Administrator (`BUG-07`, `BUG-09`): NEVER open an Admin PowerShell!
        if minkey_platform_win::is_running_as_admin() {
            return minkey_platform_win::spawn_unelevated_process(&ps_exe, &raw_args, false)
                .map_err(|e| {
                    if is_vi {
                        format!(
                            "Không thể hạ quyền xuống Standard User để mở PowerShell đăng nhập ({e}). Vì lý do bảo mật, MinKey từ chối mở terminal đăng nhập bằng quyền Administrator."
                        )
                    } else {
                        format!(
                            "Cannot de-elevate to Standard User to open login PowerShell ({e}). For security, MinKey refuses to open a login terminal as Administrator."
                        )
                    }
                });
        }
        std::process::Command::new(&ps_exe)
            .args(["-NoExit", "-EncodedCommand", &encoded])
            .spawn()
            .map_err(|e| {
                if is_vi {
                    format!("Không thể mở PowerShell đăng nhập: {e}")
                } else {
                    format!("Failed to launch login PowerShell: {e}")
                }
            })?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = script;
        Err(if is_vi {
            "Chỉ hỗ trợ mở terminal đăng nhập tự động trên Windows."
        } else {
            "Automatic CLI login terminal is only supported on Windows."
        }
        .to_string())
    }
}

/// Runs Google's official Antigravity CLI (`agy`) — or falls back to `gemini` CLI — headlessly
/// using the user's logged-in Google account (zero API key required).
/// Always pipes prompts over stdin so user text is NEVER exposed on OS process command lines!
pub async fn run_gemini_cli(
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
) -> Result<AiExecutionResult, AiError> {
    run_gemini_cli_cancellable(model, system_prompt, user_prompt, None).await
}

/// Cancellable variant of [`run_gemini_cli`].
pub async fn run_gemini_cli_cancellable(
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    cancel: Option<&CancelToken>,
) -> Result<AiExecutionResult, AiError> {
    if cancel.is_some_and(CancelToken::is_cancelled) {
        return Err(AiError::Cancelled);
    }
    let valid_model = validate_cli_model_arg(model)?;
    let (kind, bin) = find_google_cli().ok_or_else(|| {
        AiError::localized(
            "Chưa cài Google Antigravity CLI (`agy`). Hãy bấm nút 'Cài đặt & Đăng nhập Google CLI' trong mục AI Inline Assistant hoặc dùng Gemini Web.",
            "Google Antigravity CLI (`agy`) is not installed. Click 'Install & Sign in Google CLI' in AI Inline Assistant settings or switch to Gemini Web.",
        )
    })?;

    let started = Instant::now();
    let combined = format!("{system_prompt}\n\n{user_prompt}");

    match kind {
        GoogleCliKind::Antigravity => {
            let mut args = vec![
                "--output-format".to_string(),
                "text".to_string(),
                "--disable-slash-commands".to_string(),
                "--effort".to_string(),
                "low".to_string(),
            ];
            if let Some(m) = valid_model {
                args.push("--model".to_string());
                args.push(m.to_string());
            }
            args.push("-p".to_string());
            args.push(String::new());

            let output = run_cli_invocation(
                &bin,
                &args,
                &app_private_temp_dir(),
                &combined,
                Duration::from_secs(75),
                "Google Antigravity CLI (agy)",
                cancel,
            )
            .await?;

            if output.exit_code != 0 {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
                let detail = if !stderr.is_empty() {
                    stderr
                } else if !stdout.is_empty() {
                    stdout
                } else {
                    "Antigravity CLI trả về lỗi — hãy kiểm tra phiên đăng nhập Google của `agy`."
                        .to_string()
                };
                return Err(AiError::CliFailed {
                    exit_code: output.exit_code,
                    detail,
                });
            }

            let stdout = String::from_utf8_lossy(&output.stdout).to_string();
            let cleaned = sanitize_model_output(&stdout);
            if cleaned.is_empty() {
                return Err(AiError::EmptyResponse);
            }

            Ok(AiExecutionResult {
                output_text: cleaned,
                elapsed_ms: started.elapsed().as_millis() as u64,
                provider: "gemini_cli".to_string(),
                model: valid_model
                    .map(ToString::to_string)
                    .unwrap_or_else(|| "Gemini via Antigravity CLI (Google Login)".to_string()),
            })
        }
        GoogleCliKind::LegacyGemini => {
            let mut args: Vec<String> = Vec::new();
            if let Some(m) = valid_model {
                args.push("-m".to_string());
                args.push(m.to_string());
            }
            args.push("-p".to_string());
            args.push(String::new());

            let output = run_cli_invocation(
                &bin,
                &args,
                &app_private_temp_dir(),
                &combined,
                Duration::from_secs(75),
                "Google Gemini CLI",
                cancel,
            )
            .await?;

            if output.exit_code != 0 {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                if stderr.contains("no longer supported") || stderr.contains("antigravity.google") {
                    return Err(AiError::localized(
                        "Google đã ngừng hỗ trợ đăng nhập tài khoản cá nhân trên `gemini` CLI cũ và chuyển sang Antigravity CLI (`agy` tại https://antigravity.google). Hãy cài Antigravity CLI để MinKey tự nhận diện `agy.exe`, hoặc chuyển sang Gemini Web / Codex CLI.",
                        "Google deprecated personal sign-in on legacy `gemini` CLI in favor of Antigravity CLI (`agy` at https://antigravity.google). Install Antigravity CLI or switch to Gemini Web / Codex CLI.",
                    ));
                }
                let detail = if stderr.is_empty() {
                    "Gemini CLI trả về lỗi — hãy kiểm tra phiên đăng nhập Google.".to_string()
                } else {
                    stderr
                };
                return Err(AiError::CliFailed {
                    exit_code: output.exit_code,
                    detail,
                });
            }

            let stdout = String::from_utf8_lossy(&output.stdout).to_string();
            let cleaned = sanitize_model_output(&stdout);
            if cleaned.is_empty() {
                return Err(AiError::EmptyResponse);
            }

            Ok(AiExecutionResult {
                output_text: cleaned,
                elapsed_ms: started.elapsed().as_millis() as u64,
                provider: "gemini_cli".to_string(),
                model: valid_model
                    .map(ToString::to_string)
                    .unwrap_or_else(|| "Gemini CLI (Google Login)".to_string()),
            })
        }
    }
}

fn app_private_temp_dir() -> PathBuf {
    // When running elevated under Over-the-Shoulder UAC, prefer the desktop Explorer user's
    // own `AppData\Local\MinKey\tmp` so de-elevated Antigravity/Gemini & Codex CLIs have write access (`P1-06`).
    #[cfg(target_os = "windows")]
    if minkey_platform_win::is_running_as_admin()
        && let Some(profile_dir) = minkey_platform_win::query_explorer_user_profile_dir()
    {
        let dir = profile_dir
            .join("AppData")
            .join("Local")
            .join("MinKey")
            .join("tmp");
        if std::fs::create_dir_all(&dir).is_ok() {
            return dir;
        }
    }
    if let Some(local) = env::var_os("LOCALAPPDATA") {
        let dir = PathBuf::from(local).join("MinKey").join("tmp");
        if std::fs::create_dir_all(&dir).is_ok() {
            return dir;
        }
    }
    env::temp_dir()
}

/// Runs OpenAI's official `codex` CLI headlessly (using the user's logged-in ChatGPT Plus/Pro account, zero API key!).
pub async fn run_codex_cli(
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
) -> Result<AiExecutionResult, AiError> {
    run_codex_cli_cancellable(model, system_prompt, user_prompt, None).await
}

/// Cancellable variant of [`run_codex_cli`].
pub async fn run_codex_cli_cancellable(
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    cancel: Option<&CancelToken>,
) -> Result<AiExecutionResult, AiError> {
    if cancel.is_some_and(CancelToken::is_cancelled) {
        return Err(AiError::Cancelled);
    }
    let valid_model = validate_cli_model_arg(model)?;
    let bin = find_cli_binary("codex").ok_or_else(|| {
        AiError::localized(
            "Chưa cài OpenAI Codex CLI (`@openai/codex`). Hãy bấm nút 'Cài đặt & Đăng nhập ChatGPT' trong mục AI Inline Assistant.",
            "OpenAI Codex CLI (`@openai/codex`) is not installed. Click 'Install & Sign in ChatGPT' in AI Inline Assistant settings.",
        )
    })?;

    let started = Instant::now();
    let combined = format!("{system_prompt}\n\n{user_prompt}");

    let tmp_dir = app_private_temp_dir();
    let mut out_file = None;
    for _ in 0..8 {
        let seq = CODEX_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let candidate = tmp_dir.join(format!(
            "minkey_codex_{}_{}_{}.txt",
            std::process::id(),
            seq,
            nanos
        ));
        if std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
            .is_ok()
        {
            out_file = Some(candidate);
            break;
        }
    }
    let out_file = out_file.ok_or_else(|| {
        AiError::localized(
            "Không thể tạo tệp tạm an toàn cho Codex CLI.",
            "Failed to create a secure temporary output file for Codex CLI.",
        )
    })?;
    let _out_guard = TempFileGuard(out_file.clone());

    let uses_cmd_shell = will_use_cmd_shell(&bin);
    let mut args = vec![
        "exec".to_string(),
        "--skip-git-repo-check".to_string(),
        "--sandbox".to_string(),
        "read-only".to_string(),
    ];

    // Avoid `=` argument splitting when falling back to `cmd.exe` batch shims
    if !uses_cmd_shell {
        args.push("-c".to_string());
        args.push("model_reasoning_effort=\"low\"".to_string());
    }

    if let Some(m) = valid_model {
        args.push("-m".to_string());
        args.push(m.to_string());
    }
    args.push("-o".to_string());
    args.push(out_file.display().to_string());
    args.push("-".to_string());

    let output = run_cli_invocation(
        &bin,
        &args,
        &tmp_dir,
        &combined,
        Duration::from_secs(75),
        "OpenAI Codex CLI",
        cancel,
    )
    .await?;

    if output.exit_code != 0 {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let detail = if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            "Codex CLI trả về lỗi — hãy kiểm tra bạn đã đăng nhập ChatGPT bằng lệnh `codex login` chưa."
                .to_string()
        };
        return Err(AiError::CliFailed {
            exit_code: output.exit_code,
            detail,
        });
    }

    let file_text = tokio::fs::read_to_string(&out_file).await.ok();
    let raw = file_text
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| String::from_utf8_lossy(&output.stdout).to_string());
    let cleaned = sanitize_model_output(&raw);
    if cleaned.is_empty() {
        return Err(AiError::EmptyResponse);
    }

    Ok(AiExecutionResult {
        output_text: cleaned,
        elapsed_ms: started.elapsed().as_millis() as u64,
        provider: "codex_cli".to_string(),
        model: valid_model
            .map(ToString::to_string)
            .unwrap_or_else(|| "Codex CLI (ChatGPT Login)".to_string()),
    })
}

struct CliCapturedOutput {
    exit_code: i32,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

/// Safely quotes a single token for `cmd.exe /C`, neutralizing shell metacharacters
/// (`& | < > ^ % ! ( ) ;`) and rejecting control characters (`\r`, `\n`, `\0`).
fn quote_cmd_c_arg(arg: &str) -> Result<String, String> {
    if arg.chars().any(|c| matches!(c, '\0' | '\r' | '\n')) {
        return Err("Tham số cmd.exe không được chứa NUL hoặc ký tự xuống dòng.".to_string());
    }
    if arg.is_empty() {
        return Ok("\"\"".to_string());
    }
    // Percent expansion (`%VAR%`) happens even inside double quotes in `cmd.exe`, so neutralize `%`!
    if arg.contains('%') {
        return Err("Tham số cmd.exe không được chứa ký tự '%'.".to_string());
    }
    let needs_quotes = arg.chars().any(|c| {
        matches!(
            c,
            ' ' | '\t' | '"' | '&' | '|' | '<' | '>' | '^' | '!' | '(' | ')' | ';' | ',' | '='
        )
    });
    if !needs_quotes {
        return Ok(arg.to_string());
    }
    #[cfg(target_os = "windows")]
    {
        let base = minkey_platform_win::quote_windows_arg(arg)?;
        if base.starts_with('"') {
            Ok(base)
        } else {
            Ok(format!("\"{base}\""))
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(format!("\"{}\"", arg.replace('"', "\\\"")))
    }
}

/// Formats `cmd.exe /C` raw arguments with proper outer quotes so paths containing spaces
/// (`C:\Users\Quoc Minh\AppData\Roaming\npm\gemini.cmd`) and metacharacters are safely neutralized (`BUG-27`)!
pub fn format_cmd_c_raw_args(bin: &Path, args: &[String]) -> Result<String, String> {
    let mut parts = Vec::with_capacity(args.len() + 1);
    parts.push(quote_cmd_c_arg(&bin.display().to_string())?);
    for a in args {
        parts.push(quote_cmd_c_arg(a)?);
    }
    // Per `cmd.exe /?`, when multiple quoted tokens exist, wrap the entire `/C` payload in outer quotes!
    Ok(format!("/C \"{}\"", parts.join(" ")))
}

#[cfg(target_os = "windows")]
fn resolve_cli_execution_plan(bin: &Path, args: &[String]) -> (PathBuf, Vec<String>, bool) {
    let ext = bin
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "cmd" || ext == "bat" {
        if let Some((node, script)) = try_resolve_npm_cmd_shim(bin) {
            let mut full_args = Vec::with_capacity(args.len() + 1);
            full_args.push(script.display().to_string());
            full_args.extend(args.iter().cloned());
            return (node, full_args, false);
        }
        let cmd_exe = minkey_platform_win::system32_binary("cmd.exe");
        return (cmd_exe, args.to_vec(), true);
    }
    (bin.to_path_buf(), args.to_vec(), false)
}

fn will_use_cmd_shell(bin: &Path) -> bool {
    #[cfg(target_os = "windows")]
    {
        let ext = bin
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        (ext == "cmd" || ext == "bat") && try_resolve_npm_cmd_shim(bin).is_none()
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = bin;
        false
    }
}

/// Runs a headless AI CLI with piped stdin/stdout/stderr:
/// - When MinKey runs as Administrator on Windows, executes **strictly de-elevated** as Standard User
///   via `spawn_unelevated_command_captured` (zero Medium→High LPE on `%APPDATA%\npm` / `.gemini\bin` — `BUG-07`!).
/// - When running as Standard User, runs asynchronously via Tokio with a Kill-On-Close Job Object and a
///   short post-exit pipe drain grace window so orphaned child handles NEVER stall 75s (`BUG-27`)!
async fn run_cli_invocation(
    bin: &Path,
    args: &[String],
    work_dir: &Path,
    stdin_payload: &str,
    timeout: Duration,
    label: &str,
    cancel: Option<&CancelToken>,
) -> Result<CliCapturedOutput, AiError> {
    if cancel.is_some_and(CancelToken::is_cancelled) {
        return Err(AiError::Cancelled);
    }

    #[cfg(target_os = "windows")]
    {
        let (exe, resolved_args, uses_cmd_shell) = resolve_cli_execution_plan(bin, args);

        if minkey_platform_win::is_running_as_admin() {
            let raw_args = if uses_cmd_shell {
                format_cmd_c_raw_args(bin, args).map_err(AiError::Network)?
            } else {
                let mut quoted = Vec::with_capacity(resolved_args.len());
                for a in &resolved_args {
                    quoted
                        .push(minkey_platform_win::quote_windows_arg(a).map_err(AiError::Network)?);
                }
                quoted.join(" ")
            };
            let work_owned = work_dir.to_path_buf();
            let stdin_owned = stdin_payload.as_bytes().to_vec();
            let label_owned = label.to_string();
            let cancel_atomic = cancel.map(CancelToken::as_atomic);
            let cancel_atomic_check = cancel_atomic.clone();

            let res = tokio::task::spawn_blocking(move || {
                minkey_platform_win::spawn_unelevated_command_captured_cancellable(
                    &exe,
                    &raw_args,
                    Some(&work_owned),
                    Some(&stdin_owned),
                    timeout,
                    cancel_atomic.as_deref(),
                )
            })
            .await
            .map_err(|e| {
                AiError::localized(
                    format!("Lỗi luồng thực thi {label_owned}: {e}"),
                    format!("Worker thread error running {label_owned}: {e}"),
                )
            })?;

            let (exit_code, stdout, stderr) = match res {
                Ok(v) => v,
                Err(msg) => {
                    if cancel_atomic_check
                        .as_deref()
                        .is_some_and(|f| f.load(Ordering::SeqCst))
                    {
                        return Err(AiError::Cancelled);
                    }
                    return Err(AiError::Network(msg));
                }
            };

            return Ok(CliCapturedOutput {
                exit_code,
                stdout,
                stderr,
            });
        }

        let mut cmd = Command::new(&exe);
        cmd.current_dir(work_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW)
            .kill_on_drop(true);
        if uses_cmd_shell {
            let raw = format_cmd_c_raw_args(bin, args).map_err(AiError::Network)?;
            cmd.raw_arg(raw);
        } else {
            cmd.args(&resolved_args);
        }
        return run_with_piped_stdin(cmd, stdin_payload, timeout, label, cancel).await;
    }

    #[cfg(not(target_os = "windows"))]
    {
        let mut cmd = Command::new(bin);
        cmd.current_dir(work_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .args(args)
            .kill_on_drop(true);
        run_with_piped_stdin(cmd, stdin_payload, timeout, label, cancel).await
    }
}

async fn read_pipe_capped<R: tokio::io::AsyncRead + Unpin>(mut reader: R) -> Vec<u8> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        match reader.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let remaining = MAX_CLI_OUTPUT_BYTES.saturating_sub(buf.len());
                if remaining > 0 {
                    buf.extend_from_slice(&chunk[..n.min(remaining)]);
                }
            }
        }
    }
    buf
}

/// Concurrently writes stdin and drains stdout/stderr **inside** `timeout`, attached to a Windows Job Object.
/// Waits for `child.wait()` first, then gives pipes a bounded post-exit drain grace window (`1200ms`) so
/// leaked grandchild pipe handles NEVER hang for 75 seconds (`BUG-27`)!
async fn run_with_piped_stdin(
    mut cmd: Command,
    stdin_payload: &str,
    timeout: Duration,
    label: &str,
    cancel: Option<&CancelToken>,
) -> Result<CliCapturedOutput, AiError> {
    if cancel.is_some_and(CancelToken::is_cancelled) {
        return Err(AiError::Cancelled);
    }

    cmd.kill_on_drop(true);
    let mut child = cmd.spawn().map_err(|e| {
        AiError::localized(
            format!("Không thể khởi chạy {label}: {e}"),
            format!("Failed to launch {label}: {e}"),
        )
    })?;

    #[cfg(target_os = "windows")]
    let job_guard = child.id().and_then(KillTreeJobGuard::attach_pid);

    let stdin_opt = child.stdin.take();
    let stdout_opt = child.stdout.take();
    let stderr_opt = child.stderr.take();
    let payload_bytes = stdin_payload.as_bytes().to_vec();

    let mut stdout_task = tokio::spawn(async move {
        match stdout_opt {
            Some(r) => read_pipe_capped(r).await,
            None => Vec::new(),
        }
    });
    let mut stderr_task = tokio::spawn(async move {
        match stderr_opt {
            Some(r) => read_pipe_capped(r).await,
            None => Vec::new(),
        }
    });
    let write_task = tokio::spawn(async move {
        if let Some(mut stdin) = stdin_opt {
            let _ = stdin.write_all(&payload_bytes).await;
            let _ = stdin.shutdown().await;
        }
    });

    let wait_res = if let Some(tok) = cancel {
        tokio::select! {
            biased;
            _ = tok.cancelled() => {
                write_task.abort();
                let _ = child.kill().await;
                #[cfg(target_os = "windows")]
                drop(job_guard);
                stdout_task.abort();
                stderr_task.abort();
                return Err(AiError::Cancelled);
            }
            res = tokio::time::timeout(timeout, child.wait()) => res,
        }
    } else {
        tokio::time::timeout(timeout, child.wait()).await
    };
    write_task.abort();

    let status = match wait_res {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => {
            #[cfg(target_os = "windows")]
            drop(job_guard);
            stdout_task.abort();
            stderr_task.abort();
            return Err(AiError::localized(
                format!("Lỗi chờ tiến trình {label}: {e}"),
                format!("Error waiting for {label} process: {e}"),
            ));
        }
        Err(_) => {
            let _ = child.kill().await;
            #[cfg(target_os = "windows")]
            drop(job_guard);
            stdout_task.abort();
            stderr_task.abort();
            return Err(AiError::localized(
                format!("{label} hết thời gian chờ ({}s).", timeout.as_secs()),
                format!("{label} timed out after {}s.", timeout.as_secs()),
            ));
        }
    };

    // Drop the Kill-On-Close Job Object BEFORE awaiting pipe EOF so any lingering grandchild
    // process holding stdout/stderr handles is terminated immediately and NEVER causes us to
    // discard 100% of already-written stdout!
    #[cfg(target_os = "windows")]
    drop(job_guard);

    let drain_grace = Duration::from_millis(1200);
    let stdout = match tokio::time::timeout(drain_grace, &mut stdout_task).await {
        Ok(Ok(v)) => v,
        _ => {
            stdout_task.abort();
            Vec::new()
        }
    };
    let stderr = match tokio::time::timeout(Duration::from_millis(400), &mut stderr_task).await {
        Ok(Ok(v)) => v,
        _ => {
            stderr_task.abort();
            Vec::new()
        }
    };

    Ok(CliCapturedOutput {
        exit_code: status.code().unwrap_or(1),
        stdout,
        stderr,
    })
}

/// Resolves standard npm/pnpm/yarn `.cmd` shims (`%dp0%\` or `%~dp0\`) directly to `(node.exe, entrypoint.js)`,
/// scanning ALL occurrences per line (handling single-line & multi-token shims) and preferring co-located `node.exe`!
#[cfg(target_os = "windows")]
fn try_resolve_npm_cmd_shim(bin: &Path) -> Option<(PathBuf, PathBuf)> {
    let dir = bin.parent()?;
    let content = std::fs::read_to_string(bin).ok()?;
    for line in content.lines() {
        for marker in ["%dp0%\\", "%~dp0\\"] {
            let mut search_from = 0usize;
            while let Some(rel_pos) = line[search_from..].find(marker) {
                let pos = search_from + rel_pos;
                let quoted = pos > 0 && line.as_bytes()[pos - 1] == b'"';
                let after = &line[pos + marker.len()..];
                let end = if quoted {
                    after.find(['"', '\r', '\n']).unwrap_or(after.len())
                } else {
                    after
                        .find(['"', ' ', '\t', ')', '\r', '\n'])
                        .unwrap_or(after.len())
                };
                let rel = &after[..end];
                search_from = pos + marker.len() + end;
                if rel.ends_with(".js") || rel.ends_with(".mjs") || rel.ends_with(".cjs") {
                    let script = dir.join(rel);
                    if script.is_file() {
                        // Prefer co-located `node.exe` beside the shim, else PATH `node.exe` (NEVER `node.cmd`!)
                        let colocated = dir.join("node.exe");
                        let node = if colocated.is_file() {
                            colocated
                        } else {
                            find_exe_only("node")?
                        };
                        return Some((node, script));
                    }
                }
            }
        }
    }
    None
}

/// Percent-encodes a UTF-8 prompt string for official `https://chatgpt.com/?q=...` URLs.
pub fn url_encode_query(input: &str) -> String {
    url::form_urlencoded::byte_serialize(input.as_bytes())
        .map(|chunk| if chunk == "+" { "%20" } else { chunk })
        .collect()
}

/// Builds a concise, human-friendly single-message prompt for Web Companion sessions (`Gemini Web` / `ChatGPT Web`).
pub fn build_web_companion_prompt(
    action: &crate::actions::AiQuickAction,
    input_text: &str,
) -> String {
    build_web_companion_prompt_localized(action, input_text, true)
}

/// Localized variant of [`build_web_companion_prompt`] (`P1-04`).
pub fn build_web_companion_prompt_localized(
    action: &crate::actions::AiQuickAction,
    input_text: &str,
    is_vi: bool,
) -> String {
    use crate::actions::AiQuickAction;
    if is_vi {
        match action {
            AiQuickAction::RestoreAccentsAndFix => format!(
                "Hãy thêm dấu tiếng Việt chính xác và sửa lỗi chính tả cho đoạn văn sau (chỉ trả về duy nhất kết quả đã sửa, không giải thích thêm):\n\n{input_text}"
            ),
            AiQuickAction::TranslateBilingual => format!(
                "Hãy dịch tự nhiên đoạn văn sau (nếu là tiếng Việt thì dịch sang tiếng Anh, nếu là tiếng Anh thì dịch sang tiếng Việt; chỉ trả về bản dịch):\n\n{input_text}"
            ),
            AiQuickAction::RewriteProfessional => format!(
                "Hãy viết lại đoạn văn sau theo văn phong chuyên nghiệp, lịch sự cho công việc (giữ nguyên ngôn ngữ gốc, chỉ trả về kết quả):\n\n{input_text}"
            ),
            AiQuickAction::RewriteConcise => format!(
                "Hãy viết lại đoạn văn sau ngắn gọn, súc tích hơn nhưng giữ đủ ý chính (chỉ trả về kết quả):\n\n{input_text}"
            ),
            AiQuickAction::Custom { instruction } => {
                if input_text.trim().is_empty() {
                    instruction.trim().to_string()
                } else {
                    format!("{}\n\nVăn bản:\n{}", instruction.trim(), input_text)
                }
            }
        }
    } else {
        match action {
            AiQuickAction::RestoreAccentsAndFix => format!(
                "Restore accurate Vietnamese diacritics and fix spelling/grammar for the following text (return ONLY the corrected text, no commentary):\n\n{input_text}"
            ),
            AiQuickAction::TranslateBilingual => format!(
                "Translate the following text naturally (Vietnamese to English, or English to Vietnamese; return ONLY the translation):\n\n{input_text}"
            ),
            AiQuickAction::RewriteProfessional => format!(
                "Rewrite the following text in a professional, polite tone for work (keep the original language, return ONLY the rewritten text):\n\n{input_text}"
            ),
            AiQuickAction::RewriteConcise => format!(
                "Make the following text more concise while preserving all key meaning (keep the original language, return ONLY the result):\n\n{input_text}"
            ),
            AiQuickAction::Custom { instruction } => {
                if input_text.trim().is_empty() {
                    instruction.trim().to_string()
                } else {
                    format!("{}\n\nText:\n{}", instruction.trim(), input_text)
                }
            }
        }
    }
}

/// Builds the official Web Companion URL for `chatgpt_web` or `gemini_web`.
/// By default (`P2-10`), `chatgpt_web` opens clean `https://chatgpt.com` without attaching user text
/// to URL query parameters (preventing sensitive text from leaking into browser history & proxy logs).
pub fn build_web_companion_url(provider: &str, prompt: &str) -> String {
    build_web_companion_url_with_options(provider, prompt, false)
}

/// Builds the Web Companion URL with optional opt-in `?q=...` query prefill for `chatgpt_web`.
pub fn build_web_companion_url_with_options(
    provider: &str,
    prompt: &str,
    allow_chatgpt_url_prefill: bool,
) -> String {
    match provider {
        "chatgpt_web" => {
            if !allow_chatgpt_url_prefill || prompt.trim().is_empty() {
                "https://chatgpt.com".to_string()
            } else {
                let encoded = url_encode_query(prompt);
                if encoded.len() <= 3500 {
                    format!("https://chatgpt.com/?q={encoded}")
                } else {
                    "https://chatgpt.com".to_string()
                }
            }
        }
        _ => "https://gemini.google.com/app".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cmd_c_quoting_blocks_metacharacters_and_controls() {
        assert!(format_cmd_c_raw_args(Path::new("gemini.cmd"), &["%PATH%".to_string()]).is_err());
        assert!(format_cmd_c_raw_args(Path::new("gemini.cmd"), &["a\nb".to_string()]).is_err());
        let quoted =
            format_cmd_c_raw_args(Path::new("gemini.cmd"), &["a&calc.exe".to_string()]).unwrap();
        assert_eq!(quoted, r#"/C "gemini.cmd "a&calc.exe"""#);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn test_try_resolve_npm_cmd_shim_single_line_and_colocated_node() {
        let dir = env::temp_dir().join(format!("minkey_shim_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("node_modules").join("demo")).unwrap();
        let fake_node = dir.join("node.exe");
        let fake_js = dir.join("node_modules").join("demo").join("cli.js");
        let shim = dir.join("demo.cmd");
        std::fs::write(&fake_node, b"MZ").unwrap();
        std::fs::write(&fake_js, b"console.log('ok')").unwrap();
        // Single-line npm shim containing two `%dp0%\` tokens on the same line
        std::fs::write(
            &shim,
            r#"@IF EXIST "%dp0%\node.exe" ("%dp0%\node.exe" "%dp0%\node_modules\demo\cli.js" %*)"#,
        )
        .unwrap();

        let (resolved_node, resolved_js) =
            try_resolve_npm_cmd_shim(&shim).expect("must resolve single-line npm shim");
        assert_eq!(resolved_node, fake_node);
        assert_eq!(resolved_js, fake_js);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_url_encode_query_uses_percent20() {
        assert_eq!(
            url_encode_query("xin chào 100%"),
            "xin%20ch%C3%A0o%20100%25"
        );
    }
}
