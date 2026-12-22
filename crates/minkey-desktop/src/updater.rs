use std::collections::HashMap;
use std::fmt;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use minisign_verify::{PublicKey, Signature};
use minkey_ai::CancelToken;
use semver::Version;
use serde::{Deserialize, Serialize};
use url::Url;

pub const GITHUB_RELEASES_URL: &str = "https://github.com/pqminh-4/MinKey/releases/latest";
const LATEST_JSON_URL: &str =
    "https://github.com/pqminh-4/MinKey/releases/latest/download/latest.json";
const GITHUB_DOWNLOAD_BASE: &str = "https://github.com/pqminh-4/MinKey/releases/download";
/// Public Ed25519 signing key matching GitHub Release signatures (key ID `69CD2C14C8857172`).
const MINKEY_MINISIGN_PUBKEY_B64: &str = "RWRycYXIFCzNabRvM5rfgAVEhECLFn1CK91ZG56ybuUmiaWHWuhlsPsd";
const MAX_UPDATE_PACKAGE_BYTES: u64 = 100 * 1024 * 1024;
const MAX_SIGNATURE_FILE_BYTES: usize = 16 * 1024;
const UPDATE_CHUNK_IDLE_TIMEOUT: Duration = Duration::from_secs(30);

/// Detects standalone Portable `.exe` runtime vs installed (`uninstall.exe` beside binary).
pub fn is_portable_runtime() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return true;
    };
    let Some(dir) = exe.parent() else {
        return true;
    };
    !dir.join("uninstall.exe").exists() && !minkey_platform_win::is_exe_in_admin_protected_dir(&exe)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub release_notes: String,
    pub published_at: Option<String>,
    pub download_url: String,
    pub signature: Option<String>,
    pub releases_page_url: String,
    pub is_portable: bool,
}

#[derive(Debug, Clone)]
pub struct UpdateProgress {
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: f32,
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateError {
    Cancelled,
    Message(String),
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UpdateError::Cancelled => f.write_str("Đã huỷ tải bản cập nhật."),
            UpdateError::Message(m) => f.write_str(m),
        }
    }
}

#[derive(Debug, Deserialize)]
struct LatestManifest {
    version: String,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    pub_date: Option<String>,
    #[serde(default)]
    platforms: HashMap<String, ManifestPlatform>,
}

#[derive(Debug, Deserialize)]
struct ManifestPlatform {
    url: String,
    #[serde(default)]
    signature: Option<String>,
}

pub fn validate_trusted_update_url(raw_url: &str) -> Result<Url, String> {
    let parsed =
        Url::parse(raw_url).map_err(|e| format!("URL tải bản cập nhật không hợp lệ: {e}"))?;
    if parsed.scheme() != "https" {
        return Err(
            "Chặn tải bản cập nhật qua giao thức không mã hoá (bắt buộc HTTPS).".to_string(),
        );
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| "URL tải bản cập nhật thiếu tên miền.".to_string())?
        .to_ascii_lowercase();
    if parsed.path().contains('\\') {
        return Err("Chặn URL tải bản cập nhật chứa ký tự đường dẫn không hợp lệ.".to_string());
    }
    let trusted = if host == "github.com" {
        parsed
            .path()
            .to_ascii_lowercase()
            .starts_with("/pqminh-4/minkey/releases/")
    } else {
        host == "objects.githubusercontent.com" || host == "release-assets.githubusercontent.com"
    };
    if !trusted {
        return Err(format!(
            "Chặn URL tải bản cập nhật từ máy chủ hoặc kho lưu trữ không tin cậy: '{host}{}'.",
            parsed.path()
        ));
    }
    Ok(parsed)
}

pub fn canonical_asset_filename(version: &str, is_portable: bool) -> String {
    let norm = normalize_version_tag(version);
    if is_portable {
        format!("MinKey_{norm}_x64_portable.exe")
    } else {
        format!("MinKey_{norm}_x64-setup.exe")
    }
}

pub fn normalize_version_tag(raw: &str) -> String {
    raw.trim().trim_start_matches(['v', 'V']).to_string()
}

pub fn should_notify_update(
    latest_version: &str,
    skipped_version: Option<&str>,
    manual: bool,
) -> bool {
    if manual {
        return true;
    }
    let norm_latest = normalize_version_tag(latest_version);
    match skipped_version {
        Some(skip) => !normalize_version_tag(skip).eq_ignore_ascii_case(&norm_latest),
        None => true,
    }
}

pub fn extract_short_summary(release_notes: &str) -> String {
    let mut heading_fallback: Option<String> = None;
    for raw_line in release_notes.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let is_heading = trimmed.starts_with('#');
        let cleaned = trimmed
            .trim_start_matches(['#', '-', '*', '•', ' '])
            .replace("**", "")
            .replace('`', "");
        if cleaned.len() >= 10 {
            let short: String = cleaned.chars().take(120).collect();
            if !is_heading {
                return short;
            }
            if heading_fallback.is_none() {
                heading_fallback = Some(short);
            }
        }
    }
    heading_fallback
        .unwrap_or_else(|| "Bản cập nhật mới đã sẵn sàng để tải và cài đặt tự động.".to_string())
}

