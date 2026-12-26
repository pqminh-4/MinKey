use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use minkey_core::InputMethod;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER,
    BLENDFUNCTION, CLIP_DEFAULT_PRECIS, CreateCompatibleDC, CreateDIBSection, CreateFontW,
    DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DT_LEFT, DT_NOCLIP, DT_NOPREFIX, DT_SINGLELINE,
    DT_VCENTER, DeleteDC, DeleteObject, DrawTextW, FF_DONTCARE, FW_BOLD, FW_MEDIUM, FW_SEMIBOLD,
    GetDC, HBITMAP, OUT_TT_PRECIS, ReleaseDC, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, KillTimer, MSG,
    PostMessageW, PostQuitMessage, PostThreadMessageW, RegisterClassW, SW_HIDE, SW_SHOWNOACTIVATE,
    SetTimer, ShowWindow, TranslateMessage, ULW_ALPHA, UnregisterClassW, UpdateLayeredWindow,
    WINDOW_EX_STYLE, WM_APP, WM_DESTROY, WM_QUIT, WM_TIMER, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::PCWSTR;

use crate::app_watcher::{
    clamp_hud_to_monitor, get_monitor_dpi_at_point, query_caret_or_cursor_point,
};
use crate::state::{PlatformEvent, SharedState};
use crate::tray::is_segoe_variable_installed;

const WM_HUD_SHOW: u32 = WM_APP + 201;
const WM_HUD_SHUTDOWN: u32 = WM_APP + 202;
const HUD_TIMER_ID: usize = 1;

/// Logical dimensions at 96 DPI (100% scale): `150x42` balanced glass capsule + `16px` seamless shadow halo = `182x74`.
const BASE_HUD_W: i32 = 182;
const BASE_HUD_H: i32 = 74;

#[derive(Clone)]
pub struct RenderedHudFrame {
    pub width: i32,
    pub height: i32,
    /// Premultiplied BGRA pixels (`width * height`).
    pub pixels: Vec<u32>,
}

#[derive(Hash, PartialEq, Eq, Clone, Copy, Debug)]
pub struct HudVisualStyle {
    pub light_theme: bool,
    /// `0=sapphire, 1=indigo, 2=emerald, 3=amber, 4=rose`
    pub accent_id: u8,
    pub lite_mode: bool,
    /// `true` = Vietnamese labels, `false` = English labels.
    pub is_vi: bool,
}

impl Default for HudVisualStyle {
    fn default() -> Self {
        Self {
            light_theme: false,
            accent_id: 0,
            lite_mode: false,
            is_vi: true,
        }
    }
}

#[derive(Hash, PartialEq, Eq, Clone, Copy)]
struct HudCacheKey {
    vi: bool,
    method_discriminant: u8,
    dpi: i32,
    style: HudVisualStyle,
}

struct CachedHudDib {
    key: HudCacheKey,
    hbm: HBITMAP,
    width: i32,
    height: i32,
}

thread_local! {
    static CACHED_HUD_DIB: RefCell<Option<CachedHudDib>> = const { RefCell::new(None) };
    static HUD_IN_FADEOUT_TIMER: RefCell<bool> = const { RefCell::new(false) };
}

static HUD_SURFACE_CACHE: OnceLock<Mutex<HashMap<HudCacheKey, RenderedHudFrame>>> = OnceLock::new();
static GLOBAL_HUD_CTX: RwLock<Option<HudAnimContext>> = RwLock::new(None);

fn pack_xy(x: i32, y: i32) -> u64 {
    ((x as u32 as u64) << 32) | (y as u32 as u64)
}

fn unpack_xy(packed: u64) -> (i32, i32) {
    ((packed >> 32) as u32 as i32, (packed & 0xFFFF_FFFF) as u32 as i32)
}

struct HudAnimContext {
    state: Arc<SharedState>,
    target_xy: AtomicU64,
    shown_at: Mutex<Instant>,
    steady_drawn: AtomicBool,
}

/// Non-activating, click-through Spatial Glass Floating Caret HUD with 4x SSAA + TrueType typography.
pub struct FloatingHudRunner {
    hwnd_raw: Arc<AtomicIsize>,
    win_tid: Arc<AtomicU32>,
    stopped: Arc<AtomicBool>,
    event_wakeup: Option<mpsc::Sender<PlatformEvent>>,
    event_handle: Option<JoinHandle<()>>,
    join_handle: Option<JoinHandle<()>>,
}

