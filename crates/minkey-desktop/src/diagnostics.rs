use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
#[cfg(not(debug_assertions))]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use minkey_platform_win::{AutoStartStatus, HardwareProfile};

const MAX_LOG_BYTES: u64 = 512 * 1024;
static LOG_LOCK: Mutex<()> = Mutex::new(());
static LOGS_DIR_CACHE: OnceLock<PathBuf> = OnceLock::new();
static LOG_FILE_CACHE: OnceLock<PathBuf> = OnceLock::new();
#[cfg(not(debug_assertions))]
static PANIC_DIALOG_SHOWN: AtomicBool = AtomicBool::new(false);

pub fn logs_dir() -> PathBuf {
    LOGS_DIR_CACHE
        .get_or_init(|| {
            let mut base = dirs::data_local_dir().unwrap_or_else(std::env::temp_dir);
            base.push("MinKey");
            base.push("logs");
            let _ = fs::create_dir_all(&base);
            base
        })
        .clone()
}

pub fn log_file_path() -> PathBuf {
    LOG_FILE_CACHE
        .get_or_init(|| logs_dir().join("minkey.log"))
        .clone()
}

fn log_line_in(dir: &Path, level: &str, message: &str) {
    let _guard = LOG_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let path = dir.join("minkey.log");
    if let Ok(meta) = fs::metadata(&path)
        && meta.len() >= MAX_LOG_BYTES
    {
        let rotated = dir.join("minkey.log.1");
        let _ = fs::remove_file(&rotated);
        let _ = fs::rename(&path, &rotated);
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
        let ts = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        let _ = writeln!(file, "[{ts}] [{level}] {message}");
    }
}

/// Appends a timestamped log line into `%LOCALAPPDATA%\MinKey\logs\minkey.log` with automatic 512 KB rotation.
pub fn log_line(level: &str, message: &str) {
    log_line_in(&logs_dir(), level, message);
}

fn read_recent_logs_in(dir: &Path, max_lines: usize, is_vi: bool) -> String {
    let _guard = LOG_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let Ok(raw) = fs::read_to_string(dir.join("minkey.log")) else {
        return if is_vi {
            "Chưa có nhật ký sự kiện nào trong phiên này.".to_string()
        } else {
            "No diagnostic log entries recorded yet.".to_string()
        };
    };
    let lines: Vec<&str> = raw.lines().collect();
    let start = lines.len().saturating_sub(max_lines);
    let tail = lines[start..].join("\n");
    if tail.trim().is_empty() {
        if is_vi {
            "Nhật ký hiện đang trống.".to_string()
        } else {
            "Diagnostic log is currently empty.".to_string()
        }
    } else {
        tail
    }
}

/// Reads the trailing `max_lines` of MinKey's diagnostic log under `LOG_LOCK` (safe against rotation).
pub fn read_recent_logs_localized(max_lines: usize, is_vi: bool) -> String {
    read_recent_logs_in(&logs_dir(), max_lines, is_vi)
}

pub fn read_recent_logs(max_lines: usize) -> String {
    read_recent_logs_localized(max_lines, true)
}

pub fn clear_logs() {
    let _guard = LOG_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let dir = logs_dir();
    let _ = fs::remove_file(dir.join("minkey.log"));
    let _ = fs::remove_file(dir.join("minkey.log.1"));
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

/// Installs a global panic hook writing crash details to `minkey.log` and alerting the user once on release builds (`BUG-35`).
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

        #[cfg(not(debug_assertions))]
        if !PANIC_DIALOG_SHOWN.swap(true, Ordering::SeqCst) {
            let body = format!(
                "MinKey gặp sự cố nghiêm trọng và buộc phải đóng.\n\n{msg}\n\nNhật ký lỗi: {}",
                log_file_path().display()
            );
            show_fatal_error_dialog("MinKey — Sự cố không mong muốn", &body);
        }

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

/// Extra runtime diagnostics snapshot included in privacy-safe reports (zero secrets, zero typed text).
pub struct DiagnosticRuntimeContext<'a> {
    pub hw: &'a HardwareProfile,
    pub is_admin: bool,
    pub is_portable: bool,
    pub portable_local_cfg: bool,
    pub launch_renderer_is_lite: bool,
    pub gpu_fallback_active: bool,
    pub theme_mode: &'a str,
    pub backdrop_status: &'a str,
    pub input_method: &'a str,
    pub charset: &'a str,
    pub injection_mode: &'a str,
    pub autostart: &'a AutoStartStatus,
    pub hook_reinstalls: u64,
    pub stuck_mod_recoveries: u64,
    pub last_latency_us: u64,
}