fn build_http_client(total_timeout: Option<Duration>) -> Result<reqwest::Client, String> {
    let redirect_policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 6 {
            return attempt.error("Chặn chuỗi chuyển hướng quá dài khi tải bản cập nhật.");
        }
        match validate_trusted_update_url(attempt.url().as_str()) {
            Ok(_) => attempt.follow(),
            Err(err) => attempt.error(err),
        }
    });
    let mut builder = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .redirect(redirect_policy)
        .user_agent(format!("MinKey/{}", env!("CARGO_PKG_VERSION")));
    if let Some(t) = total_timeout {
        builder = builder.timeout(t);
    }
    builder
        .build()
        .map_err(|e| format!("Không thể khởi tạo kết nối HTTPS: {e}"))
}

async fn await_cancellable<T, F>(
    fut: F,
    idle_timeout: Duration,
    cancel: Option<&CancelToken>,
) -> Result<T, UpdateError>
where
    F: std::future::Future<Output = Result<T, String>>,
{
    if let Some(token) = cancel {
        if token.is_cancelled() {
            return Err(UpdateError::Cancelled);
        }
        tokio::select! {
            biased;
            _ = token.cancelled() => Err(UpdateError::Cancelled),
            res = tokio::time::timeout(idle_timeout, fut) => match res {
                Ok(inner) => inner.map_err(UpdateError::Message),
                Err(_) => Err(UpdateError::Message(
                    "Kết nối tải bản cập nhật bị gián đoạn (quá thời gian chờ gói dữ liệu).".to_string(),
                )),
            }
        }
    } else {
        match tokio::time::timeout(idle_timeout, fut).await {
            Ok(inner) => inner.map_err(UpdateError::Message),
            Err(_) => Err(UpdateError::Message(
                "Kết nối tải bản cập nhật bị gián đoạn (quá thời gian chờ gói dữ liệu)."
                    .to_string(),
            )),
        }
    }
}

/// Checks `latest.json` on GitHub Releases and compares semver against the running build.
pub async fn check_for_updates(
    skipped_version: Option<String>,
    manual: bool,
) -> Result<Option<UpdateInfo>, String> {
    let client = build_http_client(Some(Duration::from_secs(20)))?;
    let resp = client.get(LATEST_JSON_URL).send().await.map_err(|_| {
        "Không thể kết nối tới GitHub Releases. Vui lòng kiểm tra kết nối mạng và thử lại."
            .to_string()
    })?;
    if !resp.status().is_success() {
        return Err(format!(
            "Chưa tìm thấy tệp cập nhật `latest.json` trên GitHub Releases (HTTP {}).",
            resp.status().as_u16()
        ));
    }

    let manifest: LatestManifest = resp
        .json()
        .await
        .map_err(|e| format!("Định dạng `latest.json` không hợp lệ: {e}"))?;

    let current_norm = normalize_version_tag(env!("CARGO_PKG_VERSION"));
    let latest_norm = normalize_version_tag(&manifest.version);
    let current_ver = Version::parse(&current_norm)
        .map_err(|e| format!("Phiên bản hiện tại không hợp lệ: {e}"))?;
    let latest_ver = Version::parse(&latest_norm)
        .map_err(|e| format!("Phiên bản phát hành mới không hợp lệ: {e}"))?;

    if latest_ver <= current_ver {
        return Ok(None);
    }

    if !should_notify_update(&latest_norm, skipped_version.as_deref(), manual) {
        return Ok(None);
    }

    let portable = is_portable_runtime();
    let (download_url, signature) = if portable {
        if let Some(port_plat) = manifest.platforms.get("windows-x86_64-portable") {
            validate_trusted_update_url(&port_plat.url)?;
            (port_plat.url.clone(), port_plat.signature.clone())
        } else {
            let asset = canonical_asset_filename(&latest_norm, true);
            let u = format!("{GITHUB_DOWNLOAD_BASE}/v{latest_norm}/{asset}");
            validate_trusted_update_url(&u)?;
            (u, None)
        }
    } else {
        let platform = manifest
            .platforms
            .get("windows-x86_64")
            .or_else(|| manifest.platforms.get("windows-x86_64-nsis"))
            .ok_or_else(|| "Gói phát hành chưa chứa bản cài đặt Windows x64.".to_string())?;
        validate_trusted_update_url(&platform.url)?;
        (platform.url.clone(), platform.signature.clone())
    };

    let release_notes = manifest
        .notes
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            "Cải thiện hiệu năng, giao diện và độ ổn định gõ tiếng Việt.".to_string()
        });

    Ok(Some(UpdateInfo {
        current_version: current_norm,
        latest_version: latest_norm,
        release_notes,
        published_at: manifest.pub_date,
        download_url,
        signature,
        releases_page_url: GITHUB_RELEASES_URL.to_string(),
        is_portable: portable,
    }))
}

