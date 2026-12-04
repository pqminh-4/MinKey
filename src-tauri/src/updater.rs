use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use minisign_verify::{PublicKey, Signature};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};
use url::Url;

use minkey_platform_win::PlatformEvent;

use crate::{AppManagedState, lock_store, prepare_for_installer_exit, recover_after_failed_install};

pub const GITHUB_RELEASES_URL: &str = "https://github.com/pqminh-4/MinKey/releases/latest";
const GITHUB_DOWNLOAD_BASE: &str = "https://github.com/pqminh-4/MinKey/releases/download";
/// Matches `plugins.updater.pubkey` in `src-tauri/tauri.conf.json` (key ID `69CD2C14C8857172`).
const MINKEY_MINISIGN_PUBKEY_B64: &str =
    "RWRycYXIFCzNabRvM5rfgAVEhECLFn1CK91ZG56ybuUmiaWHWuhlsPsd";
const MAX_UPDATE_PACKAGE_BYTES: u64 = 100 * 1024 * 1024; // 100 MB safety cap
const MAX_SIGNATURE_FILE_BYTES: usize = 16 * 1024;

/// Returns `true` when running as a standalone Portable `.exe` (`bundle_type() == None`)
/// rather than an installed NSIS or WiX MSI bundle.
pub fn is_portable_runtime() -> bool {
    tauri::utils::platform::bundle_type().is_none()
}

/// Public serializable metadata about an available update.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub release_notes: String,
    pub published_at: Option<String>,
    pub download_url: String,
    pub releases_page_url: String,
    #[serde(default)]
    pub is_portable: bool,
}

/// Real-time download/install progress payload emitted on `"minkey://update-progress"`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateProgressEvent {
    /// `"checking"` | `"downloading"` | `"verifying"` | `"installing"` | `"error"`
    pub stage: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: f32,
    pub message: Option<String>,
}

/// Thread-safe holder for any discovered signed Tauri v2 `Update`.
#[derive(Default)]
pub struct UpdaterState {
    pub pending_update: Mutex<Option<Update>>,
    pub pending_info: Mutex<Option<UpdateInfo>>,
    pub last_notified_version: Mutex<Option<String>>,
    pub installing: AtomicBool,
    /// Set when the user clicks the Windows Tray Balloon / Tray Update item so cold-booting
    /// Dashboard (Eco RAM) reliably opens the Update Modal even if the event fired before mount!
    pub pending_open_modal: AtomicBool,
}

impl UpdaterState {
    pub fn current_info(&self) -> Option<UpdateInfo> {
        self.pending_info
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    pub fn clear_pending(&self) {
        *self.pending_update.lock().unwrap_or_else(|p| p.into_inner()) = None;
        *self.pending_info.lock().unwrap_or_else(|p| p.into_inner()) = None;
    }

    pub fn take_open_modal_request(&self) -> bool {
        self.pending_open_modal.swap(false, Ordering::SeqCst)
    }
}

/// Validates that an updater download URL uses `https://` and points strictly to official GitHub release hosts.
pub fn validate_trusted_update_url(raw_url: &str) -> Result<Url, String> {
    let parsed = Url::parse(raw_url)
        .map_err(|e| format!("URL tải bản cập nhật không hợp lệ: {e}"))?;
    if parsed.scheme() != "https" {
        return Err("Chặn tải bản cập nhật qua giao thức không mã hoá (bắt buộc HTTPS).".to_string());
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| "URL tải bản cập nhật thiếu tên miền.".to_string())?
        .to_ascii_lowercase();
    let trusted = host == "github.com"
        || host == "objects.githubusercontent.com"
        || host == "release-assets.githubusercontent.com"
        || host.ends_with(".githubusercontent.com");
    if !trusted {
        return Err(format!(
            "Chặn URL tải bản cập nhật từ máy chủ không tin cậy: '{host}'."
        ));
    }
    Ok(parsed)
}

fn emit_progress(
    app: &AppHandle,
    stage: &str,
    downloaded_bytes: u64,
    total_bytes: Option<u64>,
    percent: f32,
    message: Option<String>,
) {
    let _ = app.emit(
        "minkey://update-progress",
        UpdateProgressEvent {
            stage: stage.to_string(),
            downloaded_bytes,
            total_bytes,
            percent,
            message,
        },
    );
}

fn build_timed_updater(app: &AppHandle) -> Result<tauri_plugin_updater::Updater, String> {
    app.updater_builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| format!("Không thể khởi tạo dịch vụ cập nhật Tauri: {e}"))
}

