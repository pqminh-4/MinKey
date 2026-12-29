use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
use windows::Win32::Graphics::Direct3D12::{D3D12CreateDevice, ID3D12Device};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_DWORD, REG_SZ, REG_VALUE_TYPE,
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_REMOTESESSION, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    SystemParametersInfoW,
};
use windows::core::PCWSTR;

/// Hardware and Windows visual capability snapshot used to pick the optimal UI performance tier.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HardwareProfile {
    pub total_ram_mb: u64,
    pub logical_cpus: u32,
    pub os_build: u32,
    pub is_windows_11: bool,
    pub supports_mica: bool,
    pub windows_transparency_enabled: bool,
    pub windows_animations_enabled: bool,
    pub is_remote_desktop: bool,
    /// `"quality"` or `"lite"`
    pub recommended_mode: String,
    pub recommendation_reason: String,
}

struct StaticHardwareFacts {
    total_ram_mb: u64,
    logical_cpus: u32,
    os_build: u32,
}

static STATIC_HW_FACTS: OnceLock<StaticHardwareFacts> = OnceLock::new();

/// Evaluates the recommended performance tier (`"quality"` vs `"lite"`) purely from hardware/OS facts,
/// returning `(mode, localized_reason)`.
pub fn compute_recommendation_localized(
    total_ram_mb: u64,
    logical_cpus: u32,
    os_build: u32,
    windows_transparency_enabled: bool,
    windows_animations_enabled: bool,
    is_remote_desktop: bool,
    is_vi: bool,
) -> (String, String) {
    let mut lite_reasons: Vec<&'static str> = Vec::new();

    if total_ram_mb > 0 && total_ram_mb <= 8192 {
        lite_reasons.push("RAM ≤ 8 GB");
    }
    if logical_cpus > 0 && logical_cpus <= 4 {
        lite_reasons.push(if is_vi {
            "CPU ≤ 4 luồng"
        } else {
            "CPU ≤ 4 threads"
        });
    }
    if os_build > 0 && os_build < 22000 {
        lite_reasons.push(if is_vi {
            "Windows 10 (tắt Acrylic để kéo thả mượt)"
        } else {
            "Windows 10 (Acrylic off for smooth dragging)"
        });
    }
    if !windows_transparency_enabled {
        lite_reasons.push(if is_vi {
            "Windows đang tắt hiệu ứng trong suốt"
        } else {
            "Windows transparency is disabled"
        });
    }
    if !windows_animations_enabled {
        lite_reasons.push(if is_vi {
            "Windows đang tắt hiệu ứng chuyển động"
        } else {
            "Windows animations are disabled"
        });
    }
    if is_remote_desktop {
        lite_reasons.push(if is_vi {
            "Phiên Remote Desktop (RDP)"
        } else {
            "Remote Desktop (RDP) session"
        });
    }

    if !lite_reasons.is_empty() {
        let reason = if is_vi {
            format!("Gợi ý Siêu nhẹ ({})", lite_reasons.join(" · "))
        } else {
            format!("Lite recommended ({})", lite_reasons.join(" · "))
        };
        ("lite".to_string(), reason)
    } else {
        let ram_gb = (total_ram_mb as f64 / 1024.0).round() as u64;
        let os_label = if os_build >= 22000 {
            "Windows 11"
        } else {
            "Windows"
        };
        let reason = if is_vi {
            format!(
                "{os_label} · {ram_gb} GB RAM · {logical_cpus} luồng — Đủ mạnh cho chế độ Đẹp đầy đủ"
            )
        } else {
            format!(
                "{os_label} · {ram_gb} GB RAM · {logical_cpus} threads — Ready for Full Quality mode"
            )
        };
        ("quality".to_string(), reason)
    }
}

/// Evaluates the recommended performance tier (`"quality"` vs `"lite"`) purely from hardware/OS facts.
pub fn compute_recommendation(
    total_ram_mb: u64,
    logical_cpus: u32,
    os_build: u32,
    windows_transparency_enabled: bool,
    windows_animations_enabled: bool,
    is_remote_desktop: bool,
) -> (String, String) {
    compute_recommendation_localized(
        total_ram_mb,
        logical_cpus,
        os_build,
        windows_transparency_enabled,
        windows_animations_enabled,
        is_remote_desktop,
        true,
    )
}