/// Downloads directly to a staging temp file, streaming-verifies Ed25519 + version/file binding,
/// supports real `CancelToken` cancellation, and removes partial files on error/cancel.
pub async fn download_and_verify_update<F>(
    info: &UpdateInfo,
    cancel: Option<&CancelToken>,
    mut on_progress: F,
) -> Result<StagedUpdate, UpdateError>
where
    F: FnMut(UpdateProgress),
{
    if cancel.is_some_and(CancelToken::is_cancelled) {
        return Err(UpdateError::Cancelled);
    }

    let latest_ver = normalize_version_tag(&info.latest_version);
    if latest_ver.is_empty()
        || !latest_ver
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
    {
        return Err(UpdateError::Message(
            "Số phiên bản cập nhật không hợp lệ.".to_string(),
        ));
    }

    validate_trusted_update_url(&info.download_url).map_err(UpdateError::Message)?;
    let client = build_http_client(None).map_err(UpdateError::Message)?;

    // 1. Obtain Ed25519 signature (from `latest.json` for installer, or `.sig` asset for portable)
    let sig_text = if let Some(sig) = info.signature.clone().filter(|s| !s.trim().is_empty()) {
        sig
    } else {
        let sig_url = format!("{}.sig", info.download_url);
        validate_trusted_update_url(&sig_url).map_err(UpdateError::Message)?;
        on_progress(UpdateProgress {
            downloaded_bytes: 0,
            total_bytes: None,
            percent: 0.0,
            message: Some("Đang tải chữ ký số mật mã Ed25519...".to_string()),
        });
        let sig_resp = await_cancellable(
            async {
                client
                    .get(&sig_url)
                    .send()
                    .await
                    .map_err(|e| format!("Không thể tải tệp chữ ký số: {e}"))
            },
            UPDATE_CHUNK_IDLE_TIMEOUT,
            cancel,
        )
        .await?;
        if !sig_resp.status().is_success() {
            return Err(UpdateError::Message(format!(
                "Bản phát hành v{latest_ver} chưa có tệp chữ ký số Ed25519 (HTTP {}).",
                sig_resp.status().as_u16()
            )));
        }
        let sig_bytes = await_cancellable(
            async {
                sig_resp
                    .bytes()
                    .await
                    .map_err(|e| format!("Lỗi đọc tệp chữ ký số: {e}"))
            },
            UPDATE_CHUNK_IDLE_TIMEOUT,
            cancel,
        )
        .await?;
        if sig_bytes.len() > MAX_SIGNATURE_FILE_BYTES {
            return Err(UpdateError::Message(
                "Tệp chữ ký số vượt quá kích thước hợp lệ.".to_string(),
            ));
        }
        String::from_utf8(sig_bytes.to_vec()).map_err(|_| {
            UpdateError::Message("Tệp chữ ký số không phải văn bản UTF-8 hợp lệ.".to_string())
        })?
    };

    // Pre-decode signature and verify strict version + canonical filename binding BEFORE downloading!
    let canonical_filename = canonical_asset_filename(&latest_ver, info.is_portable);
    let pubkey = PublicKey::from_base64(MINKEY_MINISIGN_PUBKEY_B64).map_err(|_| {
        UpdateError::Message("Khóa công khai Ed25519 nội bộ không hợp lệ.".to_string())
    })?;
    let signature = decode_minisign_signature(&sig_text).map_err(UpdateError::Message)?;
    verify_trusted_comment_binding(
        signature.trusted_comment(),
        &latest_ver,
        &canonical_filename,
    )
    .map_err(UpdateError::Message)?;

    // 2. Prepare temp staging file on disk so large packages never bloat RAM
    let (staging_path, final_stage) = if info.is_portable {
        let current_exe = std::env::current_exe().map_err(|e| {
            UpdateError::Message(format!("Không xác định được đường dẫn bản Portable: {e}"))
        })?;
        let parent_dir = current_exe
            .parent()
            .ok_or_else(|| {
                UpdateError::Message("Không xác định được thư mục chứa bản Portable.".to_string())
            })?
            .to_path_buf();
        let target_exe = parent_dir.join(&canonical_filename);
        let staging_exe = parent_dir.join(format!("{canonical_filename}.downloading"));
        (
            staging_exe.clone(),
            StagedUpdate::Portable {
                current_exe,
                staging_exe,
                target_exe,
            },
        )
    } else {
        let staging_dir = update_staging_dir();
        fs::create_dir_all(&staging_dir).map_err(|e| {
            UpdateError::Message(format!(
                "Không thể tạo thư mục lưu tạm bản cập nhật ({}): {e}",
                staging_dir.display()
            ))
        })?;
        let installer_path = staging_dir.join(format!(
            "MinKey_{latest_ver}_{}_x64-setup.exe",
            std::process::id()
        ));
        let downloading_path = staging_dir.join(format!(
            "MinKey_{latest_ver}_{}_x64-setup.exe.downloading",
            std::process::id()
        ));
        (downloading_path, StagedUpdate::Installer { installer_path })
    };

    // 3. Stream download directly into staging file + incremental StreamVerifier
    on_progress(UpdateProgress {
        downloaded_bytes: 0,
        total_bytes: None,
        percent: 0.0,
        message: Some("Đang kết nối GitHub Releases...".to_string()),
    });

    let mut resp = await_cancellable(
        async {
            client
                .get(&info.download_url)
                .send()
                .await
                .map_err(|e| format!("Không thể tải gói cập nhật: {e}"))
        },
        UPDATE_CHUNK_IDLE_TIMEOUT,
        cancel,
    )
    .await?;

    if !resp.status().is_success() {
        return Err(UpdateError::Message(format!(
            "Không tìm thấy tệp cập nhật trên GitHub Releases (HTTP {}).",
            resp.status().as_u16()
        )));
    }

    let total_bytes = resp.content_length();
    if let Some(t) = total_bytes
        && t > MAX_UPDATE_PACKAGE_BYTES
    {
        return Err(UpdateError::Message(
            "Gói cập nhật vượt quá giới hạn dung lượng an toàn (100 MB).".to_string(),
        ));
    }

    let mut stream_verifier = match pubkey.verify_stream(&signature) {
        Ok(v) => Some(v),
        Err(minisign_verify::Error::UnsupportedLegacyMode) => None,
        Err(_) => {
            return Err(UpdateError::Message(
                "Xác thực chữ ký số Ed25519 thất bại — khóa ký không khớp chính chủ MinKey!"
                    .to_string(),
            ));
        }
    };

    let mut file = File::create(&staging_path).map_err(|e| {
        UpdateError::Message(format!(
            "Không thể tạo tệp tạm cập nhật ({}): {e}",
            staging_path.display()
        ))
    })?;

    let mut downloaded: u64 = 0;
    let mut last_emit = Instant::now() - Duration::from_secs(1);

    let stream_res: Result<(), UpdateError> = async {
        loop {
            let chunk_opt = await_cancellable(
                async {
                    resp.chunk()
                        .await
                        .map_err(|e| format!("Lỗi kết nối trong khi tải gói cập nhật: {e}"))
                },
                UPDATE_CHUNK_IDLE_TIMEOUT,
                cancel,
            )
            .await?;

            let Some(chunk) = chunk_opt else {
                break;
            };
            if downloaded.saturating_add(chunk.len() as u64) > MAX_UPDATE_PACKAGE_BYTES {
                return Err(UpdateError::Message(
                    "Gói cập nhật tải về vượt quá giới hạn dung lượng an toàn (100 MB)."
                        .to_string(),
                ));
            }
            file.write_all(&chunk)
                .map_err(|e| UpdateError::Message(format!("Lỗi ghi dữ liệu cập nhật: {e}")))?;
            if let Some(ref mut v) = stream_verifier {
                v.update(&chunk);
            }
            downloaded += chunk.len() as u64;

            let pct = total_bytes
                .filter(|&t| t > 0)
                .map(|t| ((downloaded as f64 / t as f64) * 100.0).clamp(0.0, 99.0) as f32)
                .unwrap_or(0.0);
            if last_emit.elapsed() >= Duration::from_millis(80)
                || total_bytes.is_some_and(|t| downloaded >= t)
            {
                last_emit = Instant::now();
                on_progress(UpdateProgress {
                    downloaded_bytes: downloaded,
                    total_bytes,
                    percent: pct,
                    message: None,
                });
            }
        }
        file.sync_all()
            .map_err(|e| UpdateError::Message(format!("Lỗi đồng bộ dữ liệu xuống đĩa: {e}")))?;
        Ok(())
    }
    .await;

    drop(file);
    if let Err(err) = stream_res {
        let _ = fs::remove_file(&staging_path);
        return Err(err);
    }

    if cancel.is_some_and(CancelToken::is_cancelled) {
        let _ = fs::remove_file(&staging_path);
        return Err(UpdateError::Cancelled);
    }

    // 4. Finalize cryptographic Ed25519 verification BEFORE promoting file to executable!
    on_progress(UpdateProgress {
        downloaded_bytes: downloaded,
        total_bytes: Some(downloaded),
        percent: 99.5,
        message: Some("Đang xác thực chữ ký mật mã Ed25519...".to_string()),
    });

    let verify_res = if let Some(mut v) = stream_verifier {
        v.finalize().map_err(|_| {
            "Xác thực chữ ký số Ed25519 thất bại — gói tải về không khớp chữ ký chính chủ MinKey!"
                .to_string()
        })
    } else {
        // Legacy non-prehashed fallback: read back from disk and verify
        let bytes = fs::read(&staging_path)
            .map_err(|e| format!("Không thể đọc lại tệp cập nhật để xác thực: {e}"))
            .map_err(UpdateError::Message);
        match bytes {
            Ok(data) => pubkey.verify(&data, &signature, true).map_err(|_| {
                "Xác thực chữ ký số Ed25519 thất bại — gói tải về không khớp chữ ký chính chủ MinKey!"
                    .to_string()
            }),
            Err(e) => {
                let _ = fs::remove_file(&staging_path);
                return Err(e);
            }
        }
    };

    if let Err(msg) = verify_res {
        let _ = fs::remove_file(&staging_path);
        return Err(UpdateError::Message(msg));
    }

    // 5. Promote verified installer temp file to `.exe` (Portable keeps `.downloading` until swap)
    if let StagedUpdate::Installer { ref installer_path } = final_stage {
        let _ = fs::remove_file(installer_path);
        if let Err(e) = fs::rename(&staging_path, installer_path) {
            let _ = fs::remove_file(&staging_path);
            return Err(UpdateError::Message(format!(
                "Không thể hoàn tất tệp cài đặt cập nhật: {e}"
            )));
        }
    }

    Ok(final_stage)
}

