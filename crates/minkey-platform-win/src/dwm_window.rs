use windows::Win32::Foundation::{BOOL, COLORREF, HWND};
use windows::Win32::Graphics::Dwm::{
    DWM_SYSTEMBACKDROP_TYPE, DWM_WINDOW_CORNER_PREFERENCE, DWMWA_BORDER_COLOR,
    DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMSBT_MAINWINDOW, DWMSBT_NONE, DWMSBT_TRANSIENTWINDOW, DWMWCP_ROUND, DWMWINDOWATTRIBUTE,
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetWindowLongPtrW, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos, WS_SYSMENU,
};
use windows::core::{PCSTR, PCWSTR};

use crate::system_perf::detect_hardware_profile;

/// Undocumented Windows 11 21H2 (Build 22000..22620) Mica enable attribute.
const DWMWA_MICA_EFFECT_21H2: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(1029);

/// Active native Windows DWM / DirectComposition backdrop status for a frameless window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BackdropStatus {
    /// Backdrop explicitly disabled (Lite CPU mode or opaque surface).
    #[default]
    Disabled,
    /// True Windows 11 DirectComposition Acrylic (`DWMSBT_TRANSIENTWINDOW`) or Win10 WCA Acrylic active.
    AcrylicActive,
    /// Windows 11 Mica (`DWMSBT_MAINWINDOW` / 21H2 Mica) active.
    MicaFallback,
    /// Transparency turned off in Windows Settings, RDP session, or unsupported OS — clean opaque fallback.
    OpaqueFallback,
}

/// Applies authentic Windows 11 DirectComposition glass (`DxgiFromVisual`, `WS_EX_NOREDIRECTIONBITMAP`,
/// `DwmExtendFrameIntoClientArea(-1)`, `DWMSBT_TRANSIENTWINDOW`/`DWMSBT_MAINWINDOW`), rounded corners,
/// immersive dark mode, and crisp hairline border onto a borderless native Win32/Iced window.
///
/// Automatically strips `WS_SYSMENU` so extending the DWM frame never draws ghost Win32 caption buttons,
/// and falls back cleanly to opaque surfaces in Lite CPU mode, RDP, or when Windows Transparency is disabled.
pub fn apply_native_glass_backdrop(
    hwnd_raw: isize,
    is_dark: bool,
    enable_glass: bool,
    border_rgb: Option<(u8, u8, u8)>,
) -> BackdropStatus {
    if hwnd_raw == 0 {
        return BackdropStatus::Disabled;
    }
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    let hw = detect_hardware_profile();

    unsafe {
        // Strip WS_SYSMENU on frameless windows so DwmExtendFrameIntoClientArea(-1)
        // never paints ghost native caption buttons (`_ [] x`) over our custom topbar.
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        if (style & (WS_SYSMENU.0 as isize)) != 0 {
            SetWindowLongPtrW(hwnd, GWL_STYLE, style & !(WS_SYSMENU.0 as isize));
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }

        let dark_val: u32 = if is_dark { 1 } else { 0 };
        if DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const dark_val).cast(),
            std::mem::size_of::<u32>() as u32,
        )
        .is_err()
        {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWINDOWATTRIBUTE(19),
                (&raw const dark_val).cast(),
                std::mem::size_of::<u32>() as u32,
            );
        }

        let corner: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const corner).cast(),
            std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );

        if let Some((r, g, b)) = border_rgb {
            let colorref = COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16));
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                (&raw const colorref).cast(),
                std::mem::size_of::<COLORREF>() as u32,
            );
        }

        let zero_margins = MARGINS {
            cxLeftWidth: 0,
            cxRightWidth: 0,
            cyTopHeight: 0,
            cyBottomHeight: 0,
        };

        if !enable_glass {
            if hw.os_build >= 22621 {
                let none: DWM_SYSTEMBACKDROP_TYPE = DWMSBT_NONE;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_SYSTEMBACKDROP_TYPE,
                    (&raw const none).cast(),
                    std::mem::size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
                );
            } else {
                let _ = apply_win10_accent(hwnd, false, is_dark);
            }
            let _ = DwmExtendFrameIntoClientArea(hwnd, &zero_margins);
            return BackdropStatus::Disabled;
        }

        if !hw.windows_transparency_enabled || hw.is_remote_desktop {
            if hw.os_build >= 22621 {
                let none: DWM_SYSTEMBACKDROP_TYPE = DWMSBT_NONE;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_SYSTEMBACKDROP_TYPE,
                    (&raw const none).cast(),
                    std::mem::size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
                );
            } else {
                let _ = apply_win10_accent(hwnd, false, is_dark);
            }
            let _ = DwmExtendFrameIntoClientArea(hwnd, &zero_margins);
            return BackdropStatus::OpaqueFallback;
        }

        // Extend DWM sheet of glass across the entire DirectComposition client surface
        let full_margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &full_margins);

        // Windows 11 22H2+ (Build >= 22621): True DirectComposition Acrylic (`DWMSBT_TRANSIENTWINDOW`)
        if hw.os_build >= 22621 {
            let acrylic: DWM_SYSTEMBACKDROP_TYPE = DWMSBT_TRANSIENTWINDOW;
            if DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE,
                (&raw const acrylic).cast(),
                std::mem::size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
            )
            .is_ok()
            {
                return BackdropStatus::AcrylicActive;
            }
            let mica: DWM_SYSTEMBACKDROP_TYPE = DWMSBT_MAINWINDOW;
            if DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE,
                (&raw const mica).cast(),
                std::mem::size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
            )
            .is_ok()
            {
                return BackdropStatus::MicaFallback;
            }
        }

        // Windows 11 21H2 (Build 22000..22620): Mica backdrop
        if hw.os_build >= 22000 {
            let enable = BOOL(1);
            if DwmSetWindowAttribute(
                hwnd,
                DWMWA_MICA_EFFECT_21H2,
                (&raw const enable).cast(),
                std::mem::size_of::<BOOL>() as u32,
            )
            .is_ok()
            {
                return BackdropStatus::MicaFallback;
            }
        }

        // Windows 10 fallback: SetWindowCompositionAttribute Acrylic blur-behind
        if apply_win10_accent(hwnd, true, is_dark) {
            return BackdropStatus::AcrylicActive;
        }
    }

    BackdropStatus::OpaqueFallback
}