impl HardwareProfile {
    /// Returns the localized hardware recommendation explanation (`P1-04`).
    pub fn recommendation_reason_localized(&self, is_vi: bool) -> String {
        compute_recommendation_localized(
            self.total_ram_mb,
            self.logical_cpus,
            self.os_build,
            self.windows_transparency_enabled,
            self.windows_animations_enabled,
            self.is_remote_desktop,
            is_vi,
        )
        .1
    }
}

/// Resolves user preference (`"auto"` | `"quality"` | `"lite"`) into the effective runtime mode (`"quality"` | `"lite"`).
pub fn resolve_effective_performance_mode(requested: &str, hw: &HardwareProfile) -> &'static str {
    match requested {
        "lite" => "lite",
        "quality" => "quality",
        _ => {
            if hw.recommended_mode == "lite" {
                "lite"
            } else {
                "quality"
            }
        }
    }
}

/// Maps UI accent name to compact numeric ID for lock-free sharing with the native Floating HUD.
pub fn accent_name_to_id(accent: &str) -> u8 {
    match accent {
        "indigo" => 1,
        "emerald" => 2,
        "amber" => 3,
        "rose" => 4,
        _ => 0, // "sapphire" default
    }
}

/// Probes host RAM, CPU logical cores, Windows build (cached once), plus live dynamic
/// DWM transparency/animation settings and RDP session state (always fresh on session change!).
pub fn detect_hardware_profile() -> HardwareProfile {
    let facts = STATIC_HW_FACTS.get_or_init(|| StaticHardwareFacts {
        total_ram_mb: query_total_ram_mb(),
        logical_cpus: std::thread::available_parallelism()
            .map(|n| n.get() as u32)
            .unwrap_or(4),
        os_build: query_windows_build_number(),
    });

    let is_windows_11 = facts.os_build >= 22000;
    let supports_mica = facts.os_build >= 22523;
    let windows_transparency_enabled = query_windows_transparency_enabled();
    let windows_animations_enabled = query_windows_animations_enabled();
    let is_remote_desktop = unsafe { GetSystemMetrics(SM_REMOTESESSION) != 0 };

    let (recommended_mode, recommendation_reason) = compute_recommendation(
        facts.total_ram_mb,
        facts.logical_cpus,
        facts.os_build,
        windows_transparency_enabled,
        windows_animations_enabled,
        is_remote_desktop,
    );

    HardwareProfile {
        total_ram_mb: facts.total_ram_mb,
        logical_cpus: facts.logical_cpus,
        os_build: facts.os_build,
        is_windows_11,
        supports_mica,
        windows_transparency_enabled,
        windows_animations_enabled,
        is_remote_desktop,
        recommended_mode,
        recommendation_reason,
    }
}

/// Queries Windows Personalize `AppsUseLightTheme` (`true` = Light Mode, `false` = Dark Mode).
pub fn query_windows_apps_use_light_theme() -> bool {
    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
        .encode_utf16()
        .collect();
    let val_name: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();
    let mut hkey = HKEY::default();
    unsafe {
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return false;
        }
        let mut reg_type = REG_VALUE_TYPE(0);
        let mut val: u32 = 0;
        let mut cb = std::mem::size_of::<u32>() as u32;
        let ok = RegQueryValueExW(
            hkey,
            PCWSTR(val_name.as_ptr()),
            None,
            Some(&mut reg_type),
            Some(&mut val as *mut u32 as *mut u8),
            Some(&mut cb),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        if ok && reg_type == REG_DWORD {
            return val != 0;
        }
    }
    false
}

fn query_total_ram_mb() -> u64 {
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let ok = unsafe { GlobalMemoryStatusEx(&mut status).is_ok() };
    if ok {
        status.ullTotalPhys / (1024 * 1024)
    } else {
        0
    }
}