pub enum StagedUpdate {
    Installer {
        installer_path: PathBuf,
    },
    Portable {
        current_exe: PathBuf,
        staging_exe: PathBuf,
        target_exe: PathBuf,
    },
}

fn update_staging_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("MinKey")
        .join("updates")
}

/// Removes stale staged NSIS setup executables and aborted `.downloading` artifacts from `dir`.
pub fn cleanup_stale_update_installers_in(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if name.starts_with("minkey_")
            && (name.ends_with("_x64-setup.exe") || name.ends_with("_x64-setup.exe.downloading"))
        {
            let _ = fs::remove_file(&path);
        }
    }
}

/// Removes stale staged NSIS setup executables from previous update sessions (`BUG-26`).
pub fn cleanup_stale_update_installers() {
    cleanup_stale_update_installers_in(&update_staging_dir());
}

#[cfg(windows)]
fn launch_installer_elevated(installer_path: &Path) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::UI::Shell::{SHELLEXECUTEINFOW, ShellExecuteExW};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::PCWSTR;

    let to_wide = |s: &OsStr| -> Vec<u16> { s.encode_wide().chain(std::iter::once(0)).collect() };
    let verb = to_wide(OsStr::new("runas"));
    let file = to_wide(installer_path.as_os_str());
    let params = to_wide(OsStr::new("/S /UPDATE"));

    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };

    // SAFETY: `info` points to null-terminated wide buffers alive for the duration of the call.
    unsafe { ShellExecuteExW(&mut info) }.map_err(|e| {
        if e.code().0 as u32 == 0x8007_04C7 {
            "Bạn đã hủy yêu cầu cấp quyền Administrator (UAC) để cài bản cập nhật.".to_string()
        } else {
            format!("Không thể khởi chạy bộ cài đặt cập nhật với quyền Administrator: {e}")
        }
    })
}

