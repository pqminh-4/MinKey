use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

use minkey_platform_win::PlatformEvent;

use crate::{AppManagedState, lock_store, prepare_for_installer_exit};

pub const GITHUB_RELEASES_URL: &str = "https://github.com/pqminh-4/MinKey/releases/latest";

/// Public serializable metadata about an available update.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub release_notes: String,
    pub published_at: Option<String>,
    pub download_url: String,
    pub releases_page_url: String,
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
}

/// Checks GitHub Releases (`latest.json`) via official Tauri v2 Ed25519 updater.
/// - When `manual == false` (background scheduler): respects `skipped_update_version` and only
///   fires the Windows System Tray Balloon once per version.
/// - When `manual == true` (user clicked "Kiểm tra cập nhật ngay"): bypasses `skipped_update_version`.
pub async fn check_for_update_core(
    app: &AppHandle,
    manual: bool,
) -> Result<Option<UpdateInfo>, String> {
    let updater = app
        .updater()
        .map_err(|e| format!("Không thể khởi tạo dịch vụ cập nhật Tauri: {e}"))?;

    let found = updater
        .check()
        .await
        .map_err(|e| format_updater_error(&e.to_string()))?;

    let Some(managed) = app.try_state::<AppManagedState>() else {
        return Ok(None);
    };

    let Some(update) = found else {
        managed.updater.clear_pending();
        return Ok(None);
    };

    let latest_ver = normalize_version_tag(&update.version);
    let skipped = lock_store(&managed).skipped_update_version.clone();
    if !should_notify_update(&latest_ver, skipped.as_deref(), manual) {
        return Ok(None);
    }

    let release_notes = update
        .body
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Cải thiện hiệu năng, độ ổn định và trải nghiệm gõ tiếng Việt.".to_string());

    let info = UpdateInfo {
        current_version: normalize_version_tag(&update.current_version),
        latest_version: latest_ver.clone(),
        release_notes: release_notes.clone(),
        published_at: update.date.map(|d| d.to_string()),
        download_url: update.download_url.to_string(),
        releases_page_url: GITHUB_RELEASES_URL.to_string(),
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

    // Trigger native Windows System Tray Balloon notification once per newly detected version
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

    if should_balloon && !manual {
        let summary = extract_short_summary(&release_notes);
        managed
            .shared
            .emit(PlatformEvent::UpdateAvailableNotification {
                version: latest_ver,
                summary,
            });
    }

    Ok(Some(info))
}

/// Downloads the signed installer, streams progress to the UI, verifies its Ed25519 signature,
/// cleanly shuts down MinKey's keyboard hook/tray/mutex, and hands off to the passive Windows installer.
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

    // Grab pending Update (or re-check on the fly if needed)
    let update_opt = managed
        .updater
        .pending_update
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .take();

    let update = match update_opt {
        Some(u) => u,
        None => {
            let recheck = app
                .updater()
                .map_err(|e| {
                    managed.updater.installing.store(false, Ordering::SeqCst);
                    format!("Không thể khởi tạo updater: {e}")
                })?
                .check()
                .await
                .map_err(|e| {
                    managed.updater.installing.store(false, Ordering::SeqCst);
                    format_updater_error(&e.to_string())
                })?;

            match recheck {
                Some(u) => u,
                None => {
                    managed.updater.installing.store(false, Ordering::SeqCst);
                    return Err("Không có bản cập nhật mới nào để cài đặt.".to_string());
                }
            }
        }
    };

    let _ = app.emit(
        "minkey://update-progress",
        UpdateProgressEvent {
            stage: "downloading".to_string(),
            downloaded_bytes: 0,
            total_bytes: None,
            percent: 0.0,
            message: Some("Đang kết nối máy chủ GitHub Releases...".to_string()),
        },
    );

    let app_for_chunk = app.clone();
    let app_for_finish = app.clone();
    let mut downloaded: u64 = 0;
    let mut last_emit = Instant::now() - Duration::from_secs(1);

    let result = update
        .download_and_install(
            move |chunk_len, content_len| {
                downloaded = downloaded.saturating_add(chunk_len as u64);
                let pct = content_len
                    .filter(|&t| t > 0)
                    .map(|t| ((downloaded as f64 / t as f64) * 100.0).clamp(0.0, 99.5) as f32)
                    .unwrap_or(0.0);

                if last_emit.elapsed() >= Duration::from_millis(85)
                    || content_len.is_some_and(|t| downloaded >= t)
                {
                    last_emit = Instant::now();
                    let _ = app_for_chunk.emit(
                        "minkey://update-progress",
                        UpdateProgressEvent {
                            stage: "downloading".to_string(),
                            downloaded_bytes: downloaded,
                            total_bytes: content_len,
                            percent: pct,
                            message: None,
                        },
                    );
                }
            },
            move || {
                let _ = app_for_finish.emit(
                    "minkey://update-progress",
                    UpdateProgressEvent {
                        stage: "installing".to_string(),
                        downloaded_bytes: downloaded,
                        total_bytes: Some(downloaded),
                        percent: 100.0,
                        message: Some(
                            "Chữ ký Ed25519 hợp lệ! Đang đóng nhân bắt phím và chạy bộ cài đặt..."
                                .to_string(),
                        ),
                    },
                );
                // Crucial for Windows IME: cleanly unhook WH_KEYBOARD_LL, stop HUD & Tray,
                // and drop SingleInstanceGuard BEFORE the NSIS/MSI installer overwrites minkey-app.exe!
                prepare_for_installer_exit(&app_for_finish);
            },
        )
        .await;

    match result {
        Ok(()) => {
            app.exit(0);
            Ok(())
        }
        Err(e) => {
            managed.updater.installing.store(false, Ordering::SeqCst);
            let msg = format_updater_error(&e.to_string());
            let _ = app.emit(
                "minkey://update-progress",
                UpdateProgressEvent {
                    stage: "error".to_string(),
                    downloaded_bytes: 0,
                    total_bytes: None,
                    percent: 0.0,
                    message: Some(msg.clone()),
                },
            );
            Err(msg)
        }
    }
}

