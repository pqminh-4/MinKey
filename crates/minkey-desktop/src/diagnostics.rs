use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use minkey_platform_win::{AutoStartStatus, HardwareProfile};

const MAX_LOG_BYTES: u64 = 512 * 1024;
static LOG_LOCK: Mutex<()> = Mutex::new(());

pub fn logs_dir() -> PathBuf {
    let mut base = dirs::data_local_dir().unwrap_or_else(std::env::temp_dir);
    base.push("MinKey");
    base.push("logs");
    let _ = fs::create_dir_all(&base);
    base
}

pub fn log_file_path() -> PathBuf {
    logs_dir().join("minkey.log")
}

/// Appends a timestamped log line into `%LOCALAPPDATA%\MinKey\logs\minkey.log` with automatic 512 KB rotation.
pub fn log_line(level: &str, message: &str) {
    let _guard = LOG_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let path = log_file_path();
    if let Ok(meta) = fs::metadata(&path)
        && meta.len() >= MAX_LOG_BYTES
    {
        let rotated = logs_dir().join("minkey.log.1");
        let _ = fs::remove_file(&rotated);
        let _ = fs::rename(&path, &rotated);
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
        let ts = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        let _ = writeln!(file, "[{ts}] [{level}] {message}");
    }
}

/// Reads the trailing `max_lines` of MinKey's diagnostic log for the in-app Diagnostic Viewer (`FEAT-11`).
pub fn read_recent_logs(max_lines: usize) -> String {
    let Ok(raw) = fs::read_to_string(log_file_path()) else {
        return "Chưa có nhật ký sự kiện nào trong phiên này.".to_string();
    };
    let lines: Vec<&str> = raw.lines().collect();
    let start = lines.len().saturating_sub(max_lines);
    let tail = lines[start..].join("\n");
    if tail.trim().is_empty() {
        "Nhật ký hiện đang trống.".to_string()
    } else {
        tail
    }
}

pub fn clear_logs() {
    let _guard = LOG_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let _ = fs::remove_file(log_file_path());
    let _ = fs::remove_file(logs_dir().join("minkey.log.1"));
}

fn wgpu_booting_marker_in(dir: &Path) -> PathBuf {
    dir.join("wgpu_booting.flag")
}

fn wgpu_fallback_marker_in(dir: &Path) -> PathBuf {
    dir.join("wgpu_fallback.flag")
}

/// Checks whether a previous `wgpu` GPU window boot crashed unexpectedly (leaving `wgpu_booting.flag`
/// behind) and automatically activates persistent `tiny-skia` software fallback (`FEAT-11`).
pub fn check_and_record_gpu_crash_fallback_in(dir: &Path) -> bool {
    let booting = wgpu_booting_marker_in(dir);
    let fallback = wgpu_fallback_marker_in(dir);
    if booting.exists() {
        let _ = fs::remove_file(&booting);
        let _ = fs::write(&fallback, "auto_fallback_after_wgpu_crash");
        return true;
    }
    fallback.exists()
}

pub fn check_and_record_gpu_crash_fallback() -> bool {
    let dir = logs_dir();
    let had_booting = wgpu_booting_marker_in(&dir).exists();
    let active = check_and_record_gpu_crash_fallback_in(&dir);
    if had_booting {
        log_line(
            "WARN",
            "Detected interrupted wgpu GPU window startup on previous run — switching to tiny-skia CPU fallback.",
        );
    }
    active
}

pub fn mark_wgpu_boot_starting_in(dir: &Path) {
    let _ = fs::write(wgpu_booting_marker_in(dir), "booting");
}

pub fn mark_wgpu_boot_starting() {
    mark_wgpu_boot_starting_in(&logs_dir());
}

pub fn mark_wgpu_boot_succeeded_in(dir: &Path) {
    let _ = fs::remove_file(wgpu_booting_marker_in(dir));
}

pub fn mark_wgpu_boot_succeeded() {
    mark_wgpu_boot_succeeded_in(&logs_dir());
}

pub fn clear_gpu_fallback_flag_in(dir: &Path) {
    let _ = fs::remove_file(wgpu_fallback_marker_in(dir));
    let _ = fs::remove_file(wgpu_booting_marker_in(dir));
}

pub fn clear_gpu_fallback_flag() {
    clear_gpu_fallback_flag_in(&logs_dir());
}

/// Installs a global panic hook writing crash details to `minkey.log` and alerting the user on release builds (`BUG-35`).
pub fn install_panic_hook() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_string());
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| info.payload().downcast_ref::<String>().map(String::as_str))
            .unwrap_or("unknown panic payload");
        let msg = format!("PANIC at {loc}: {payload}");
        log_line("FATAL", &msg);
        prev(info);
    }));
}