/// Launches the already-verified staged update (called ONLY AFTER hooks/tray/mutex are shut down).
/// Cleans up orphaned installer files if launch fails or UAC is declined.
pub fn launch_staged_update(staged: StagedUpdate) -> Result<(), String> {
    match staged {
        StagedUpdate::Installer { installer_path } => {
            let launch_res = if minkey_platform_win::is_running_as_admin() {
                std::process::Command::new(&installer_path)
                    .env_remove("ICED_BACKEND")
                    .args(["/S", "/UPDATE"])
                    .spawn()
                    .map(|_| ())
                    .map_err(|e| format!("Không thể chạy bộ cài đặt cập nhật: {e}"))
            } else {
                #[cfg(windows)]
                {
                    launch_installer_elevated(&installer_path)
                }
                #[cfg(not(windows))]
                {
                    std::process::Command::new(&installer_path)
                        .env_remove("ICED_BACKEND")
                        .args(["/S", "/UPDATE"])
                        .spawn()
                        .map(|_| ())
                        .map_err(|e| format!("Không thể chạy bộ cài đặt cập nhật: {e}"))
                }
            };
            if let Err(e) = launch_res {
                let _ = fs::remove_file(&installer_path);
                return Err(e);
            }
            Ok(())
        }
        StagedUpdate::Portable {
            current_exe,
            staging_exe,
            target_exe,
        } => {
            let parent_dir = current_exe
                .parent()
                .ok_or_else(|| "Không xác định được thư mục Portable.".to_string())?;
            let same_path = paths_equal_case_insensitive(&current_exe, &target_exe);
            let old_to_delete: PathBuf = if same_path {
                let renamed_old = parent_dir.join(format!(
                    "{}.old",
                    current_exe
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("MinKey_portable.exe")
                ));
                let _ = fs::remove_file(&renamed_old);
                if let Err(e) = fs::rename(&current_exe, &renamed_old) {
                    let _ = fs::remove_file(&staging_exe);
                    return Err(format!("Không thể chuẩn bị thay thế bản Portable cũ: {e}"));
                }
                if let Err(e) = fs::rename(&staging_exe, &target_exe) {
                    let _ = fs::rename(&renamed_old, &current_exe);
                    let _ = fs::remove_file(&staging_exe);
                    return Err(format!("Không thể lưu bản Portable mới: {e}"));
                }
                renamed_old
            } else {
                let _ = fs::remove_file(&target_exe);
                if let Err(e) = fs::rename(&staging_exe, &target_exe) {
                    let _ = fs::remove_file(&staging_exe);
                    return Err(format!("Không thể lưu bản Portable mới: {e}"));
                }
                current_exe.clone()
            };

            let my_pid = std::process::id().to_string();
            let spawn_res = std::process::Command::new(&target_exe)
                .env_remove("ICED_BACKEND")
                .args([
                    "--relaunch",
                    "--portable-cleanup-old",
                    &old_to_delete.display().to_string(),
                    "--portable-old-pid",
                    &my_pid,
                ])
                .spawn();

            if let Err(e) = spawn_res {
                if same_path {
                    let _ = fs::remove_file(&target_exe);
                    let _ = fs::rename(&old_to_delete, &current_exe);
                } else {
                    let _ = fs::remove_file(&target_exe);
                }
                return Err(format!("Không thể khởi chạy bản Portable mới: {e}"));
            }
            Ok(())
        }
    }
}

