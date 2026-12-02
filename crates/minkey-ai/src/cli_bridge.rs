use std::env;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use crate::provider::{AiError, AiExecutionResult, sanitize_model_output};

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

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
        vec![
            format!("{name}.exe"),
            format!("{name}.cmd"),
            format!("{name}.bat"),
            name.to_string(),
        ]
    } else {
        vec![name.to_string()]
    };

    if let Some(path_var) = env::var_os("PATH") {
        for dir in env::split_paths(&path_var) {
            for cand in &candidates {
                let p = dir.join(cand);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }

    // Check Antigravity CLI default install location (`%USERPROFILE%\.gemini\bin`)
    if let Some(home) = env::var_os("USERPROFILE").or_else(|| env::var_os("HOME")) {
        let gemini_bin = PathBuf::from(&home).join(".gemini").join("bin");
        for cand in &candidates {
            let p = gemini_bin.join(cand);
            if p.is_file() {
                return Some(p);
            }
        }
    }

    // Check standard Windows global npm / pnpm shim folders
    if let Some(appdata) = env::var_os("APPDATA") {
        let npm_dir = PathBuf::from(&appdata).join("npm");
        for cand in &candidates {
            let p = npm_dir.join(cand);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    if let Some(local) = env::var_os("LOCALAPPDATA") {
        let pnpm_dir = PathBuf::from(&local).join("pnpm");
        for cand in &candidates {
            let p = pnpm_dir.join(cand);
            if p.is_file() {
                return Some(p);
            }
        }
    }

    None
}

/// Opens a visible PowerShell window guiding the user through official Google / ChatGPT browser OAuth login.
pub fn launch_cli_login_terminal(cli_provider: &str) -> Result<(), String> {
    let script = match cli_provider {
        "gemini_cli" => match find_google_cli() {
            Some((GoogleCliKind::Antigravity, _)) => {
                "Write-Host 'MinKey da phat hien Google Antigravity CLI (agy)!' -ForegroundColor Cyan; Write-Host 'Neu chua dang nhap, hay lam theo huong dan tren man hinh hoac go /quit de thoat.' -ForegroundColor Gray; agy"
            }
            Some((GoogleCliKind::LegacyGemini, _)) => {
                "Write-Host 'Luu y: Google da chuyen tai khoan ca nhan sang Antigravity CLI (https://antigravity.google).' -ForegroundColor Yellow; Start-Process 'https://antigravity.google'; Write-Host 'Hoac ban van co the dang nhap gemini CLI (Workspace/API) ben duoi:' -ForegroundColor Cyan; gemini"
            }
            None => {
                "Write-Host 'Dang mo trang chinh chu Google Antigravity (https://antigravity.google) de cai dat agy CLI...' -ForegroundColor Cyan; Start-Process 'https://antigravity.google'; Write-Host 'Sau khi cai xong Antigravity, bam nut Lam moi trong MinKey de tu dong nhan dien agy.exe!' -ForegroundColor Green"
            }
        },
        "codex_cli" => {
            if find_cli_binary("codex").is_some() {
                "Write-Host 'Dang mo OpenAI Codex CLI de dang nhap tai khoan ChatGPT...' -ForegroundColor Cyan; codex login"
            } else {
                "Write-Host 'Dang cai dat OpenAI Codex CLI chinh chu (@openai/codex)...' -ForegroundColor Cyan; npm install -g @openai/codex; if ($LASTEXITCODE -eq 0) { codex login }"
            }
        }
        _ => return Err("Provider CLI không hợp lệ.".to_string()),
    };

    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("powershell.exe")
            .args(["-NoExit", "-Command", script])
            .spawn()
            .map_err(|e| format!("Không thể mở PowerShell đăng nhập: {e}"))?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = script;
        Err("Chỉ hỗ trợ mở terminal đăng nhập tự động trên Windows.".to_string())
    }
}

/// Runs Google's official Antigravity CLI (`agy`) — or falls back to `gemini` CLI — headlessly
/// using the user's logged-in Google account (zero API key required).
pub async fn run_gemini_cli(
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
) -> Result<AiExecutionResult, AiError> {
    let (kind, bin) = find_google_cli().ok_or_else(|| {
        AiError::Network(
            "Chưa cài Google Antigravity CLI (`agy`). Hãy bấm nút 'Cài đặt & Đăng nhập Google CLI' trong mục AI Inline Assistant hoặc dùng Gemini Web.".to_string(),
        )
    })?;

    let started = Instant::now();
    let combined = format!("{system_prompt}\n\n{user_prompt}");

    match kind {
        GoogleCliKind::Antigravity => {
            let mut cmd = build_hidden_cli_command(&bin);
            cmd.current_dir(env::temp_dir())
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .args([
                    "--output-format",
                    "text",
                    "--disable-slash-commands",
                    "--effort",
                    "low",
                ]);
            if !model.trim().is_empty() && model.trim() != "default" {
                cmd.args(["--model", model.trim()]);
            }
            cmd.args(["-p", &combined]);

            let output = tokio::time::timeout(Duration::from_secs(75), cmd.output())
                .await
                .map_err(|_| {
                    AiError::Network("Google Antigravity CLI (agy) hết thời gian chờ (75s).".to_string())
                })?
                .map_err(|e| AiError::Network(format!("Không thể chạy Antigravity CLI: {e}")))?;

            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
                let detail = if !stderr.is_empty() {
                    stderr
                } else if !stdout.is_empty() {
                    stdout
                } else {
                    "Antigravity CLI trả về lỗi — hãy kiểm tra phiên đăng nhập Google của `agy`.".to_string()
                };
                return Err(AiError::ApiStatus {
                    status: output.status.code().unwrap_or(1) as u16,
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
                model: if model.trim().is_empty() || model.trim() == "default" {
                    "Gemini via Antigravity CLI (Google Login)".to_string()
                } else {
                    model.trim().to_string()
                },
            })
        }
        GoogleCliKind::LegacyGemini => {
            let mut cmd = build_hidden_cli_command(&bin);
            cmd.current_dir(env::temp_dir())
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            if !model.trim().is_empty() && model.trim() != "default" {
                cmd.args(["-m", model.trim()]);
            }
            cmd.args(["-p", ""]);

            let output = run_with_piped_stdin(cmd, &combined, Duration::from_secs(75), "Google Gemini CLI")
                .await?;

            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                if stderr.contains("no longer supported") || stderr.contains("antigravity.google") {
                    return Err(AiError::Network(
                        "Google đã ngừng hỗ trợ đăng nhập tài khoản cá nhân trên `gemini` CLI cũ và chuyển sang Antigravity CLI (`agy` tại https://antigravity.google). Hãy cài Antigravity CLI để MinKey tự nhận diện `agy.exe`, hoặc chuyển sang Gemini Web / Codex CLI.".to_string(),
                    ));
                }
                let detail = if stderr.is_empty() {
                    "Gemini CLI trả về lỗi — hãy kiểm tra phiên đăng nhập Google.".to_string()
                } else {
                    stderr
                };
                return Err(AiError::ApiStatus {
                    status: output.status.code().unwrap_or(1) as u16,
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
                model: if model.trim().is_empty() || model.trim() == "default" {
                    "Gemini CLI (Google Login)".to_string()
                } else {
                    model.trim().to_string()
                },
            })
        }
    }
}

/// Runs OpenAI's official `codex` CLI headlessly (using the user's logged-in ChatGPT Plus/Pro account, zero API key!).
/// Passes the UTF-8 prompt cleanly over stdin (`-`) so multi-line text never breaks Windows `.cmd` argument quoting
/// and stdin EOF is guaranteed immediately (no hang!).
pub async fn run_codex_cli(
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
) -> Result<AiExecutionResult, AiError> {
    let bin = find_cli_binary("codex").ok_or_else(|| {
        AiError::Network(
            "Chưa cài OpenAI Codex CLI (`@openai/codex`). Hãy bấm nút 'Cài đặt & Đăng nhập ChatGPT' trong mục AI Inline Assistant.".to_string(),
        )
    })?;

    let started = Instant::now();
    let combined = format!("{system_prompt}\n\n{user_prompt}");

    // Write clean assistant output to a unique temp file via `-o` so stdout progress logs never pollute result!
    let out_file = env::temp_dir().join(format!(
        "minkey_codex_{}.txt",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));

    let mut cmd = build_hidden_cli_command(&bin);
    cmd.current_dir(env::temp_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .arg("exec")
        .arg("--skip-git-repo-check")
        .args(["--sandbox", "read-only"])
        .args(["-c", "model_reasoning_effort=\"low\""]);

    if !model.trim().is_empty() && model.trim() != "default" {
        cmd.args(["-m", model.trim()]);
    }
    cmd.arg("-o");
    cmd.arg(&out_file);
    cmd.arg("-");

    let output = run_with_piped_stdin(cmd, &combined, Duration::from_secs(75), "OpenAI Codex CLI").await?;

    let file_text = tokio::fs::read_to_string(&out_file).await.ok();
    let _ = tokio::fs::remove_file(&out_file).await;

    if !output.status.success() && file_text.as_deref().unwrap_or("").trim().is_empty() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let detail = if stderr.is_empty() {
            "Codex CLI trả về lỗi — hãy kiểm tra bạn đã đăng nhập ChatGPT bằng lệnh `codex login` chưa."
                .to_string()
        } else {
            stderr
        };
        return Err(AiError::ApiStatus {
            status: output.status.code().unwrap_or(1) as u16,
            detail,
        });
    }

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
        model: if model.trim().is_empty() || model.trim() == "default" {
            "Codex CLI (ChatGPT Login)".to_string()
        } else {
            model.trim().to_string()
        },
    })
}