fn query_windows_build_number() -> u32 {
    let subkey: Vec<u16> = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\0"
        .encode_utf16()
        .collect();
    let val_name: Vec<u16> = "CurrentBuildNumber\0".encode_utf16().collect();
    let mut hkey = HKEY::default();
    unsafe {
        if RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return 0;
        }
        let mut reg_type = REG_VALUE_TYPE(0);
        let mut buf = [0u16; 32];
        let mut cb = (buf.len() * 2) as u32;
        let ok = RegQueryValueExW(
            hkey,
            PCWSTR(val_name.as_ptr()),
            None,
            Some(&mut reg_type),
            Some(buf.as_mut_ptr() as *mut u8),
            Some(&mut cb),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        if ok && reg_type == REG_SZ {
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let s = String::from_utf16_lossy(&buf[..len]);
            return s.trim().parse::<u32>().unwrap_or(0);
        }
    }
    0
}

fn query_windows_transparency_enabled() -> bool {
    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
        .encode_utf16()
        .collect();
    let val_name: Vec<u16> = "EnableTransparency\0".encode_utf16().collect();
    let mut hkey = HKEY::default();
    unsafe {
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return true;
        }
        let mut reg_type = REG_VALUE_TYPE(0);
        let mut val: u32 = 1;
        let mut cb = std::mem::size_of::<u32>() as u32;
        let ok = RegQueryValueExW(
            hkey,
            PCWSTR(val_name.as_ptr()),
            None,
            Some(&mut reg_type),
            Some(&mut val as *mut u32 as *mut u8),
            Some(&mut cb),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        if ok && reg_type == REG_DWORD {
            return val != 0;
        }
    }
    true
}

fn query_windows_animations_enabled() -> bool {
    let mut enabled: i32 = 1;
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut enabled as *mut i32 as *mut core::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
    };
    if ok { enabled != 0 } else { true }
}

/// Probes whether this Windows host has a real hardware (non-WARP/software) DX12 GPU adapter.
/// Used before window creation so `WS_EX_NOREDIRECTIONBITMAP` + `DxgiFromVisual` is ONLY enabled
/// when DirectComposition DX12 presentation can actually succeed (prevents black/invisible windows
/// on VMs, legacy GPUs, or forced-Quality RDP sessions).
pub fn has_hardware_dx12_adapter() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return false;
        };
        let mut idx = 0u32;
        while let Ok(adapter) = factory.EnumAdapters1(idx) {
            idx = idx.saturating_add(1);
            if let Ok(desc) = adapter.GetDesc1() {
                let is_software = (desc.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32)) != 0;
                if is_software {
                    continue;
                }
                let mut probe: Option<ID3D12Device> = None;
                let ok = D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut probe).is_ok();
                if ok {
                    return true;
                }
            }
        }
        false
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compute_recommendation_rules() {
        let (mode_high, _) = compute_recommendation(16384, 12, 22631, true, true, false);
        assert_eq!(mode_high, "quality");

        let (mode_ram, reason_ram) = compute_recommendation(8192, 8, 22631, true, true, false);
        assert_eq!(mode_ram, "lite");
        assert!(reason_ram.contains("RAM"));

        let (mode_cpu, reason_cpu) = compute_recommendation(16384, 4, 22631, true, true, false);
        assert_eq!(mode_cpu, "lite");
        assert!(reason_cpu.contains("CPU"));

        let (mode_win10, reason_win10) = compute_recommendation(16384, 8, 19045, true, true, false);
        assert_eq!(mode_win10, "lite");
        assert!(reason_win10.contains("Windows 10"));

        let (mode_trans, _) = compute_recommendation(16384, 12, 22631, false, true, false);
        assert_eq!(mode_trans, "lite");

        let (mode_rdp, reason_rdp) = compute_recommendation(32768, 16, 22631, true, true, true);
        assert_eq!(mode_rdp, "lite");
        assert!(reason_rdp.contains("RDP"));
    }

    #[test]
    fn test_resolve_effective_mode_overrides() {
        let low_hw = HardwareProfile {
            total_ram_mb: 4096,
            logical_cpus: 4,
            os_build: 19045,
            is_windows_11: false,
            supports_mica: false,
            windows_transparency_enabled: false,
            windows_animations_enabled: true,
            is_remote_desktop: false,
            recommended_mode: "lite".to_string(),
            recommendation_reason: "test".to_string(),
        };
        assert_eq!(resolve_effective_performance_mode("auto", &low_hw), "lite");
        assert_eq!(resolve_effective_performance_mode("quality", &low_hw), "quality");
        assert_eq!(resolve_effective_performance_mode("lite", &low_hw), "lite");
    }
}