fn base64_decode_to_utf8(input: &str) -> Option<String> {
    let clean: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if !clean.len().is_multiple_of(4) {
        return None;
    }
    let val = |b: u8| -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    for chunk in clean.as_chunks::<4>().0 {
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        out.push((a << 2) | (b >> 4));
        if chunk[2] != b'=' {
            let c = val(chunk[2])?;
            out.push((b << 4) | (c >> 2));
            if chunk[3] != b'=' {
                let d = val(chunk[3])?;
                out.push((c << 6) | d);
            }
        }
    }
    String::from_utf8(out).ok()
}

fn decode_minisign_signature(sig_content: &str) -> Result<Signature, String> {
    let trimmed = sig_content.trim();
    let decoded_sig_text = if trimmed.starts_with("untrusted comment:") {
        trimmed.to_string()
    } else {
        base64_decode_to_utf8(trimmed).ok_or_else(|| {
            "Xác thực chữ ký số Ed25519 thất bại — định dạng tệp chữ ký không hợp lệ.".to_string()
        })?
    };

    Signature::decode(&decoded_sig_text)
        .map_err(|_| "Xác thực chữ ký số Ed25519 thất bại — không thể giải mã chữ ký.".to_string())
}

pub fn verify_artifact_ed25519_with_pubkey(
    pubkey_b64: &str,
    exe_bytes: &[u8],
    sig_content: &str,
    expected_version: Option<&str>,
    expected_filename: &str,
) -> Result<(), String> {
    let pubkey = PublicKey::from_base64(pubkey_b64)
        .map_err(|_| "Khóa công khai Ed25519 nội bộ không hợp lệ.".to_string())?;
    let signature = decode_minisign_signature(sig_content)?;

    pubkey.verify(exe_bytes, &signature, true).map_err(|_| {
        "Xác thực chữ ký số Ed25519 thất bại — gói tải về không khớp chữ ký chính chủ MinKey!"
            .to_string()
    })?;

    if let Some(ver) = expected_version {
        let expected_norm = normalize_version_tag(ver);
        if expected_norm.is_empty() || expected_filename.trim().is_empty() {
            return Err(
                "Thiếu thông tin phiên bản hoặc tên tệp chuẩn để đối chiếu chữ ký Ed25519."
                    .to_string(),
            );
        }
        verify_trusted_comment_binding(
            signature.trusted_comment(),
            &expected_norm,
            expected_filename,
        )?;
    }

    Ok(())
}

pub fn verify_artifact_ed25519(
    exe_bytes: &[u8],
    sig_content: &str,
    expected_version: &str,
    expected_filename: &str,
) -> Result<(), String> {
    verify_artifact_ed25519_with_pubkey(
        MINKEY_MINISIGN_PUBKEY_B64,
        exe_bytes,
        sig_content,
        Some(expected_version),
        expected_filename,
    )
}