async fn run_with_piped_stdin(
    mut cmd: Command,
    stdin_payload: &str,
    timeout: Duration,
    label: &str,
) -> Result<std::process::Output, AiError> {
    let mut child = cmd
        .spawn()
        .map_err(|e| AiError::Network(format!("Không thể khởi chạy {label}: {e}")))?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(stdin_payload.as_bytes()).await;
        let _ = stdin.shutdown().await;
    }

    tokio::time::timeout(timeout, child.wait_with_output())
        .await
        .map_err(|_| AiError::Network(format!("{label} hết thời gian chờ ({}s).", timeout.as_secs())))?
        .map_err(|e| AiError::Network(format!("Lỗi đọc kết quả từ {label}: {e}")))
}

fn build_hidden_cli_command(bin: &PathBuf) -> Command {
    #[cfg(target_os = "windows")]
    {
        let ext = bin
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let mut cmd = if ext == "cmd" || ext == "bat" {
            let mut c = Command::new("cmd.exe");
            c.args(["/C", &bin.display().to_string()]);
            c
        } else {
            Command::new(bin)
        };
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd
    }
    #[cfg(not(target_os = "windows"))]
    {
        Command::new(bin)
    }
}

/// Percent-encodes a UTF-8 prompt string for official `https://chatgpt.com/?q=...` URLs.
pub fn url_encode_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for &b in input.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push_str("%20"),
            other => {
                out.push('%');
                out.push(hex_nibble(other >> 4));
                out.push(hex_nibble(other & 0x0F));
            }
        }
    }
    out
}

const fn hex_nibble(n: u8) -> char {
    match n {
        0..=9 => (b'0' + n) as char,
        10..=15 => (b'A' + (n - 10)) as char,
        _ => '0',
    }
}

/// Builds a concise, human-friendly single-message prompt for Web Companion sessions (`Gemini Web` / `ChatGPT Web`).
pub fn build_web_companion_prompt(
    action: &crate::actions::AiQuickAction,
    input_text: &str,
) -> String {
    use crate::actions::AiQuickAction;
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
}

/// Builds the official Web Companion URL for `chatgpt_web` (with `?q=...` auto-prompt) or `gemini_web`.
pub fn build_web_companion_url(provider: &str, prompt: &str) -> String {
    match provider {
        "chatgpt_web" => {
            if prompt.trim().is_empty() {
                "https://chatgpt.com".to_string()
            } else {
                // Keep URL safely under ~3800 chars; full prompt is ALWAYS copied to Clipboard too!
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