/// Displays a native Windows error dialog when `iced::daemon` fails fatally in release GUI subsystem (`BUG-35`).
pub fn show_fatal_error_dialog(title: &str, message: &str) {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
        use windows::core::PCWSTR;
        let title_w: Vec<u16> = format!("{title}\0").encode_utf16().collect();
        let msg_w: Vec<u16> = format!("{message}\0").encode_utf16().collect();
        unsafe {
            let _ = MessageBoxW(
                None,
                PCWSTR(msg_w.as_ptr()),
                PCWSTR(title_w.as_ptr()),
                MB_OK | MB_ICONERROR,
            );
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        eprintln!("[{title}] {message}");
    }
}

/// Generates a privacy-safe diagnostic report (zero API keys, zero typed user text) for bug reports (`FEAT-11`).
#[allow(clippy::too_many_arguments)]
pub fn build_diagnostic_report(
    hw: &HardwareProfile,
    is_admin: bool,
    is_portable: bool,
    portable_local_cfg: bool,
    launch_renderer_is_lite: bool,
    autostart: &AutoStartStatus,
    hook_reinstalls: u64,
    stuck_mod_recoveries: u64,
    last_latency_us: u64,
) -> String {
    let ts = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    let logs = read_recent_logs(100);
    format!(
        "=== MinKey Diagnostic Report ===\n\
         Timestamp: {ts}\n\
         Version: v{}\n\
         Runtime: {} | Admin: {} | Portable Local Config: {}\n\
         Renderer: {}\n\
         OS Build: {} (Win11: {}, Mica: {}, RDP: {}, Transparency: {}, Animations: {})\n\
         Hardware: {} MB RAM | {} logical CPUs | Recommended: {}\n\
         Auto-Start: enabled={}, elevated_task={}, minimized={}, access_denied={}, dup_run={}\n\
         Hook Telemetry: reinstalls={}, stuck_mod_recoveries={}, last_latency_us={}\n\
         \n=== Recent Logs (last 100 lines) ===\n\
         {logs}\n",
        env!("CARGO_PKG_VERSION"),
        if is_portable { "Portable" } else { "Installed" },
        is_admin,
        portable_local_cfg,
        if launch_renderer_is_lite {
            "tiny-skia (CPU)"
        } else {
            "wgpu (GPU)"
        },
        hw.os_build,
        hw.is_windows_11,
        hw.supports_mica,
        hw.is_remote_desktop,
        hw.windows_transparency_enabled,
        hw.windows_animations_enabled,
        hw.total_ram_mb,
        hw.logical_cpus,
        hw.recommended_mode,
        autostart.enabled,
        autostart.elevated_task,
        autostart.start_minimized,
        autostart.elevated_task_access_denied,
        autostart.has_duplicate_run_entry,
        hook_reinstalls,
        stuck_mod_recoveries,
        last_latency_us,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_v071_wgpu_boot_and_fallback_flag_lifecycle() {
        let dir = std::env::temp_dir().join(format!(
            "minkey_diag_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::create_dir_all(&dir);

        // 1. Cold start or `--minimized` session (no GPU window ever opened): MUST NOT trigger fallback!
        assert!(!check_and_record_gpu_crash_fallback_in(&dir));
        assert!(!wgpu_fallback_marker_in(&dir).exists());

        // 2. Normal GPU window open (`mark_wgpu_boot_starting` -> `WindowOpened` -> `mark_wgpu_boot_succeeded`):
        mark_wgpu_boot_starting_in(&dir);
        assert!(wgpu_booting_marker_in(&dir).exists());
        mark_wgpu_boot_succeeded_in(&dir);
        assert!(!wgpu_booting_marker_in(&dir).exists());
        assert!(!check_and_record_gpu_crash_fallback_in(&dir));

        // 3. Genuine GPU crash during window open leaves `wgpu_booting.flag` behind -> next launch activates fallback!
        mark_wgpu_boot_starting_in(&dir);
        assert!(check_and_record_gpu_crash_fallback_in(&dir));
        assert!(!wgpu_booting_marker_in(&dir).exists());
        assert!(wgpu_fallback_marker_in(&dir).exists());
        // Persistent across subsequent launches until user explicitly retries GPU
        assert!(check_and_record_gpu_crash_fallback_in(&dir));

        // 4. Clicking "Khởi động lại ngay" / "Thử bật lại GPU" clears BOTH flags -> next launch retries wgpu!
        clear_gpu_fallback_flag_in(&dir);
        assert!(!wgpu_fallback_marker_in(&dir).exists());
        assert!(!wgpu_booting_marker_in(&dir).exists());
        assert!(!check_and_record_gpu_crash_fallback_in(&dir));

        let _ = fs::remove_dir_all(&dir);
    }
}