/// Checks GitHub Releases (`latest.json`) via official Tauri v2 Ed25519 updater (with 20s timeout).
pub async fn check_for_update_core(
    app: &AppHandle,
    manual: bool,
) -> Result<Option<UpdateInfo>, String> {
    let updater = build_timed_updater(app)?;

    let found = updater
        .check()
        .await
        .map_err(|e| format_updater_error_typed(&e))?;

    let Some(managed) = app.try_state::<AppManagedState>() else {
        return Ok(None);
    };

    let Some(update) = found else {
        managed.updater.clear_pending();
        managed.shared.emit(PlatformEvent::UpdateNotificationCleared);
        return Ok(None);
    };

    let latest_ver = normalize_version_tag(&update.version);
    let skipped = lock_store(&managed).skipped_update_version.clone();
    if !should_notify_update(&latest_ver, skipped.as_deref(), manual) {
        // Clear any stale older pending info when remote moved to a skipped version
        managed.updater.clear_pending();
        managed.shared.emit(PlatformEvent::UpdateNotificationCleared);
        return Ok(None);
    }

    validate_trusted_update_url(update.download_url.as_str())?;

    let release_notes = update
        .body
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Cải thiện hiệu năng, độ ổn định và trải nghiệm gõ tiếng Việt.".to_string());

    let portable = is_portable_runtime();
    let effective_download_url = if portable {
        format!("{GITHUB_DOWNLOAD_BASE}/v{latest_ver}/MinKey_{latest_ver}_x64_portable.exe")
    } else {
        update.download_url.to_string()
    };

    let info = UpdateInfo {
        current_version: normalize_version_tag(&update.current_version),
        latest_version: latest_ver.clone(),
        release_notes: release_notes.clone(),
        published_at: update.date.map(|d| d.to_string()),
        download_url: effective_download_url,
        releases_page_url: GITHUB_RELEASES_URL.to_string(),
        is_portable: portable,
    };

    *managed
        .updater
        .pending_update
        .lock()
        .unwrap_or_else(|p| p.into_inner()) = Some(update);
    *managed
        .updater
        .pending_info
        .lock()
        .unwrap_or_else(|p| p.into_inner()) = Some(info.clone());

    let _ = app.emit("minkey://update-available", &info);

    let summary = extract_short_summary(&release_notes);
    if manual {
        // Populate the native System Tray menu silently without firing a redundant Balloon Toast
        // (and WITHOUT marking `last_notified_version` so future background checks still work cleanly!)
        managed
            .shared
            .emit(PlatformEvent::UpdateAvailableNotification {
                version: latest_ver,
                summary,
                silent: true,
            });
    } else {
        let should_balloon = {
            let mut last = managed
                .updater
                .last_notified_version
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            if last.as_deref() != Some(latest_ver.as_str()) {
                *last = Some(latest_ver.clone());
                true
            } else {
                false
            }
        };

        if should_balloon {
            managed
                .shared
                .emit(PlatformEvent::UpdateAvailableNotification {
                    version: latest_ver,
                    summary,
                    silent: false,
                });
        }
    }

    Ok(Some(info))
}

