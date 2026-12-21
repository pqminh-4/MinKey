use windows::Win32::Foundation::{BOOL, COLORREF, HWND};
use windows::Win32::Graphics::Dwm::{
    DWM_WINDOW_CORNER_PREFERENCE, DWMWA_BORDER_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DWMWINDOWATTRIBUTE, DwmExtendFrameIntoClientArea,
    DwmSetWindowAttribute,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetWindowLongPtrW, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos, WS_SYSMENU,
};
use windows::core::{PCSTR, PCWSTR};

use crate::system_perf::{query_windows_build_number, query_windows_transparency_enabled};

/// Applies authentic Windows 11 rounded corners, native drop shadow, immersive dark mode flag,
/// and crisp hairline border color onto a borderless opaque Win32/Iced window.
/// Falls back to attribute 19 on Windows 10 1903/1909 and safely no-ops unsupported attributes.
pub fn style_native_frameless_window(hwnd_raw: isize, is_dark: bool, border_rgb: Option<(u8, u8, u8)>) {
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    unsafe {
        let dark_val: u32 = if is_dark { 1 } else { 0 };
        if DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_val as *const u32 as *const core::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        )
        .is_err()
        {
            // Fallback for Windows 10 1903/1909 (undocumented pre-20H1 attribute ID 19)
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWINDOWATTRIBUTE(19),
                &dark_val as *const u32 as *const core::ffi::c_void,
                std::mem::size_of::<u32>() as u32,
            );
        }

        let corner: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const DWM_WINDOW_CORNER_PREFERENCE as *const core::ffi::c_void,
            std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );

        if let Some((r, g, b)) = border_rgb {
            let colorref = COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16));
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                &colorref as *const COLORREF as *const core::ffi::c_void,
                std::mem::size_of::<COLORREF>() as u32,
            );
        }
    }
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

/// Applies VisionOS v3.1 Windows 11 DWM Acrylic / ClearGlass (0-Blur) / Opaque backdrop directly
/// to a specific window HWND (used when secondary windows like AI Bar are older than Dashboard).
///
/// Status codes:
/// - `0`: Disabled (opaque mode)
/// - `1`: AcrylicActive (Win11 22H2+ Acrylic or Win10 fallback)
/// - `2`: ClearGlassActive (0-blur per-pixel alpha glass)
/// - `3`: MicaFallback (Win11 21H2)
/// - `4`: OpaqueFallback (Windows transparency disabled or unsupported)
pub fn apply_window_backdrop_hwnd(
    hwnd_raw: isize,
    is_translucent: bool,
    is_dark: bool,
    clear_glass: bool,
) -> u8 {
    if hwnd_raw == 0 {
        return if is_translucent { 4 } else { 0 };
    }

    const DWMWA_SYSTEMBACKDROP_TYPE: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(38);
    const DWMWA_MICA_EFFECT_21H2: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(1029);
    const DWMSBT_NONE: i32 = 1;
    const DWMSBT_TRANSIENTWINDOW: i32 = 3;

    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    let build = query_windows_build_number();

    unsafe {
        // Strip WS_SYSMENU on frameless windows so DwmExtendFrameIntoClientArea(-1)
        // never draws ghost native caption buttons (`_ [] x`) over our VisionOS topbar.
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

        if build >= 19041 {
            let dark_val: BOOL = BOOL(if is_dark { 1 } else { 0 });
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark_val as *const BOOL as *const core::ffi::c_void,
                std::mem::size_of::<BOOL>() as u32,
            );
        }

        if build >= 22000 {
            let round: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &round as *const DWM_WINDOW_CORNER_PREFERENCE as *const core::ffi::c_void,
                std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
            );
        }

        if !is_translucent {
            if build >= 22621 {
                let none = DWMSBT_NONE;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_SYSTEMBACKDROP_TYPE,
                    &none as *const i32 as *const core::ffi::c_void,
                    std::mem::size_of::<i32>() as u32,
                );
            } else {
                let _ = apply_win10_accent(hwnd, false, is_dark);
            }
            let zero_margins = MARGINS {
                cxLeftWidth: 0,
                cxRightWidth: 0,
                cyTopHeight: 0,
                cyBottomHeight: 0,
            };
            let _ = DwmExtendFrameIntoClientArea(hwnd, &zero_margins);
            return 0;
        }

        if !query_windows_transparency_enabled() {
            if build >= 22621 {
                let none = DWMSBT_NONE;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_SYSTEMBACKDROP_TYPE,
                    &none as *const i32 as *const core::ffi::c_void,
                    std::mem::size_of::<i32>() as u32,
                );
            } else {
                let _ = apply_win10_accent(hwnd, false, is_dark);
            }
            let zero_margins = MARGINS {
                cxLeftWidth: 0,
                cxRightWidth: 0,
                cyTopHeight: 0,
                cyBottomHeight: 0,
            };
            let _ = DwmExtendFrameIntoClientArea(hwnd, &zero_margins);
            return 4;
        }

        if clear_glass {
            if build >= 22621 {
                let none = DWMSBT_NONE;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_SYSTEMBACKDROP_TYPE,
                    &none as *const i32 as *const core::ffi::c_void,
                    std::mem::size_of::<i32>() as u32,
                );
            } else {
                let _ = apply_win10_accent(hwnd, false, is_dark);
            }
            let zero_margins = MARGINS {
                cxLeftWidth: 0,
                cxRightWidth: 0,
                cyTopHeight: 0,
                cyBottomHeight: 0,
            };
            let _ = DwmExtendFrameIntoClientArea(hwnd, &zero_margins);
            return 2;
        }

        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);

        if build >= 22621 {
            let acrylic = DWMSBT_TRANSIENTWINDOW;
            if DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE,
                &acrylic as *const i32 as *const core::ffi::c_void,
                std::mem::size_of::<i32>() as u32,
            )
            .is_ok()
            {
                return 1;
            }
        }

        if apply_win10_accent(hwnd, true, is_dark) {
            return 1;
        }

        if build >= 22000 {
            let enable: BOOL = BOOL(1);
            if DwmSetWindowAttribute(
                hwnd,
                DWMWA_MICA_EFFECT_21H2,
                &enable as *const BOOL as *const core::ffi::c_void,
                std::mem::size_of::<BOOL>() as u32,
            )
            .is_ok()
            {
                return 3;
            }
        }
    }

    4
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

    type SetWcaFn =
        unsafe extern "system" fn(HWND, *mut WindowCompositionAttribData) -> BOOL;

    let user32: Vec<u16> = "user32.dll\0".encode_utf16().collect();
    let Ok(hmod) = (unsafe { GetModuleHandleW(PCWSTR(user32.as_ptr())) }) else {
        return false;
    };
    let Some(proc_fn) =
        (unsafe { GetProcAddress(hmod, PCSTR(c"SetWindowCompositionAttribute".as_ptr().cast())) })
    else {
        return false;
    };
    let set_wca: SetWcaFn = unsafe { std::mem::transmute(proc_fn) };

    let gradient_color = if is_dark { 0x36_1E_12_0E } else { 0x4E_FF_F8_F4 };
    let mut policy = AccentPolicy {
        accent_state: if enable { 4 } else { 0 },
        accent_flags: if enable { 2 } else { 0 },
        gradient_color: if enable { gradient_color } else { 0 },
        animation_id: 0,
    };
    let mut data = WindowCompositionAttribData {
        attrib: 19,
        pv_data: (&mut policy as *mut AccentPolicy).cast(),
        cb_data: std::mem::size_of::<AccentPolicy>(),
    };
    unsafe { set_wca(hwnd, &mut data).as_bool() }
}