/// Early CLI self-verification handler used by CI (`release.yml`):
/// `minkey-app.exe --verify-update-sig <artifact-path> <sig-path> <version> <expected-filename>`
pub fn try_handle_verify_update_sig_cli(args: &[String]) -> Option<i32> {
    let idx = args.iter().position(|a| a == "--verify-update-sig")?;
    let (Some(artifact_path), Some(sig_path), Some(expected_ver), Some(expected_name)) = (
        args.get(idx + 1),
        args.get(idx + 2),
        args.get(idx + 3),
        args.get(idx + 4),
    ) else {
        eprintln!(
            "Usage: minkey-app --verify-update-sig <artifact-path> <sig-path> <version> <expected-filename>"
        );
        return Some(2);
    };

    let bytes = match fs::read(artifact_path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("Failed to read artifact '{artifact_path}': {e}");
            return Some(1);
        }
    };
    let sig_content = match fs::read_to_string(sig_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed to read signature '{sig_path}': {e}");
            return Some(1);
        }
    };

    match verify_artifact_ed25519(&bytes, &sig_content, expected_ver, expected_name) {
        Ok(()) => {
            println!("OK: verified Ed25519 signature for {expected_name} (v{expected_ver})");
            Some(0)
        }
        Err(e) => {
            eprintln!("FAILED: {e}");
            Some(1)
        }
    }
}

/// Enforces strict AND binding between trusted comment `version:<ver>` and `file:<canonical_name>` (`BUG-01`).
fn verify_trusted_comment_binding(
    comment: &str,
    expected_norm: &str,
    expected_filename: &str,
) -> Result<(), String> {
    let expected_ver_field = format!("version:{expected_norm}");
    let expected_file_field = format!("file:{expected_filename}");
    let mut has_version = false;
    let mut has_file = false;
    for field in comment.split('\t') {
        if field == expected_ver_field {
            has_version = true;
        }
        if field.eq_ignore_ascii_case(&expected_file_field) {
            has_file = true;
        }
    }
    if !(has_version && has_file) {
        return Err(format!(
            "Chữ ký Ed25519 hợp lệ nhưng không khớp đồng thời phiên bản v{expected_norm} và tệp '{expected_filename}' (chống hạ cấp/hoán đổi)."
        ));
    }
    Ok(())
}

fn paths_equal_case_insensitive(a: &Path, b: &Path) -> bool {
    a.to_string_lossy()
        .eq_ignore_ascii_case(&b.to_string_lossy())
}

#[cfg(windows)]
fn wait_for_old_pid_exit(pid: u32) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };

    // SAFETY: `OpenProcess` with `PROCESS_SYNCHRONIZE` safely waits on process exit up to 5s.
    unsafe {
        if let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            let _ = WaitForSingleObject(handle, 5_000);
            let _ = CloseHandle(handle);
        }
    }
}