/// Downloads the signed installer (or signed Portable `.exe`), verifies its Ed25519 signature FIRST,
/// and ONLY AFTER cryptographic verification succeeds shuts down MinKey's hook/tray/mutex and installs!
pub async fn install_pending_update_core(app: &AppHandle) -> Result<(), String> {
    let Some(managed) = app.try_state::<AppManagedState>() else {
        return Err("Không tìm thấy trạng thái ứng dụng MinKey.".to_string());
    };

    if managed
        .updater
        .installing
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("Đang trong quá trình tải và cài đặt bản cập nhật...".to_string());
    }

    let result = if is_portable_runtime() {
        install_portable_update_inner(app).await
    } else {
        install_bundled_update_inner(app).await
    };

    match result {
        Ok(()) => Ok(()),
        Err(msg) => {
            managed.updater.installing.store(false, Ordering::SeqCst);
            emit_progress(app, "error", 0, None, 0.0, Some(msg.clone()));
            Err(msg)
        }
    }
}

async fn install_bundled_update_inner(app: &AppHandle) -> Result<(), String> {
    let managed = app
        .try_state::<AppManagedState>()
        .ok_or_else(|| "Không tìm thấy trạng thái ứng dụng MinKey.".to_string())?;

    let update_opt = managed
        .updater
        .pending_update
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .take();

    let mut update = match update_opt {
        Some(u) => u,
        None => {
            emit_progress(
                app,
                "checking",
                0,
                None,
                0.0,
                Some("Đang xác nhận lại thông tin bản cập nhật...".to_string()),
            );
            let recheck = build_timed_updater(app)?
                .check()
                .await
                .map_err(|e| format_updater_error_typed(&e))?;
            recheck.ok_or_else(|| "Không có bản cập nhật mới nào để cài đặt.".to_string())?
        }
    };

    validate_trusted_update_url(update.download_url.as_str())?;
    update.timeout = Some(Duration::from_secs(180));

    emit_progress(
        app,
        "downloading",
        0,
        None,
        0.0,
        Some("Đang kết nối máy chủ GitHub Releases...".to_string()),
    );

    let app_for_chunk = app.clone();
    let app_for_verify = app.clone();
    let downloaded = Arc::new(AtomicU64::new(0));
    let dl_chunk = Arc::clone(&downloaded);
    let dl_verify = Arc::clone(&downloaded);
    let size_exceeded = Arc::new(AtomicBool::new(false));
    let exceeded_chunk = Arc::clone(&size_exceeded);
    let mut last_emit = Instant::now() - Duration::from_secs(1);

    // Phase 1: Download & verify Ed25519 signature BEFORE shutting down hook/tray/mutex!
    // `Update::download` runs `on_download_finish` right before `self.verify(&buffer)?` and returns
    // `Ok(bytes)` ONLY when Ed25519 signature + `requireSignedVersion` verification passes!
    let download_res = tokio::time::timeout(
        Duration::from_secs(180),
        update.download(
            move |chunk_len, content_len| {
                let total_dl = dl_chunk.fetch_add(chunk_len as u64, Ordering::Relaxed)
                    + chunk_len as u64;
                if total_dl > MAX_UPDATE_PACKAGE_BYTES {
                    exceeded_chunk.store(true, Ordering::SeqCst);
                }
                let pct = content_len
                    .filter(|&t| t > 0)
                    .map(|t| ((total_dl as f64 / t as f64) * 100.0).clamp(0.0, 99.0) as f32)
                    .unwrap_or(0.0);

                if last_emit.elapsed() >= Duration::from_millis(85)
                    || content_len.is_some_and(|t| total_dl >= t)
                {
                    last_emit = Instant::now();
                    emit_progress(&app_for_chunk, "downloading", total_dl, content_len, pct, None);
                }
            },
            move || {
                let total = dl_verify.load(Ordering::Relaxed);
                emit_progress(
                    &app_for_verify,
                    "verifying",
                    total,
                    Some(total),
                    99.5,
                    Some("Đã tải xong! Đang xác thực chữ ký mật mã Ed25519...".to_string()),
                );
            },
        ),
    )
    .await
    .map_err(|_| "Quá thời gian tải gói cập nhật (180s). Vui lòng thử lại.".to_string())?;

    let bytes = download_res.map_err(|e| format_updater_error_typed(&e))?;

    if size_exceeded.load(Ordering::SeqCst) || (bytes.len() as u64) > MAX_UPDATE_PACKAGE_BYTES {
        return Err("Gói cập nhật vượt quá giới hạn dung lượng an toàn (100 MB).".to_string());
    }

    // Phase 2: Ed25519 signature is VERIFIED! Now safely shut down hook/tray/mutex and run installer.
    let final_len = bytes.len() as u64;
    emit_progress(
        app,
        "installing",
        final_len,
        Some(final_len),
        100.0,
        Some("Chữ ký Ed25519 hợp lệ! Đang đóng nhân bắt phím và chạy bộ cài đặt...".to_string()),
    );
    prepare_for_installer_exit(app);

    if let Err(e) = update.install(&bytes) {
        // Recover hook, tray, and single-instance lock if user cancelled UAC or installer failed!
        recover_after_failed_install(app);
        return Err(format_updater_error_typed(&e));
    }

    Ok(())
}