impl FloatingHudRunner {
    pub fn start(state: Arc<SharedState>) -> Self {
        let ctx = HudAnimContext {
            state: Arc::clone(&state),
            target_xy: AtomicU64::new(pack_xy(240, 240)),
            shown_at: Mutex::new(Instant::now()),
            steady_drawn: AtomicBool::new(false),
        };
        if let Ok(mut slot) = GLOBAL_HUD_CTX.write() {
            *slot = Some(ctx);
        }

        let hwnd_raw = Arc::new(AtomicIsize::new(0));
        let win_tid = Arc::new(AtomicU32::new(0));
        let hwnd_for_events = Arc::clone(&hwnd_raw);
        let hwnd_for_win = Arc::clone(&hwnd_raw);
        let tid_for_win = Arc::clone(&win_tid);
        let stopped = Arc::new(AtomicBool::new(false));
        let stopped_for_events = Arc::clone(&stopped);
        let stopped_for_win = Arc::clone(&stopped);

        let (tx, rx) = mpsc::channel();
        let event_wakeup = tx.clone();
        state.subscribe(tx);

        let state_for_events = Arc::clone(&state);
        let event_handle = thread::Builder::new()
            .name("minkey-hud-events".to_string())
            .spawn(move || {
                // Initialize COM on this dedicated off-hook thread so Tier-2 MSAA (`OBJID_CARET`)
                // works reliably in Chrome / Edge / VS Code / Firefox without ever blocking `WH_KEYBOARD_LL`!
                let com_ok = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };

                while let Ok(ev) = rx.recv() {
                    if stopped_for_events.load(Ordering::Relaxed) {
                        break;
                    }
                    if let PlatformEvent::ModeChanged { hud_point, .. } = ev {
                        let plat = state_for_events.platform_settings();
                        if !plat.show_floating_hud || state_for_events.is_bypassed_for_current_app()
                        {
                            continue;
                        }
                        let resolved_pt = match hud_point {
                            Some((x, y)) => clamp_hud_to_monitor(x, y),
                            None => query_caret_or_cursor_point(),
                        };
                        if let Ok(guard) = GLOBAL_HUD_CTX.read()
                            && let Some(c) = guard.as_ref()
                        {
                            c.target_xy
                                .store(pack_xy(resolved_pt.0, resolved_pt.1), Ordering::Relaxed);
                            c.steady_drawn.store(false, Ordering::Relaxed);
                            if let Ok(mut ts) = c.shown_at.lock() {
                                *ts = Instant::now();
                            }
                        }
                        let raw = hwnd_for_events.load(Ordering::SeqCst);
                        if raw != 0 {
                            unsafe {
                                let _ = PostMessageW(
                                    HWND(raw as *mut core::ffi::c_void),
                                    WM_HUD_SHOW,
                                    WPARAM(0),
                                    LPARAM(0),
                                );
                            }
                        }
                    }
                }

                if com_ok {
                    unsafe { CoUninitialize() };
                }
            })
            .expect("failed to spawn minkey-hud-events");

        let (ready_tx, ready_rx) = mpsc::sync_channel::<()>(1);
        let join_handle = thread::Builder::new()
            .name("minkey-hud-window".to_string())
            .spawn(move || unsafe {
                let hinstance = GetModuleHandleW(None).unwrap_or_default();
                let class_name: Vec<u16> = "MinKeyFloatingHudWndClassV2\0".encode_utf16().collect();

                let wc = WNDCLASSW {
                    lpfnWndProc: Some(hud_wnd_proc),
                    hInstance: hinstance.into(),
                    lpszClassName: PCWSTR(class_name.as_ptr()),
                    ..Default::default()
                };
                let _ = RegisterClassW(&wc);

                let ex_style: WINDOW_EX_STYLE = WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST;

                let Ok(hwnd) = CreateWindowExW(
                    ex_style,
                    PCWSTR(class_name.as_ptr()),
                    PCWSTR(class_name.as_ptr()),
                    WS_POPUP,
                    0,
                    0,
                    BASE_HUD_W,
                    BASE_HUD_H,
                    None,
                    None,
                    hinstance,
                    None,
                ) else {
                    let _ = ready_tx.send(());
                    return;
                };

                tid_for_win.store(GetCurrentThreadId(), Ordering::SeqCst);
                hwnd_for_win.store(hwnd.0 as isize, Ordering::SeqCst);
                let _ = ready_tx.send(());

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                tid_for_win.store(0, Ordering::SeqCst);
                let _ = UnregisterClassW(PCWSTR(class_name.as_ptr()), hinstance);
                stopped_for_win.store(true, Ordering::SeqCst);
            })
            .expect("failed to spawn minkey-hud-window");

        let _ = ready_rx.recv();

        Self {
            hwnd_raw,
            win_tid,
            stopped,
            event_wakeup: Some(event_wakeup),
            event_handle: Some(event_handle),
            join_handle: Some(join_handle),
        }
    }

    pub fn stop(&mut self) {
        self.stopped.store(true, Ordering::SeqCst);
        if let Some(tx) = self.event_wakeup.take() {
            let _ = tx.send(PlatformEvent::RequestQuit);
        }
        // Detach `event_handle` if it's currently stalled in a hung foreground app's cross-process MSAA call
        // (we wait briefly up to 250ms for clean exit so shutdown can NEVER deadlock on a frozen external window!).
        if let Some(eh) = self.event_handle.take() {
            let deadline = Instant::now() + std::time::Duration::from_millis(250);
            while !eh.is_finished() && Instant::now() < deadline {
                thread::sleep(std::time::Duration::from_millis(10));
            }
            if eh.is_finished() {
                let _ = eh.join();
            }
        }
        let raw = self.hwnd_raw.swap(0, Ordering::SeqCst);
        let tid = self.win_tid.swap(0, Ordering::SeqCst);
        if raw != 0 {
            unsafe {
                let posted = PostMessageW(
                    HWND(raw as *mut core::ffi::c_void),
                    WM_HUD_SHUTDOWN,
                    WPARAM(0),
                    LPARAM(0),
                )
                .is_ok();
                if !posted && tid != 0 {
                    let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
                }
            }
        } else if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(h) = self.join_handle.take() {
            let _ = h.join();
        }
        if let Ok(mut slot) = GLOBAL_HUD_CTX.write() {
            *slot = None;
        }
    }
}