/// Spawns a quiet background scheduler that checks for updates 10 seconds after launch
/// and periodically every 12 hours (even while MinKey is hidden in System Tray / Eco RAM!).
pub fn spawn_background_update_scheduler(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        // Initial delay keeps Windows boot fast and waits for network connectivity to settle.
        tokio::time::sleep(Duration::from_secs(10)).await;

        loop {
            let enabled = app
                .try_state::<AppManagedState>()
                .map(|s| lock_store(&s).auto_check_updates)
                .unwrap_or(true);

            if enabled {
                let _ = check_for_update_core(&app, false).await;
            }

            tokio::time::sleep(Duration::from_secs(12 * 60 * 60)).await;
        }
    });
}

/// Normalizes `"v0.3.0"` -> `"0.3.0"`.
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

/// Extracts a concise single-line summary from Markdown release notes for Windows Tray Balloon.
pub fn extract_short_summary(release_notes: &str) -> String {
    for line in release_notes.lines() {
        let cleaned = line
            .trim()
            .trim_start_matches(['#', '-', '*', '•', ' '])
            .replace("**", "")
            .replace('`', "");
        if cleaned.len() >= 10 {
            let short: String = cleaned.chars().take(120).collect();
            return short;
        }
    }
    "Bản cập nhật mới đã sẵn sàng để tải và cài đặt tự động.".to_string()
}

fn format_updater_error(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("404") || lower.contains("not found") {
        "Chưa tìm thấy gói cập nhật ký số (`latest.json`) trên GitHub Releases.".to_string()
    } else if lower.contains("signature") || lower.contains("pubkey") {
        "Xác thực chữ ký số Ed25519 thất bại — gói tải về không khớp chữ ký chính chủ MinKey."
            .to_string()
    } else if lower.contains("dns") || lower.contains("connect") || lower.contains("timeout") {
        "Không thể kết nối tới GitHub Releases. Vui lòng kiểm tra kết nối mạng và thử lại."
            .to_string()
    } else {
        format!("Lỗi kiểm tra / cài đặt bản cập nhật: {raw}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_version_normalization_and_skip_rules() {
        assert_eq!(normalize_version_tag("v0.3.0"), "0.3.0");
        assert_eq!(normalize_version_tag("  V1.2.4 "), "1.2.4");

        // Auto-check respects skipped version; manual check always notifies!
        assert!(!should_notify_update("0.3.0", Some("v0.3.0"), false));
        assert!(should_notify_update("0.3.1", Some("v0.3.0"), false));
        assert!(should_notify_update("0.3.0", Some("0.3.0"), true));
        assert!(should_notify_update("0.3.0", None, false));
    }

    #[test]
    fn test_extract_short_summary_strips_markdown() {
        let md = "\n## MinKey v0.3.0\n- **Tự động cập nhật** qua `GitHub Releases` siêu mượt\n";
        assert_eq!(extract_short_summary(md), "MinKey v0.3.0");

        let md2 = "\n###\n- **Sửa lỗi** bàn phím và tăng tốc độ phản hồi\n";
        assert_eq!(
            extract_short_summary(md2),
            "Sửa lỗi bàn phím và tăng tốc độ phản hồi"
        );
    }
}