/// Self-updates a standalone Portable `.exe` directly inside the SAME folder:
/// 1. Downloads `MinKey_<ver>_x64_portable.exe.sig` & `MinKey_<ver>_x64_portable.exe` over HTTPS from GitHub Releases.
/// 2. Verifies the Ed25519 Minisign signature AND signed filename/version BEFORE touching disk or closing MinKey!
/// 3. Saves verified binary into the same directory as the running Portable `.exe`.
/// 4. Shuts down hook/tray/mutex, spawns the new Portable `.exe` with `--portable-cleanup-old` & `--portable-old-pid`,
///    and exits so the new Portable `.exe` cleanly deletes the old binary and takes over!
async fn install_portable_update_inner(app: &AppHandle) -> Result<(), String> {
    let managed = app
        .try_state::<AppManagedState>()
        .ok_or_else(|| "Không tìm thấy trạng thái ứng dụng MinKey.".to_string())?;

    let info = match managed.updater.current_info() {
        Some(i) => i,
        None => {
            emit_progress(
                app,
                "checking",
                0,
                None,
                0.0,
                Some("Đang kiểm tra phiên bản Portable mới nhất...".to_string()),
            );
            check_for_update_core(app, true)
                .await?
                .ok_or_else(|| "Không có bản cập nhật mới nào để cài đặt.".to_string())?
        }
    };

    let latest_ver = normalize_version_tag(&info.latest_version);
    if latest_ver.is_empty()
        || !latest_ver
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
    {
        return Err("Số phiên bản Portable không hợp lệ.".to_string());
    }

    let current_exe = std::env::current_exe()
        .map_err(|e| format!("Không xác định được đường dẫn file Portable hiện tại: {e}"))?;
    let parent_dir = current_exe
        .parent()
        .ok_or_else(|| "Không xác định được thư mục chứa bản Portable hiện tại.".to_string())?
        .to_path_buf();

    let asset_name = format!("MinKey_{latest_ver}_x64_portable.exe");
    let exe_url = format!("{GITHUB_DOWNLOAD_BASE}/v{latest_ver}/{asset_name}");
    let sig_url = format!("{exe_url}.sig");
    validate_trusted_update_url(&exe_url)?;
    validate_trusted_update_url(&sig_url)?;

    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(180))
        .user_agent(format!("MinKey/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| format!("Không thể khởi tạo HTTP client tải bản Portable: {e}"))?;

    emit_progress(
        app,
        "downloading",
        0,
        None,
        0.0,
        Some(format!("Đang tải chữ ký số Ed25519 cho {asset_name}...")),
    );

    // 1. Download `.sig` signature file first (fail fast if release lacks signed portable!)
    let sig_resp = client
        .get(&sig_url)
        .send()
        .await
        .map_err(|e| format!("Không thể tải chữ ký số bản Portable: {e}"))?;
    if !sig_resp.status().is_success() {
        return Err(format!(
            "Bản phát hành v{latest_ver} chưa có chữ ký số Ed25519 cho bản Portable ({asset_name}.sig, HTTP {}). Vui lòng tải thủ công trên GitHub Releases.",
            sig_resp.status().as_u16()
        ));
    }
    let sig_bytes = sig_resp
        .bytes()
        .await
        .map_err(|e| format!("Lỗi đọc chữ ký số Portable: {e}"))?;
    if sig_bytes.len() > MAX_SIGNATURE_FILE_BYTES {
        return Err("Tệp chữ ký số bản Portable vượt quá kích thước hợp lệ.".to_string());
    }
    let sig_text = String::from_utf8(sig_bytes.to_vec())
        .map_err(|_| "Tệp chữ ký số Portable không phải văn bản UTF-8 hợp lệ.".to_string())?;

    // 2. Stream download `MinKey_<ver>_x64_portable.exe`
    let mut exe_resp = client
        .get(&exe_url)
        .send()
        .await
        .map_err(|e| format!("Không thể tải bản Portable mới: {e}"))?;
    if !exe_resp.status().is_success() {
        return Err(format!(
            "Không tìm thấy tệp {asset_name} trên GitHub Releases (HTTP {}).",
            exe_resp.status().as_u16()
        ));
    }
    let total_bytes = exe_resp.content_length();
    if let Some(t) = total_bytes
        && t > MAX_UPDATE_PACKAGE_BYTES
    {
        return Err("Tệp bản Portable vượt quá giới hạn dung lượng an toàn (100 MB).".to_string());
    }

    let mut buffer = Vec::with_capacity(total_bytes.unwrap_or(14 * 1024 * 1024) as usize);
    let mut last_emit = Instant::now() - Duration::from_secs(1);

    while let Some(chunk) = exe_resp
        .chunk()
        .await
        .map_err(|e| format!("Lỗi kết nối khi đang tải bản Portable: {e}"))?
    {
        if (buffer.len() as u64).saturating_add(chunk.len() as u64) > MAX_UPDATE_PACKAGE_BYTES {
            return Err("Bản Portable tải về vượt quá giới hạn an toàn (100 MB).".to_string());
        }
        buffer.extend_from_slice(&chunk);
        let dl = buffer.len() as u64;
        let pct = total_bytes
            .filter(|&t| t > 0)
            .map(|t| ((dl as f64 / t as f64) * 100.0).clamp(0.0, 99.0) as f32)
            .unwrap_or(0.0);
        if last_emit.elapsed() >= Duration::from_millis(85)
            || total_bytes.is_some_and(|t| dl >= t)
        {
            last_emit = Instant::now();
            emit_progress(app, "downloading", dl, total_bytes, pct, None);
        }
    }

    // 3. Cryptographically verify Ed25519 signature + version BEFORE writing executable or stopping IME!
    let final_len = buffer.len() as u64;
    emit_progress(
        app,
        "verifying",
        final_len,
        Some(final_len),
        99.5,
        Some("Đang xác thực chữ ký mật mã Ed25519 của bản Portable...".to_string()),
    );
    verify_portable_ed25519(&buffer, &sig_text, &latest_ver)?;

    // 4. Write verified Portable binary into the SAME folder atomically
    let target_exe = parent_dir.join(&asset_name);
    let staging_exe = parent_dir.join(format!("{asset_name}.downloading"));
    {
        let mut f = File::create(&staging_exe).map_err(|e| {
            format!("Không thể ghi bản Portable mới vào thư mục hiện tại ({}): {e}", parent_dir.display())
        })?;
        f.write_all(&buffer)
            .map_err(|e| format!("Lỗi ghi dữ liệu bản Portable mới: {e}"))?;
        f.sync_all()
            .map_err(|e| format!("Lỗi đồng bộ tệp bản Portable mới xuống đĩa: {e}"))?;
    }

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
            // Roll back rename of running exe!
            let _ = fs::rename(&renamed_old, &current_exe);
            let _ = fs::remove_file(&staging_exe);
            return Err(format!("Không thể đặt tên bản Portable mới: {e}"));
        }
        renamed_old
    } else {
        let _ = fs::remove_file(&target_exe);
        if let Err(e) = fs::rename(&staging_exe, &target_exe) {
            let _ = fs::remove_file(&staging_exe);
            return Err(format!("Không thể lưu bản Portable mới ({asset_name}): {e}"));
        }
        current_exe.clone()
    };

    emit_progress(
        app,
        "installing",
        final_len,
        Some(final_len),
        100.0,
        Some(format!(
            "Chữ ký Ed25519 hợp lệ! Đang mở {asset_name} và dọn bản cũ..."
        )),
    );

    // 5. Shut down hook/tray/mutex cleanly BEFORE spawning the new Portable executable
    prepare_for_installer_exit(app);

    let my_pid = std::process::id().to_string();
    let spawn_res = std::process::Command::new(&target_exe)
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
        recover_after_failed_install(app);
        return Err(format!("Không thể khởi chạy bản Portable mới: {e}"));
    }

    app.exit(0);
    Ok(())
}