/// Generates a privacy-safe diagnostic report (zero API keys, zero typed user text) for bug reports (`FEAT-11`).
pub fn build_diagnostic_report(ctx: &DiagnosticRuntimeContext<'_>) -> String {
    let ts = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    let logs = read_recent_logs(100);
    format!(
        "=== MinKey Diagnostic Report ===\n\
         Timestamp: {ts}\n\
         Version: v{}\n\
         Runtime: {} | Admin: {} | Portable Local Config: {}\n\
         Renderer: {} | GPU Fallback Active: {}\n\
         Appearance: theme={} | backdrop={}\n\
         IME Active: method={} | charset={} | injection={}\n\
         OS Build: {} (Win11: {}, Mica: {}, RDP: {}, Transparency: {}, Animations: {})\n\
         Hardware: {} MB RAM | {} logical CPUs | Recommended: {}\n\
         Auto-Start: enabled={}, elevated_task={}, minimized={}, access_denied={}, dup_run={}\n\
         Hook Telemetry: reinstalls={}, stuck_mod_recoveries={}, last_latency_us={}\n\
         \n=== Recent Logs (last 100 lines) ===\n\
         {logs}\n",
        env!("CARGO_PKG_VERSION"),
        if ctx.is_portable {
            "Portable"
        } else {
            "Installed"
        },
        ctx.is_admin,
        ctx.portable_local_cfg,
        if ctx.launch_renderer_is_lite {
            "tiny-skia (CPU)"
        } else {
            "wgpu (GPU)"
        },
        ctx.gpu_fallback_active,
        ctx.theme_mode,
        ctx.backdrop_status,
        ctx.input_method,
        ctx.charset,
        ctx.injection_mode,
        ctx.hw.os_build,
        ctx.hw.is_windows_11,
        ctx.hw.supports_mica,
        ctx.hw.is_remote_desktop,
        ctx.hw.windows_transparency_enabled,
        ctx.hw.windows_animations_enabled,
        ctx.hw.total_ram_mb,
        ctx.hw.logical_cpus,
        ctx.hw.recommended_mode,
        ctx.autostart.enabled,
        ctx.autostart.elevated_task,
        ctx.autostart.start_minimized,
        ctx.autostart.elevated_task_access_denied,
        ctx.autostart.has_duplicate_run_entry,
        ctx.hook_reinstalls,
        ctx.stuck_mod_recoveries,
        ctx.last_latency_us,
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

        assert!(!check_and_record_gpu_crash_fallback_in(&dir));
        assert!(!wgpu_fallback_marker_in(&dir).exists());

        mark_wgpu_boot_starting_in(&dir);
        assert!(wgpu_booting_marker_in(&dir).exists());
        mark_wgpu_boot_succeeded_in(&dir);
        assert!(!wgpu_booting_marker_in(&dir).exists());
        assert!(!check_and_record_gpu_crash_fallback_in(&dir));

        mark_wgpu_boot_starting_in(&dir);
        assert!(check_and_record_gpu_crash_fallback_in(&dir));
        assert!(!wgpu_booting_marker_in(&dir).exists());
        assert!(wgpu_fallback_marker_in(&dir).exists());
        assert!(check_and_record_gpu_crash_fallback_in(&dir));

        clear_gpu_fallback_flag_in(&dir);
        assert!(!wgpu_fallback_marker_in(&dir).exists());
        assert!(!wgpu_booting_marker_in(&dir).exists());
        assert!(!check_and_record_gpu_crash_fallback_in(&dir));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_v073_log_lock_rotation_and_report_fields() {
        let dir = std::env::temp_dir().join(format!("minkey_diag_log_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let empty_en = read_recent_logs_in(&dir, 10, false);
        assert!(empty_en.contains("No diagnostic log"));

        log_line_in(&dir, "INFO", "boot ok");
        log_line_in(&dir, "WARN", "second line");
        let tail = read_recent_logs_in(&dir, 1, true);
        assert!(tail.contains("second line"));
        assert!(!tail.contains("boot ok"));

        let hw = HardwareProfile {
            total_ram_mb: 16_384,
            logical_cpus: 8,
            os_build: 26100,
            is_windows_11: true,
            supports_mica: true,
            windows_transparency_enabled: true,
            windows_animations_enabled: true,
            is_remote_desktop: false,
            recommended_mode: "quality".to_string(),
            recommendation_reason: "OK".to_string(),
        };
        let autostart = AutoStartStatus::default();
        let report = build_diagnostic_report(&DiagnosticRuntimeContext {
            hw: &hw,
            is_admin: true,
            is_portable: false,
            portable_local_cfg: false,
            launch_renderer_is_lite: false,
            gpu_fallback_active: true,
            theme_mode: "vision_glass",
            backdrop_status: "Win11 Acrylic",
            input_method: "Telex",
            charset: "Unicode",
            injection_mode: "Auto",
            autostart: &autostart,
            hook_reinstalls: 1,
            stuck_mod_recoveries: 2,
            last_latency_us: 15,
        });
        assert!(report.contains("GPU Fallback Active: true"));
        assert!(report.contains("theme=vision_glass"));
        assert!(report.contains("method=Telex"));

        let _ = fs::remove_dir_all(&dir);
    }
}