/// Convenience wrapper applying opaque rounded-corner DWM styling (no glass backdrop).
pub fn style_native_frameless_window(
    hwnd_raw: isize,
    is_dark: bool,
    border_rgb: Option<(u8, u8, u8)>,
) {
    let _ = apply_native_glass_backdrop(hwnd_raw, is_dark, false, border_rgb);
}

unsafe fn apply_win10_accent(hwnd: HWND, enable: bool, is_dark: bool) -> bool {
    #[repr(C)]
    struct AccentPolicy {
        accent_state: u32,
        accent_flags: u32,
        gradient_color: u32,
        animation_id: u32,
    }

    #[repr(C)]
    struct WindowCompositionAttribData {
        attrib: u32,
        pv_data: *mut core::ffi::c_void,
        cb_data: usize,
    }

    type SetWcaFn = unsafe extern "system" fn(HWND, *mut WindowCompositionAttribData) -> BOOL;

    let user32: Vec<u16> = "user32.dll\0".encode_utf16().collect();
    let Ok(hmod) = (unsafe { GetModuleHandleW(PCWSTR(user32.as_ptr())) }) else {
        return false;
    };
    let Some(proc_fn) = (unsafe {
        GetProcAddress(
            hmod,
            PCSTR(c"SetWindowCompositionAttribute".as_ptr().cast()),
        )
    }) else {
        return false;
    };
    let set_wca: SetWcaFn = unsafe { std::mem::transmute(proc_fn) };

    // Subtle Charcoal (#12141A) / Warm Porcelain (#F5F6F9) ABGR tint for Win10 Acrylic
    let gradient_color = if is_dark { 0x48_1A_14_12 } else { 0x58_F9_F6_F5 };
    let mut policy = AccentPolicy {
        accent_state: if enable { 4 } else { 0 },
        accent_flags: if enable { 2 } else { 0 },
        gradient_color: if enable { gradient_color } else { 0 },
        animation_id: 0,
    };
    let mut data = WindowCompositionAttribData {
        attrib: 19,
        pv_data: (&raw mut policy).cast(),
        cb_data: std::mem::size_of::<AccentPolicy>(),
    };
    unsafe { set_wca(hwnd, &raw mut data).as_bool() }
}

/// Moves a native window to exact physical screen coordinates (e.g. positioning the floating AI Command Bar).
pub fn set_window_position_physical(hwnd_raw: isize, x: i32, y: i32) {
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            None,
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}