/// Decodes a Base64 string (standard alphabet, ignoring ASCII whitespace) without external dependencies.
fn base64_decode_to_utf8(input: &str) -> Option<String> {
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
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

/// Verifies a Portable `.exe` binary against its Minisign Ed25519 `.sig` file (either Base64-wrapped
/// as generated by `tauri signer sign` or raw 4-line minisign format) and verifies the signed
/// trusted comment binds to the expected version/filename (preventing downgrade/swap attacks!).
pub fn verify_portable_ed25519(
    exe_bytes: &[u8],
    sig_content: &str,
    expected_version: &str,
) -> Result<(), String> {
    let pubkey = PublicKey::from_base64(MINKEY_MINISIGN_PUBKEY_B64)
        .map_err(|_| "Khóa công khai Ed25519 nội bộ không hợp lệ.".to_string())?;

    let trimmed = sig_content.trim();
    let decoded_sig_text = if trimmed.starts_with("untrusted comment:") {
        trimmed.to_string()
    } else {
        base64_decode_to_utf8(trimmed).ok_or_else(|| {
            "Xác thực chữ ký số Ed25519 thất bại — định dạng tệp chữ ký Portable không hợp lệ."
                .to_string()
        })?
    };

    let signature = Signature::decode(&decoded_sig_text).map_err(|_| {
        "Xác thực chữ ký số Ed25519 thất bại — không thể giải mã chữ ký Portable.".to_string()
    })?;

    pubkey.verify(exe_bytes, &signature, true).map_err(|_| {
        "Xác thực chữ ký số Ed25519 thất bại — tệp Portable tải về không khớp chữ ký chính chủ MinKey!"
            .to_string()
    })?;

    // After cryptographic verification passes, verify the signed trusted comment binds to the announced version!
    let expected_norm = normalize_version_tag(expected_version);
    let expected_ver_field = format!("version:{expected_norm}");
    let expected_file_field = format!("file:MinKey_{expected_norm}_x64_portable.exe");
    let comment = signature.trusted_comment();
    let version_bound = comment.split('\t').any(|field| {
        field == expected_ver_field || field.eq_ignore_ascii_case(&expected_file_field)
    });
    if !version_bound {
        return Err(format!(
            "Chữ ký Ed25519 hợp lệ nhưng không khớp phiên bản Portable v{expected_norm} (chống hạ cấp)."
        ));
    }

    Ok(())
}

fn paths_equal_case_insensitive(a: &Path, b: &Path) -> bool {
    a.to_string_lossy()
        .eq_ignore_ascii_case(&b.to_string_lossy())
}

/// Safely cleans up an old Portable `.exe` left behind by a self-update after waiting for `old_pid` to exit.
/// Strict safety check: ONLY deletes a file in the exact same directory as `current_exe()`, differing from
/// `current_exe()`, whose filename starts with `minkey` and ends with `.exe` or `.exe.old`!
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
    if !fname_lower.starts_with("minkey")
        || !(fname_lower.ends_with(".exe") || fname_lower.ends_with(".exe.old"))
    {
        return;
    }

    // Give the old process up to 5 seconds to release its executable file lock
    let _ = old_pid;
    for _ in 0..25 {
        if !old_path.exists() {
            break;
        }
        if fs::remove_file(&old_path).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }

    // Also migrate HKCU\...\Run\MinKey if the old Portable had standard Registry auto-start enabled!
    let _ = minkey_platform_win::migrate_run_registry_if_pointing_to(&old_path);
}