pub fn cleanup_old_portable_exe(old_path_str: &str, old_pid: Option<u32>) {
    let old_path = PathBuf::from(old_path_str);
    let Ok(current_exe) = std::env::current_exe() else {
        return;
    };
    let (Some(cur_dir), Some(old_dir)) = (current_exe.parent(), old_path.parent()) else {
        return;
    };
    if !paths_equal_case_insensitive(cur_dir, old_dir)
        || paths_equal_case_insensitive(&current_exe, &old_path)
    {
        return;
    }
    let fname_lower = old_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if fname_lower.is_empty()
        || !(fname_lower.ends_with(".exe") || fname_lower.ends_with(".exe.old"))
    {
        return;
    }

    if let Some(pid) = old_pid
        && pid != std::process::id()
    {
        #[cfg(windows)]
        wait_for_old_pid_exit(pid);
    }

    for _ in 0..25 {
        if !old_path.exists() {
            break;
        }
        if fs::remove_file(&old_path).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }

    let _ = minkey_platform_win::migrate_run_registry_if_pointing_to(&old_path);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_version_normalization_and_skip_rules() {
        assert_eq!(normalize_version_tag("v0.5.0"), "0.5.0");
        assert_eq!(normalize_version_tag("  V1.2.4 "), "1.2.4");

        assert!(!should_notify_update("0.5.0", Some("v0.5.0"), false));
        assert!(should_notify_update("0.5.1", Some("v0.5.0"), false));
        assert!(should_notify_update("0.5.0", Some("0.5.0"), true));
        assert!(should_notify_update("0.5.0", None, false));
    }

    #[test]
    fn test_extract_short_summary_prefers_changelog_over_headings() {
        let md =
            "\n## MinKey v0.5.0 (by Quốc Minh)\n- **Giao diện Native Rust** siêu nhẹ ~12MB RAM\n";
        assert_eq!(
            extract_short_summary(md),
            "Giao diện Native Rust siêu nhẹ ~12MB RAM"
        );
    }

    #[test]
    fn test_trusted_update_url_and_strict_binding() {
        assert!(
            validate_trusted_update_url(
                "https://github.com/pqminh-4/MinKey/releases/download/v0.6.0/MinKey_0.6.0_x64-setup.exe"
            )
            .is_ok()
        );
        assert!(
            validate_trusted_update_url(
                "https://objects.githubusercontent.com/github-production-release-asset/foo"
            )
            .is_ok()
        );
        assert!(
            validate_trusted_update_url(
                "https://release-assets.githubusercontent.com/github-production-release-asset/bar"
            )
            .is_ok()
        );
        assert!(
            validate_trusted_update_url(
                "https://github.com/attacker/MinKey/releases/download/v0.6.0/MinKey_0.6.0_x64-setup.exe"
            )
            .is_err()
        );
        assert!(
            validate_trusted_update_url(
                "https://github.com/pqminh-4/MinKey/releases/../../attacker/evil/releases/x.exe"
            )
            .is_err()
        );
        assert!(
            validate_trusted_update_url(
                "https://raw.githubusercontent.com/attacker/repo/main/evil.exe"
            )
            .is_err()
        );
        assert!(
            validate_trusted_update_url("http://github.com/pqminh-4/MinKey/releases/x.exe")
                .is_err()
        );
        assert!(validate_trusted_update_url("https://evil.example/minkey.exe").is_err());

        assert_eq!(
            canonical_asset_filename("v0.6.0", false),
            "MinKey_0.6.0_x64-setup.exe"
        );
        assert_eq!(
            canonical_asset_filename("v0.6.0", true),
            "MinKey_0.6.0_x64_portable.exe"
        );
        assert!(
            verify_trusted_comment_binding(
                "timestamp:1796988469\tfile:MinKey_0.6.0_x64-setup.exe\tversion:0.6.0",
                "0.6.0",
                "MinKey_0.6.0_x64-setup.exe"
            )
            .is_ok()
        );
        assert!(
            verify_trusted_comment_binding(
                "timestamp:1796988469\tfile:MinKey_0.6.0_x64_portable.exe\tversion:0.6.0",
                "0.6.0",
                "MinKey_0.6.0_x64-setup.exe"
            )
            .is_err()
        );
        assert!(
            verify_trusted_comment_binding(
                "timestamp:1796988469\tfile:MinKey_0.6.0_x64-setup.exe\tversion:0.5.1",
                "0.6.0",
                "MinKey_0.6.0_x64-setup.exe"
            )
            .is_err()
        );
        assert!(
            verify_artifact_ed25519(
                b"fake-exe",
                "not-a-valid-sig",
                "0.6.0",
                "MinKey_0.6.0_x64_portable.exe"
            )
            .is_err()
        );
    }

    #[test]
    fn test_v073_real_ed25519_minisign_verification_and_stream_and_cleanup() {
        // Real Minisign Ed25519 prehashed test vector (validates full cryptographic pipeline)
        const TEST_PK: &str = "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";
        const TEST_PREHASHED_SIG: &str = "untrusted comment: signature from minisign secret key\n\
RUQf6LRCGA9i559r3g7V1qNyJDApGip8MfqcadIgT9CuhV3EMhHoN1mGTkUidF/z7SrlQgXdy8ofjb7bNJJylDOocrCo8KLzZwo=\n\
trusted comment: timestamp:1556193335\tfile:test\n\
y/rUw2y8/hOUYjZU71eHp/Wo1KZ40fGy2VJEDl34XMJM+TX48Ss/17u3IvIfbVR1FkZZSNCisQbuQY+bHwhEBg==";

        // 1. Valid payload + valid prehashed Ed25519 signature passes
        assert!(
            verify_artifact_ed25519_with_pubkey(TEST_PK, b"test", TEST_PREHASHED_SIG, None, "test")
                .is_ok()
        );
        // 2. Single-bit tampered payload MUST fail
        assert!(
            verify_artifact_ed25519_with_pubkey(TEST_PK, b"Test", TEST_PREHASHED_SIG, None, "test")
                .is_err()
        );
        // 3. Valid signature missing `version:<ver>` trusted comment binding MUST fail when enforced
        assert!(
            verify_artifact_ed25519_with_pubkey(
                TEST_PK,
                b"test",
                TEST_PREHASHED_SIG,
                Some("0.7.3"),
                "test"
            )
            .is_err()
        );
        // 4. Streaming verifier matches single-shot verifier
        let pk = PublicKey::from_base64(TEST_PK).unwrap();
        let sig = decode_minisign_signature(TEST_PREHASHED_SIG).unwrap();
        let mut sv = pk.verify_stream(&sig).unwrap();
        sv.update(b"te");
        sv.update(b"st");
        assert!(sv.finalize().is_ok());

        // 5. Stale installer + aborted `.downloading` cleanup
        let dir = std::env::temp_dir().join(format!("minkey_upd_cleanup_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let stale_exe = dir.join("MinKey_0.7.2_1234_x64-setup.exe");
        let stale_dl = dir.join("MinKey_0.7.3_1234_x64-setup.exe.downloading");
        let unrelated = dir.join("keep.txt");
        fs::write(&stale_exe, b"old").unwrap();
        fs::write(&stale_dl, b"partial").unwrap();
        fs::write(&unrelated, b"keep").unwrap();
        cleanup_stale_update_installers_in(&dir);
        assert!(!stale_exe.exists());
        assert!(!stale_dl.exists());
        assert!(unrelated.exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