impl Drop for FloatingHudRunner {
    fn drop(&mut self) {
        self.stop();
    }
}

unsafe extern "system" fn hud_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_HUD_SHOW => {
            let is_lite = GLOBAL_HUD_CTX
                .read()
                .ok()
                .and_then(|g| g.as_ref().map(|c| c.state.hud_visual_prefs().0))
                .unwrap_or(false);
            HUD_IN_FADEOUT_TIMER.with(|c| *c.borrow_mut() = false);
            unsafe {
                let _ = KillTimer(hwnd, HUD_TIMER_ID);
                if is_lite {
                    // Low-spec fast path: single instant frame, ZERO 60fps animation timer!
                    present_animated_frame(hwnd, 255, 0);
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    let _ = SetTimer(hwnd, HUD_TIMER_ID, 850, None);
                } else {
                    present_animated_frame(hwnd, 200, 4);
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    let _ = SetTimer(hwnd, HUD_TIMER_ID, 15, None);
                }
            }
            LRESULT(0)
        }
        WM_HUD_SHUTDOWN => {
            unsafe {
                let _ = KillTimer(hwnd, HUD_TIMER_ID);
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            CACHED_HUD_DIB.with(|cell| {
                if let Some(old) = cell.borrow_mut().take() {
                    unsafe {
                        let _ = DeleteObject(old.hbm);
                    }
                }
            });
            unsafe {
                let _ = KillTimer(hwnd, HUD_TIMER_ID);
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == HUD_TIMER_ID => {
            let is_lite = GLOBAL_HUD_CTX
                .read()
                .ok()
                .and_then(|g| g.as_ref().map(|c| c.state.hud_visual_prefs().0))
                .unwrap_or(false);

            if is_lite {
                unsafe {
                    let _ = KillTimer(hwnd, HUD_TIMER_ID);
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
                return LRESULT(0);
            }

            let elapsed_ms = GLOBAL_HUD_CTX
                .read()
                .ok()
                .and_then(|g| {
                    g.as_ref()
                        .and_then(|c| c.shown_at.lock().ok().map(|t| t.elapsed().as_millis()))
                })
                .unwrap_or(2000) as f32;

            if elapsed_ms < 120.0 {
                // Smooth cubic-out slide up (+6px -> 0px) + fade in
                let t = (elapsed_ms / 120.0).clamp(0.0, 1.0);
                let ease = 1.0 - (1.0 - t).powi(3);
                let alpha = (ease * 255.0).round() as u8;
                let y_offset = ((1.0 - ease) * 6.0).round() as i32;
                unsafe { present_animated_frame(hwnd, alpha, y_offset) };
            } else if elapsed_ms < 860.0 {
                // Steady hold: draw ONCE and reschedule timer directly to fade-out start (0 wasted wakeups — `BUG-25`)!
                let should_draw = GLOBAL_HUD_CTX
                    .read()
                    .ok()
                    .and_then(|g| {
                        g.as_ref()
                            .map(|c| !c.steady_drawn.swap(true, Ordering::Relaxed))
                    })
                    .unwrap_or(false);
                if should_draw {
                    unsafe { present_animated_frame(hwnd, 255, 0) };
                }
                let sleep_ms = ((860.0 - elapsed_ms).ceil() as u32).clamp(16, 750);
                unsafe {
                    let _ = SetTimer(hwnd, HUD_TIMER_ID, sleep_ms, None);
                }
            } else if elapsed_ms < 1140.0 {
                // Restore smooth 15ms animation cadence for fade-out drift
                let needs_fast = HUD_IN_FADEOUT_TIMER.with(|c| {
                    let prev = *c.borrow();
                    *c.borrow_mut() = true;
                    !prev
                });
                if needs_fast {
                    unsafe {
                        let _ = SetTimer(hwnd, HUD_TIMER_ID, 15, None);
                    }
                }
                // Gentle upward drift (0px -> -4px) + smooth fade out
                let t = ((elapsed_ms - 860.0) / 280.0).clamp(0.0, 1.0);
                let ease = t * t * (3.0 - 2.0 * t);
                let alpha = ((1.0 - ease) * 255.0).round() as u8;
                let y_offset = -(ease * 4.0).round() as i32;
                unsafe { present_animated_frame(hwnd, alpha, y_offset) };
            } else {
                unsafe {
                    let _ = KillTimer(hwnd, HUD_TIMER_ID);
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe fn present_animated_frame(hwnd: HWND, master_alpha: u8, y_offset_96dpi: i32) {
    let Some((vi, method, base_x, base_y, style)) = GLOBAL_HUD_CTX.read().ok().and_then(|g| {
        let c = g.as_ref()?;
        let cfg = c.state.engine_config();
        let (x, y) = unpack_xy(c.target_xy.load(Ordering::Relaxed));
        let (lite_mode, light_theme, accent_id) = c.state.hud_visual_prefs();
        let is_vi = c.state.is_ui_vi();
        Some((
            cfg.vietnamese_enabled,
            cfg.input_method,
            x,
            y,
            HudVisualStyle {
                light_theme,
                accent_id,
                lite_mode,
                is_vi,
            },
        ))
    }) else {
        return;
    };

    let dpi = get_monitor_dpi_at_point(base_x, base_y);
    let scale = (dpi as f32 / 96.0).clamp(1.0, 2.5);
    let y_offset = ((y_offset_96dpi as f32) * scale).round() as i32;
    let screen_dc = unsafe { GetDC(None) };
    if screen_dc.is_invalid() {
        return;
    }
    let mem_dc = unsafe { CreateCompatibleDC(screen_dc) };
    if mem_dc.is_invalid() {
        unsafe {
            let _ = ReleaseDC(None, screen_dc);
        }
        return;
    }

    let key = HudCacheKey {
        vi,
        method_discriminant: method_id(method),
        dpi,
        style,
    };

    // Reuse cached GDI `HBITMAP` across all fade frames instead of calling `CreateDIBSection` 30x/sec (`BUG-25`)!
    let dib_info: Option<(HBITMAP, i32, i32)> = CACHED_HUD_DIB.with(|cell| {
        let mut slot = cell.borrow_mut();
        if let Some(ref cached) = *slot
            && cached.key == key
        {
            return Some((cached.hbm, cached.width, cached.height));
        }

        let frame = render_or_get_cached_hud(vi, method, dpi, style);
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: frame.width,
                biHeight: -frame.height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits_ptr: *mut core::ffi::c_void = core::ptr::null_mut();
        let Ok(dib) =
            (unsafe { CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0) })
        else {
            return None;
        };
        if bits_ptr.is_null() {
            unsafe {
                let _ = DeleteObject(dib);
            }
            return None;
        }
        unsafe {
            std::ptr::copy_nonoverlapping(
                frame.pixels.as_ptr(),
                bits_ptr as *mut u32,
                frame.pixels.len(),
            );
        }
        if let Some(old) = slot.replace(CachedHudDib {
            key,
            hbm: dib,
            width: frame.width,
            height: frame.height,
        }) {
            unsafe {
                let _ = DeleteObject(old.hbm);
            }
        }
        Some((dib, frame.width, frame.height))
    });

    if let Some((dib, width, height)) = dib_info {
        let old_obj = unsafe { SelectObject(mem_dc, dib) };
        let pt_dst = POINT {
            x: base_x,
            y: base_y + y_offset,
        };
        let size = SIZE {
            cx: width,
            cy: height,
        };
        let pt_src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: master_alpha,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };

        unsafe {
            let _ = UpdateLayeredWindow(
                hwnd,
                screen_dc,
                Some(&pt_dst),
                Some(&size),
                mem_dc,
                Some(&pt_src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            let _ = SelectObject(mem_dc, old_obj);
        }
    }

    unsafe {
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);
    }
}

fn method_id(m: InputMethod) -> u8 {
    match m {
        InputMethod::Telex => 0,
        InputMethod::SimpleTelex => 1,
        InputMethod::Vni => 2,
        InputMethod::Viqr => 3,
        InputMethod::Custom => 4,
    }
}

/// Renders (or fetches from memory cache) a HUD frame for `dpi` and visual style.
pub fn render_or_get_cached_hud(
    vi: bool,
    method: InputMethod,
    dpi: i32,
    style: HudVisualStyle,
) -> RenderedHudFrame {
    let key = HudCacheKey {
        vi,
        method_discriminant: method_id(method),
        dpi,
        style,
    };
    let cache = HUD_SURFACE_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some(hit) = guard.get(&key)
    {
        return hit.clone();
    }

    let rendered = render_hud_styled(vi, method, dpi, style);
    if let Ok(mut guard) = cache.lock() {
        // Bound cache growth if user cycles many accents/themes
        if guard.len() > 64 {
            guard.clear();
        }
        guard.insert(key, rendered.clone());
    }
    rendered
}

struct HudAccentPalette {
    primary: (f32, f32, f32),
    highlight: (f32, f32, f32),
    sub_dark: (f32, f32, f32),
    sub_light: (f32, f32, f32),
}

/// Accent RGB palette for the 5 MinKey accents (all primary badge fills satisfy WCAG AA >= 4.5:1).
fn accent_palette(accent_id: u8) -> HudAccentPalette {
    match accent_id {
        1 => HudAccentPalette {
            // Studio Indigo (#4F46E5 — 6.29:1 vs white)
            primary: (79.0, 70.0, 229.0),
            highlight: (129.0, 140.0, 248.0),
            sub_dark: (165.0, 180.0, 252.0),
            sub_light: (67.0, 56.0, 202.0),
        },
        2 => HudAccentPalette {
            // Emerald Jade (#047857 — 5.48:1 vs white)
            primary: (4.0, 120.0, 87.0),
            highlight: (52.0, 211.0, 153.0),
            sub_dark: (110.0, 231.0, 183.0),
            sub_light: (15.0, 118.0, 110.0),
        },
        3 => HudAccentPalette {
            // Warm Amber (#B45309 — 5.04:1 vs white)
            primary: (180.0, 83.0, 9.0),
            highlight: (245.0, 158.0, 11.0),
            sub_dark: (252.0, 211.0, 77.0),
            sub_light: (146.0, 64.0, 14.0),
        },
        4 => HudAccentPalette {
            // Coral Rose (#BE123C — 6.60:1 vs white)
            primary: (190.0, 18.0, 60.0),
            highlight: (244.0, 63.0, 94.0),
            sub_dark: (253.0, 164.0, 175.0),
            sub_light: (159.0, 18.0, 57.0),
        },
        _ => HudAccentPalette {
            // Cobalt Sapphire (#2E5ED6 — 5.70:1 vs white) + Soft Periwinkle (#7B8CDE)
            primary: (46.0, 94.0, 214.0),
            highlight: (123.0, 140.0, 222.0),
            sub_dark: (152.0, 178.0, 250.0),
            sub_light: (37.0, 79.0, 188.0),
        },
    }
}

fn srgb_to_linear_u8(c: f32) -> f32 {
    let s = (c / 255.0).clamp(0.0, 1.0);
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

fn rgb_contrast_ratio(a: (f32, f32, f32), b: (f32, f32, f32)) -> f32 {
    let lum = |c: (f32, f32, f32)| {
        0.2126 * srgb_to_linear_u8(c.0)
            + 0.7152 * srgb_to_linear_u8(c.1)
            + 0.0722 * srgb_to_linear_u8(c.2)
    };
    let la = lum(a);
    let lb = lum(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

fn best_monogram_ink(bg: (f32, f32, f32)) -> (f32, f32, f32) {
    let white = (255.0, 255.0, 255.0);
    let dark = (17.0, 18.0, 20.0);
    if rgb_contrast_ratio(white, bg) >= rgb_contrast_ratio(dark, bg) {
        white
    } else {
        dark
    }
}

/// Renders the Sequoia Floating Caret HUD synced with Dark/Light theme, Accent, and Lite performance mode.
pub fn render_hud_styled(
    vi: bool,
    method: InputMethod,
    dpi: i32,
    style: HudVisualStyle,
) -> RenderedHudFrame {
    let scale = (dpi as f32 / 96.0).clamp(1.0, 2.5);
    let w = ((BASE_HUD_W as f32) * scale).round() as usize;
    let h = ((BASE_HUD_H as f32) * scale).round() as usize;

    // Lite mode uses 2x SSAA (4x faster raster) vs 4x SSAA in Quality mode.
    let ss: usize = if style.lite_mode { 2 } else { 4 };
    let sw = w * ss;
    let sh = h * ss;
    let s = scale * (ss as f32);

    let (primary_mask, sub_mask) =
        unsafe { rasterize_truetype_masks(sw, sh, s, vi, method, style.is_vi) };

    let mut pixels = vec![0u32; w * h];

    let card_cx = (BASE_HUD_W as f32) * 0.5 * scale;
    let card_cy = ((BASE_HUD_H as f32) * 0.5 - 2.0) * scale;
    let card_hw = 75.0 * scale;
    let card_hh = 20.5 * scale;
    let card_r = 12.5 * scale;

    let gem_cx = 37.0 * scale;
    let gem_cy = card_cy;
    let gem_hw = 14.0 * scale;
    let gem_hh = 14.0 * scale;
    let gem_r = 8.0 * scale;

    let dot_cx = 62.5 * scale;
    let dot_cy = card_cy + 8.2 * scale;
    let dot_r = 2.4 * scale;
    let gem_text_split_x = 54.0 * scale;

    let HudAccentPalette {
        primary: (acc_r1, acc_g1, acc_b1),
        highlight: (acc_r2, acc_g2, acc_b2),
        sub_dark: sub_vi_dark,
        sub_light: sub_vi_light,
    } = accent_palette(style.accent_id);

    for py in 0..h {
        for px in 0..w {
            let mut sum_pr = 0.0_f32;
            let mut sum_pg = 0.0_f32;
            let mut sum_pb = 0.0_f32;
            let mut sum_a = 0.0_f32;

            for sy in 0..ss {
                for sx in 0..ss {
                    let fx = px as f32 + (sx as f32 + 0.5) / (ss as f32);
                    let fy = py as f32 + (sy as f32 + 0.5) / (ss as f32);

                    let mut pr = 0.0_f32;
                    let mut pg = 0.0_f32;
                    let mut pb = 0.0_f32;
                    let mut pa = 0.0_f32;

                    let card_d = sdf_round_rect(fx - card_cx, fy - card_cy, card_hw, card_hh, card_r);

                    // Layer A: Subtle ambient elevation shadow (Quality mode only; skipped in Lite mode!)
                    if !style.lite_mode {
                        let shadow_d = sdf_round_rect(
                            fx - card_cx,
                            fy - (card_cy + 3.0 * scale),
                            card_hw - 1.5 * scale,
                            card_hh - 1.5 * scale,
                            card_r,
                        );
                        let norm = (shadow_d.max(0.0)) / (7.5 * scale);
                        if norm < 2.1 {
                            let strength = if style.light_theme { 0.16 } else { 0.34 };
                            let sh_alpha = (-norm * norm * 2.2).exp()
                                * (1.0 - (norm / 2.1).powi(2)).max(0.0)
                                * strength;
                            blend_over(&mut pr, &mut pg, &mut pb, &mut pa, 8.0, 12.0, 22.0, sh_alpha);
                        }
                    }

                    // Layer B: Crafted Studio Card Surface (Neutral Graphite Dark / Warm Porcelain Light)
                    if card_d <= 0.0 {
                        let v = ((fy - (card_cy - card_hh)) / (2.0 * card_hh)).clamp(0.0, 1.0);
                        let (br, bg, bb, ba) = if style.light_theme {
                            if style.lite_mode {
                                (255.0, 255.0, 255.0, 1.0)
                            } else {
                                (
                                    255.0 - 4.0 * v,
                                    255.0 - 5.0 * v,
                                    254.0 - 7.0 * v,
                                    0.98,
                                )
                            }
                        } else if style.lite_mode {
                            (24.0, 25.0, 28.0, 1.0)
                        } else {
                            (
                                28.0 * (1.0 - v) + 21.0 * v,
                                29.0 * (1.0 - v) + 22.0 * v,
                                32.0 * (1.0 - v) + 25.0 * v,
                                0.97,
                            )
                        };
                        blend_over(&mut pr, &mut pg, &mut pb, &mut pa, br, bg, bb, ba);

                        // Layer C: Crisp 1px Hairline Border
                        let border_w = 1.05 * scale;
                        if card_d > -border_w {
                            let rim_t = ((card_d + border_w) / border_w).clamp(0.0, 1.0);
                            let (rr, rg, rb, ra) = if style.light_theme {
                                if vi {
                                    (acc_r1, acc_g1, acc_b1, 0.28 * rim_t)
                                } else {
                                    (24.0, 24.0, 27.0, 0.12 * rim_t)
                                }
                            } else if vi {
                                (acc_r2, acc_g2, acc_b2, 0.34 * rim_t)
                            } else {
                                (255.0, 255.0, 255.0, 0.12 * rim_t)
                            };
                            blend_over(&mut pr, &mut pg, &mut pb, &mut pa, rr, rg, rb, ra);
                        }

                        // Layer D: Left Squircle Badge (`V` solid accent / `E` tactile neutral)
                        let gem_d = sdf_round_rect(fx - gem_cx, fy - gem_cy, gem_hw, gem_hh, gem_r);
                        if gem_d <= 0.0 {
                            let (gr, gg, gb) = if vi {
                                (acc_r1, acc_g1, acc_b1)
                            } else if style.light_theme {
                                (236.0, 235.0, 231.0)
                            } else {
                                (43.0, 45.0, 50.0)
                            };
                            blend_over(&mut pr, &mut pg, &mut pb, &mut pa, gr, gg, gb, 1.0);
                        }

                        // Layer E: Crisp Status Dot
                        let dd = (fx - dot_cx).hypot(fy - dot_cy) - dot_r;
                        if dd <= 0.0 {
                            let (dr, dg, db) = if vi {
                                (16.0, 185.0, 129.0) // Clean Emerald
                            } else if style.light_theme {
                                (161.0, 161.0, 170.0)
                            } else {
                                (113.0, 113.0, 122.0)
                            };
                            blend_over(&mut pr, &mut pg, &mut pb, &mut pa, dr, dg, db, 1.0);
                        }
                    }

                    // Layer F: TrueType Text Masks (gem monogram vs title & subtitle)
                    let s_idx = (py * ss + sy) * sw + (px * ss + sx);
                    let m_pri = f32::from(primary_mask[s_idx]) / 255.0;
                    if m_pri > 0.004 {
                        let (tr, tg, tb) = if fx < gem_text_split_x {
                            // Gem monogram (`V`/`E`) — automatic WCAG AA ink on any accent or neutral badge
                            let gem_bg = if vi {
                                (acc_r1, acc_g1, acc_b1)
                            } else if style.light_theme {
                                (236.0, 235.0, 231.0)
                            } else {
                                (43.0, 45.0, 50.0)
                            };
                            best_monogram_ink(gem_bg)
                        } else if style.light_theme {
                            (17.0, 24.0, 39.0)
                        } else {
                            (243.0, 245.0, 248.0)
                        };
                        blend_over(&mut pr, &mut pg, &mut pb, &mut pa, tr, tg, tb, m_pri);
                    }

                    let m_sub = f32::from(sub_mask[s_idx]) / 255.0;
                    if m_sub > 0.004 {
                        let (sr, sg, sb) = if vi {
                            if style.light_theme {
                                sub_vi_light
                            } else {
                                sub_vi_dark
                            }
                        } else if style.light_theme {
                            (100.0, 116.0, 139.0)
                        } else {
                            (155.0, 166.0, 184.0)
                        };
                        blend_over(&mut pr, &mut pg, &mut pb, &mut pa, sr, sg, sb, m_sub * 0.96);
                    }

                    sum_pr += pr;
                    sum_pg += pg;
                    sum_pb += pb;
                    sum_a += pa;
                }
            }

            let inv = 1.0 / ((ss * ss) as f32);
            let out_a = ((sum_a * inv) * 255.0).round().clamp(0.0, 255.0) as u32;
            let out_r = ((sum_pr * inv) * 255.0).round().clamp(0.0, 255.0) as u32;
            let out_g = ((sum_pg * inv) * 255.0).round().clamp(0.0, 255.0) as u32;
            let out_b = ((sum_pb * inv) * 255.0).round().clamp(0.0, 255.0) as u32;
            pixels[py * w + px] = (out_a << 24) | (out_r << 16) | (out_g << 8) | out_b;
        }
    }

    RenderedHudFrame {
        width: w as i32,
        height: h as i32,
        pixels,
    }
}

#[inline]
fn sdf_round_rect(px: f32, py: f32, half_w: f32, half_h: f32, r: f32) -> f32 {
    let qx = px.abs() - (half_w - r);
    let qy = py.abs() - (half_h - r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

/// Premultiplied Porter-Duff `source OVER dest` in `[0..255]` color * `[0..1]` alpha space.
#[inline]
#[allow(clippy::too_many_arguments)]
fn blend_over(
    dst_pr: &mut f32,
    dst_pg: &mut f32,
    dst_pb: &mut f32,
    dst_a: &mut f32,
    src_r: f32,
    src_g: f32,
    src_b: f32,
    src_a: f32,
) {
    let sa = src_a.clamp(0.0, 1.0);
    let inv = 1.0 - sa;
    *dst_pr = (*dst_pr * inv) + (src_r / 255.0) * sa;
    *dst_pg = (*dst_pg * inv) + (src_g / 255.0) * sa;
    *dst_pb = (*dst_pb * inv) + (src_b / 255.0) * sa;
    *dst_a = (*dst_a * inv) + sa;
}

/// Rasterizes crisp 4x supersampled grayscale TrueType masks using Windows 11 `Segoe UI Variable Display`
/// (with automatic GDI fallback to `Segoe UI`).
unsafe fn rasterize_truetype_masks(
    sw: usize,
    sh: usize,
    s: f32,
    vi: bool,
    method: InputMethod,
    ui_is_vi: bool,
) -> (Vec<u8>, Vec<u8>) {
    let primary_mask = unsafe {
        render_single_mask_pass(sw, sh, |hdc| {
            let font_gem = create_ui_font(-(15.0 * s).round() as i32, FW_BOLD.0 as i32);
            let font_title = create_ui_font(-(13.5 * s).round() as i32, FW_SEMIBOLD.0 as i32);

            let card_cy = ((BASE_HUD_H as f32) * 0.5 - 2.0) * s;

            // 1. Gem Monogram (`V` or `E`) centered inside the 28x28 gem at `(37*s, card_cy)`
            let old = SelectObject(hdc, font_gem);
            let mono = if vi { "V" } else { "E" };
            let mut mono_w: Vec<u16> = mono.encode_utf16().collect();
            let mut rc_gem = RECT {
                left: (23.0 * s).round() as i32,
                top: (card_cy - 14.0 * s).round() as i32,
                right: (51.0 * s).round() as i32,
                bottom: (card_cy + 14.0 * s).round() as i32,
            };
            // Center horizontally (`DT_CENTER = 1`) + vertically
            let _ = DrawTextW(
                hdc,
                &mut mono_w,
                &mut rc_gem,
                windows::Win32::Graphics::Gdi::DRAW_TEXT_FORMAT(1)
                    | DT_VCENTER
                    | DT_SINGLELINE
                    | DT_NOCLIP
                    | DT_NOPREFIX,
            );

            // 2. Title (`Tiếng Việt` / `Vietnamese` or `English`)
            let _ = SelectObject(hdc, font_title);
            let title = if vi {
                if ui_is_vi { "Tiếng Việt" } else { "Vietnamese" }
            } else {
                "English"
            };
            let mut title_w: Vec<u16> = title.encode_utf16().collect();
            let mut rc_title = RECT {
                left: (58.5 * s).round() as i32,
                top: (card_cy - 15.5 * s).round() as i32,
                right: (164.0 * s).round() as i32,
                bottom: (card_cy + 1.5 * s).round() as i32,
            };
            let _ = DrawTextW(
                hdc,
                &mut title_w,
                &mut rc_title,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOCLIP | DT_NOPREFIX,
            );

            let _ = SelectObject(hdc, old);
            let _ = DeleteObject(font_gem);
            let _ = DeleteObject(font_title);
        })
    };

    let sub_mask = unsafe {
        render_single_mask_pass(sw, sh, |hdc| {
            let font_sub = create_ui_font(-(10.5 * s).round() as i32, FW_MEDIUM.0 as i32);
            let old = SelectObject(hdc, font_sub);
            let card_cy = ((BASE_HUD_H as f32) * 0.5 - 2.0) * s;

            let sub_label = if !vi {
                if ui_is_vi { "Tạm tắt dấu" } else { "IME Paused" }
            } else if ui_is_vi {
                match method {
                    InputMethod::Telex => "Kiểu gõ Telex",
                    InputMethod::SimpleTelex => "Simple Telex",
                    InputMethod::Vni => "Kiểu gõ VNI",
                    InputMethod::Viqr => "Kiểu gõ VIQR",
                    InputMethod::Custom => "Kiểu gõ Custom",
                }
            } else {
                match method {
                    InputMethod::Telex => "Telex Mode",
                    InputMethod::SimpleTelex => "Simple Telex",
                    InputMethod::Vni => "VNI Mode",
                    InputMethod::Viqr => "VIQR Mode",
                    InputMethod::Custom => "Custom Keymap",
                }
            };
            let mut sub_w: Vec<u16> = sub_label.encode_utf16().collect();
            let mut rc_sub = RECT {
                left: (69.0 * s).round() as i32,
                top: (card_cy + 0.5 * s).round() as i32,
                right: (164.0 * s).round() as i32,
                bottom: (card_cy + 16.0 * s).round() as i32,
            };
            let _ = DrawTextW(
                hdc,
                &mut sub_w,
                &mut rc_sub,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOCLIP | DT_NOPREFIX,
            );

            let _ = SelectObject(hdc, old);
            let _ = DeleteObject(font_sub);
        })
    };

    (primary_mask, sub_mask)
}

unsafe fn create_ui_font(height_px: i32, weight: i32) -> windows::Win32::Graphics::Gdi::HFONT {
    let face_name = if is_segoe_variable_installed() {
        "Segoe UI Variable Display\0"
    } else {
        "Segoe UI\0"
    };
    let face: Vec<u16> = face_name.encode_utf16().collect();
    unsafe {
        CreateFontW(
            height_px,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            OUT_TT_PRECIS.0 as u32,
            CLIP_DEFAULT_PRECIS.0 as u32,
            ANTIALIASED_QUALITY.0 as u32,
            (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
            PCWSTR(face.as_ptr()),
        )
    }
}

unsafe fn render_single_mask_pass<F: FnOnce(windows::Win32::Graphics::Gdi::HDC)>(
    sw: usize,
    sh: usize,
    draw_fn: F,
) -> Vec<u8> {
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: sw as i32,
            biHeight: -(sh as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let screen_dc = unsafe { GetDC(None) };
    let mem_dc = unsafe { CreateCompatibleDC(screen_dc) };
    let mut bits_ptr: *mut core::ffi::c_void = core::ptr::null_mut();
    let mut out = vec![0u8; sw * sh];

    if let Ok(dib) =
        unsafe { CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0) }
    {
        if !bits_ptr.is_null() {
            let old_bmp = unsafe { SelectObject(mem_dc, dib) };
            unsafe {
                let _ = SetBkMode(mem_dc, TRANSPARENT);
                let _ = SetTextColor(mem_dc, COLORREF(0x00FF_FFFF));
            }

            draw_fn(mem_dc);

            let raw_u32 = unsafe { std::slice::from_raw_parts(bits_ptr as *const u32, sw * sh) };
            for (idx, &px) in raw_u32.iter().enumerate() {
                let r = (px >> 16) & 0xFF;
                let g = (px >> 8) & 0xFF;
                let b = px & 0xFF;
                out[idx] = ((r + g * 2 + b) / 4) as u8;
            }

            unsafe {
                let _ = SelectObject(mem_dc, old_bmp);
            }
        }
        unsafe {
            let _ = DeleteObject(dib);
        }
    }

    unsafe {
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hud_palette_wcag_aa_contrast_all_accents() {
        let dark_card = (24.0, 25.0, 28.0);
        let light_card = (255.0, 255.0, 255.0);
        for accent_id in 0..=4u8 {
            let pal = accent_palette(accent_id);
            let ink = best_monogram_ink(pal.primary);
            assert!(
                rgb_contrast_ratio(ink, pal.primary) >= 4.5,
                "HUD VI monogram contrast failed for accent_id={accent_id} ({:.2})",
                rgb_contrast_ratio(ink, pal.primary)
            );
            assert!(
                rgb_contrast_ratio(pal.sub_dark, dark_card) >= 4.5,
                "HUD dark subtitle contrast failed for accent_id={accent_id} ({:.2})",
                rgb_contrast_ratio(pal.sub_dark, dark_card)
            );
            assert!(
                rgb_contrast_ratio(pal.sub_light, light_card) >= 4.5,
                "HUD light subtitle contrast failed for accent_id={accent_id} ({:.2})",
                rgb_contrast_ratio(pal.sub_light, light_card)
            );
        }
        // EN neutral gem badges (light and dark)
        for bg in [(236.0, 235.0, 231.0), (43.0, 45.0, 50.0)] {
            let ink = best_monogram_ink(bg);
            assert!(rgb_contrast_ratio(ink, bg) >= 7.0);
        }
    }
}