/// Spawns a quiet background scheduler that checks for updates 10 seconds after launch
/// and periodically every 12 hours (even while MinKey is hidden in System Tray / Eco RAM!).
pub fn spawn_background_update_scheduler(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(10)).await;

        loop {
            let enabled = app
                .try_state::<AppManagedState>()
                .map(|s| lock_store(&s).auto_check_updates)
                .unwrap_or(true);

            if enabled {
                let _ = tokio::time::timeout(
                    Duration::from_secs(30),
                    check_for_update_core(&app, false),
                )
                .await;
            }

            tokio::time::sleep(Duration::from_secs(12 * 60 * 60)).await;
        }
    });
}

/// Normalizes `"v0.3.1"` -> `"0.3.1"`.
pub fn normalize_version_tag(raw: &str) -> String {
    raw.trim().trim_start_matches(['v', 'V']).to_string()
}

/// Determines whether a newly found version should be presented to the user.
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

/// Extracts a concise single-line summary from Markdown release notes for Windows Tray Balloon,
/// preferring real changelog bullet items over `#` headings so the toast never repeats the title!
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

fn format_updater_error_typed(err: &tauri_plugin_updater::Error) -> String {
    use tauri_plugin_updater::Error;
    match err {
        Error::EmptyEndpoints | Error::ReleaseNotFound => {
            "Chưa tìm thấy gói cập nhật ký số (`latest.json`) trên GitHub Releases.".to_string()
        }
        Error::Minisign(_) | Error::Base64(_) | Error::SignedVersionMismatch { .. } => {
            "Xác thực chữ ký số Ed25519 thất bại — gói tải về không khớp chữ ký hoặc phiên bản chính chủ MinKey."
                .to_string()
        }
        Error::Reqwest(_) | Error::Network(_) => {
            "Không thể kết nối tới GitHub Releases. Vui lòng kiểm tra kết nối mạng và thử lại."
                .to_string()
        }
        other => format!("Lỗi kiểm tra / cài đặt bản cập nhật: {other}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_version_normalization_and_skip_rules() {
        assert_eq!(normalize_version_tag("v0.3.1"), "0.3.1");
        assert_eq!(normalize_version_tag("  V1.2.4 "), "1.2.4");

        assert!(!should_notify_update("0.3.1", Some("v0.3.1"), false));
        assert!(should_notify_update("0.3.2", Some("v0.3.1"), false));
        assert!(should_notify_update("0.3.1", Some("0.3.1"), true));
        assert!(should_notify_update("0.3.1", None, false));
    }

    #[test]
    fn test_extract_short_summary_prefers_changelog_over_headings() {
        let md = "\n## MinKey v0.3.1 (by Quốc Minh)\n- **Tự động cập nhật** qua `GitHub Releases` siêu mượt\n";
        assert_eq!(
            extract_short_summary(md),
            "Tự động cập nhật qua GitHub Releases siêu mượt"
        );

        let md_heading_only = "\n## MinKey v0.3.1 Bản vá bảo mật\n";
        assert_eq!(
            extract_short_summary(md_heading_only),
            "MinKey v0.3.1 Bản vá bảo mật"
        );
    }

    #[test]
    fn test_trusted_update_url_and_portable_sig_rejection() {
        assert!(
            validate_trusted_update_url(
                "https://github.com/pqminh-4/MinKey/releases/download/v0.3.1/MinKey_0.3.1_x64-setup.exe"
            )
            .is_ok()
        );
        assert!(
            validate_trusted_update_url(
                "https://objects.githubusercontent.com/github-production-release-asset/foo"
            )
            .is_ok()
        );
        assert!(validate_trusted_update_url("http://github.com/evil.exe").is_err());
        assert!(validate_trusted_update_url("https://evil.example/minkey.exe").is_err());
        assert!(validate_trusted_update_url("http://127.0.0.1:8080/ssrf").is_err());

        // Tampered / invalid signature MUST fail verification
        assert!(verify_portable_ed25519(b"fake-exe", "not-a-valid-sig", "0.3.1").is_err());
    }
}
