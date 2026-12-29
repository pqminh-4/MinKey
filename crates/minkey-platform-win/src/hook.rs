use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, RwLock, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use minkey_core::{KeyAction, SnippetContext};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL,
    TOKEN_QUERY, TokenIntegrityLevel,
};
use windows::Win32::System::Diagnostics::Debug::Beep;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThread, GetCurrentThreadId, OpenProcess, OpenProcessToken,
    PROCESS_QUERY_LIMITED_INFORMATION, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL,
    THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, GetKeyboardLayout, HKL, INPUT, INPUT_0, INPUT_KEYBOARD,
    KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_CAPITAL, VK_CONTROL,
    VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_NONAME, VK_NUMLOCK, VK_RCONTROL,
    VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::Input::{
    GetRawInputData, GetRegisteredRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE,
    RAWINPUTHEADER, RID_INPUT, RIDEV_INPUTSINK, RIM_TYPEKEYBOARD, RegisterRawInputDevices,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GUITHREADINFO, GetForegroundWindow, GetGUIThreadInfo, GetMessageW, GetWindowThreadProcessId,
    HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, KillTimer, LLKHF_EXTENDED, LLKHF_INJECTED, MSG,
    PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PM_NOREMOVE, PeekMessageW, PostMessageW,
    PostQuitMessage, PostThreadMessageW, RI_KEY_BREAK, RegisterClassW, SetTimer, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, UnregisterClassW, WH_KEYBOARD_LL, WH_MOUSE_LL,
    WINDOW_STYLE, WM_APP, WM_DESTROY, WM_INPUT, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN,
    WM_MBUTTONDOWN, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_POWERBROADCAST, WM_QUIT,
    WM_RBUTTONDOWN, WM_SETTINGCHANGE, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER, WM_WTSSESSION_CHANGE,
    WM_XBUTTONDOWN, WNDCLASSW, WS_EX_TOOLWINDOW, WTS_CONSOLE_CONNECT, WTS_REMOTE_CONNECT,
    WTS_SESSION_UNLOCK,
};
use windows::core::PCWSTR;

use crate::app_watcher::recheck_foreground_app;
use crate::clipboard::read_cached_clipboard_text;
use crate::injector::{MINKEY_EXTRA_INFO, inject_replacement_with_context};
use crate::state::{InputWindowContext, PlatformEvent, SharedState};
use crate::system_perf::query_windows_apps_use_light_theme;
use crate::vk_mapper::{
    MappedKey, ModifierSnapshot, is_alt_vk, is_ctrl_vk, is_shift_vk, map_virtual_key_for_layout,
};

const WM_HOOK_REINSTALL: u32 = WM_APP + 401;
const WM_WATCHDOG_SHUTDOWN: u32 = WM_APP + 402;
const WM_WATCHDOG_RECLAIM_RAW_KBD: u32 = WM_APP + 403;
const WATCHDOG_RAW_CHECK_TIMER_ID: usize = 0x4D4B_0001;
const WATCHDOG_RAW_CHECK_INTERVAL_MS: u32 = 5_000;

const REINSTALL_REASON_MANUAL: usize = 0;
const REINSTALL_REASON_WATCHDOG: usize = 1;
const REINSTALL_REASON_UNLOCK: usize = 2;
const REINSTALL_REASON_RESUME: usize = 3;

/// Grace window (ms) to trust `PHYS_MOD_MASK` when OS `GetAsyncKeyState` already reported UP
/// during super-fast touch typing (e.g. releasing `Shift` milliseconds before `WH_KEYBOARD_LL`
/// processes the following letter). Anything older than this with OS=UP is treated as a dropped
/// `WM_KEYUP` (Win+L, Ctrl+Alt+Del, UAC) and self-healed immediately!
pub const STALE_MODIFIER_GRACE_MS: u64 = 120;

const WATCHDOG_HOOK_SILENCE_MS: u64 = 1500;
const WATCHDOG_REINSTALL_COOLDOWN_MS: u64 = 5000;

static GLOBAL_HOOK_STATE: RwLock<Option<Arc<SharedState>>> = RwLock::new(None);
static HOOK_THREAD_ID_GLOBAL: AtomicU32 = AtomicU32::new(0);
static MOUSE_HOOK_THREAD_ID_GLOBAL: AtomicU32 = AtomicU32::new(0);
static MONOTONIC_ORIGIN: OnceLock<Instant> = OnceLock::new();

/// Monotonic lock-free click sequence incremented by the dedicated `WH_MOUSE_LL` thread on every
/// mouse/touchpad/touch/pen button press (immune to `winit`'s process-wide `RegisterRawInputDevices` override!).
static MOUSE_CLICK_SEQ: AtomicU64 = AtomicU64::new(0);

/// Returns the current monotonic mouse/touch click sequence number (lock-free O(1)).
#[inline]
pub fn current_mouse_click_seq() -> u64 {
    MOUSE_CLICK_SEQ.load(Ordering::Acquire)
}

/// Tracks whether `Ctrl + Shift` / `Alt + Shift` was pressed cleanly without any intervening third key or mouse event.
static CTRL_SHIFT_ARMED: AtomicBool = AtomicBool::new(false);
static ALT_SHIFT_ARMED: AtomicBool = AtomicBool::new(false);
/// Prevents OS key auto-repeat from strobing hotkeys and tracks swallowed VK so its matching KEYUP is suppressed (`BUG-31`).
static ALT_Z_HELD: AtomicBool = AtomicBool::new(false);
static AI_HOTKEY_HELD: AtomicBool = AtomicBool::new(false);
static QUICK_CONVERT_HELD: AtomicBool = AtomicBool::new(false);
static VI_CUSTOM_HOTKEY_HELD: AtomicBool = AtomicBool::new(false);
static SWALLOWED_HOTKEY_VK: AtomicU32 = AtomicU32::new(0);

thread_local! {
    static WATCHDOG_WTS_REGISTERED: Cell<bool> = const { Cell::new(false) };
}

/// Plays a subtle, non-blocking two-tone audio cue off-hook when VI/EN toggles (`FEAT-08`).
fn play_switch_sound_async(state: &SharedState, vietnamese: bool) {
    if !state.is_sound_feedback_enabled() {
        return;
    }
    let freq = if vietnamese { 920 } else { 580 };
    let _ = thread::Builder::new()
        .name("minkey-beep".to_string())
        .spawn(move || unsafe {
            let _ = Beep(freq, 32);
        });
}

/// Watchdog heartbeats (monotonic ms, >= 1 once initialized).
static LAST_LL_HOOK_MS: AtomicU64 = AtomicU64::new(0);
static LAST_REINSTALL_MS: AtomicU64 = AtomicU64::new(0);
static CONSECUTIVE_MISSED_KEYS: AtomicU32 = AtomicU32::new(0);

/// Deterministic bitmask of physically held modifier keys tracked on the hook thread
/// (reconciled continuously against `GetAsyncKeyState` so missed keyups can NEVER stick!).
pub const MOD_LSHIFT: u8 = 1 << 0;
pub const MOD_RSHIFT: u8 = 1 << 1;
pub const MOD_LCTRL: u8 = 1 << 2;
pub const MOD_RCTRL: u8 = 1 << 3;
pub const MOD_LALT: u8 = 1 << 4;
pub const MOD_RALT: u8 = 1 << 5;
pub const MOD_LWIN: u8 = 1 << 6;
pub const MOD_RWIN: u8 = 1 << 7;

static PHYS_MOD_MASK: AtomicU8 = AtomicU8::new(0);
static MOD_DOWN_MS: [AtomicU64; 8] = [
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
];

fn monotonic_ms() -> u64 {
    MONOTONIC_ORIGIN
        .get_or_init(Instant::now)
        .elapsed()
        .as_millis() as u64
        + 1
}

fn modifier_bit_index(vk: u32) -> Option<usize> {
    match VIRTUAL_KEY(vk as u16) {
        VK_LSHIFT => Some(0),
        VK_RSHIFT => Some(1),
        VK_LCONTROL => Some(2),
        VK_RCONTROL => Some(3),
        VK_LMENU => Some(4),
        VK_RMENU => Some(5),
        VK_LWIN => Some(6),
        VK_RWIN => Some(7),
        _ => None,
    }
}

fn modifier_bit_for_vk(vk: u32) -> u8 {
    modifier_bit_index(vk).map_or(0, |idx| 1u8 << idx)
}

#[inline]
unsafe fn is_vk_down(vk: VIRTUAL_KEY) -> bool {
    (unsafe { GetAsyncKeyState(i32::from(vk.0)) } as u16 & 0x8000) != 0
}

fn query_os_specific_modifier_mask() -> u8 {
    unsafe {
        let mut mask = 0u8;
        if is_vk_down(VK_LSHIFT) {
            mask |= MOD_LSHIFT;
        }
        if is_vk_down(VK_RSHIFT) {
            mask |= MOD_RSHIFT;
        }
        if is_vk_down(VK_LCONTROL) {
            mask |= MOD_LCTRL;
        }
        if is_vk_down(VK_RCONTROL) {
            mask |= MOD_RCTRL;
        }
        if is_vk_down(VK_LMENU) {
            mask |= MOD_LALT;
        }
        if is_vk_down(VK_RMENU) {
            mask |= MOD_RALT;
        }
        if is_vk_down(VK_LWIN) {
            mask |= MOD_LWIN;
        }
        if is_vk_down(VK_RWIN) {
            mask |= MOD_RWIN;
        }
        mask
    }
}

/// Pure reconciliation logic uniting hook-tracked `phys_mask` with live OS `os_down_mask`.
///
/// - If OS reports a modifier DOWN (`os_down_mask`), it is always active.
/// - If `phys_mask` has a bit set while OS reports it UP, keep it ONLY within `grace_ms`
///   of its `WM_KEYDOWN` timestamp (fast touch-typing chord race); otherwise self-heal by
///   clearing that stale bit (missed `WM_KEYUP` from `Win+L`, `Ctrl+Alt+Del`, UAC, RDP).
///
/// Returns `(effective_mask, stale_bits_to_clear)`.
pub fn reconcile_modifier_mask(
    phys_mask: u8,
    os_down_mask: u8,
    down_timestamps: &[u64; 8],
    now_ms: u64,
    grace_ms: u64,
) -> (u8, u8) {
    let mut kept_phys = 0u8;
    let mut cleared = 0u8;

    for (idx, &pressed_at) in down_timestamps.iter().enumerate() {
        let bit = 1u8 << idx;
        if (phys_mask & bit) != 0 {
            let within_grace =
                grace_ms > 0 && pressed_at > 0 && now_ms.saturating_sub(pressed_at) <= grace_ms;
            if (os_down_mask & bit) != 0 || within_grace {
                kept_phys |= bit;
            } else {
                cleared |= bit;
            }
        }
    }

    (kept_phys | os_down_mask, cleared)
}

/// Immediately reconciles `PHYS_MOD_MASK` with live OS state (`grace_ms = 0`) and clears
/// transient hotkey latches. Called on foreground switches, session unlock, power resume,
/// and hook reinstall so dropped keyups can NEVER permanently break Vietnamese typing.
pub fn reconcile_modifier_state_from_os() {
    let os_mask = query_os_specific_modifier_mask();
    let prev = PHYS_MOD_MASK.load(Ordering::Relaxed);
    let stale = prev & !os_mask;
    if stale != 0 {
        PHYS_MOD_MASK.fetch_and(!stale, Ordering::Relaxed);
        for (idx, slot) in MOD_DOWN_MS.iter().enumerate() {
            if (stale & (1u8 << idx)) != 0 {
                slot.store(0, Ordering::Relaxed);
            }
        }
    }
    CTRL_SHIFT_ARMED.store(false, Ordering::Relaxed);
    ALT_SHIFT_ARMED.store(false, Ordering::Relaxed);
    ALT_Z_HELD.store(false, Ordering::Relaxed);
    VI_CUSTOM_HOTKEY_HELD.store(false, Ordering::Relaxed);
    AI_HOTKEY_HELD.store(false, Ordering::Relaxed);
    QUICK_CONVERT_HELD.store(false, Ordering::Relaxed);
    SWALLOWED_HOTKEY_VK.store(0, Ordering::Relaxed);
}

/// Returns `(lshift_phys_down, rshift_phys_down)` from our hook-tracked physical mask
/// (immune to MinKey's own `SendInput(KEYUP)` tagged with `MINKEY_EXTRA_INFO`).
pub(crate) fn is_physical_shift_down() -> (bool, bool) {
    let mask = PHYS_MOD_MASK.load(Ordering::Relaxed);
    ((mask & MOD_LSHIFT) != 0, (mask & MOD_RSHIFT) != 0)
}

fn query_deterministic_modifiers(state: Option<&SharedState>) -> ModifierSnapshot {
    let phys_mask = PHYS_MOD_MASK.load(Ordering::Relaxed);
    let os_mask = query_os_specific_modifier_mask();
    let now_ms = monotonic_ms();

    let mut timestamps = [0u64; 8];
    for (idx, slot) in MOD_DOWN_MS.iter().enumerate() {
        timestamps[idx] = slot.load(Ordering::Relaxed);
    }

    let (effective, cleared) =
        reconcile_modifier_mask(phys_mask, os_mask, &timestamps, now_ms, STALE_MODIFIER_GRACE_MS);

    if cleared != 0 {
        PHYS_MOD_MASK.fetch_and(!cleared, Ordering::Relaxed);
        for (idx, slot) in MOD_DOWN_MS.iter().enumerate() {
            if (cleared & (1u8 << idx)) != 0 {
                slot.store(0, Ordering::Relaxed);
            }
        }
        if let Some(st) = state {
            st.record_stuck_mod_recovery();
        }
    }

    // Also consult generic virtual keys for synthetic/virtual keyboards that don't set L/R side VKs
    let (generic_shift, generic_ctrl, generic_alt, caps_lock, num_lock) = unsafe {
        (
            is_vk_down(VK_SHIFT),
            is_vk_down(VK_CONTROL),
            is_vk_down(VK_MENU),
            (GetKeyState(i32::from(VK_CAPITAL.0)) & 1) != 0,
            (GetKeyState(i32::from(VK_NUMLOCK.0)) & 1) != 0,
        )
    };

    ModifierSnapshot {
        shift: ((effective & (MOD_LSHIFT | MOD_RSHIFT)) != 0) || generic_shift,
        ctrl: ((effective & (MOD_LCTRL | MOD_RCTRL)) != 0) || generic_ctrl,
        alt: ((effective & (MOD_LALT | MOD_RALT)) != 0) || generic_alt,
        win: (effective & (MOD_LWIN | MOD_RWIN)) != 0,
        caps_lock,
        num_lock,
    }
}

/// Emits a harmless `VK_NONAME` mask key so swallowing `Alt + Z` never triggers `SC_KEYMENU` (menu bar focus).
unsafe fn send_menu_mask_key() {
    let inputs = [
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VK_NONAME,
                    wScan: 0,
                    dwFlags: KEYBD_EVENT_FLAGS(0),
                    time: 0,
                    dwExtraInfo: MINKEY_EXTRA_INFO,
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VK_NONAME,
                    wScan: 0,
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: MINKEY_EXTRA_INFO,
                },
            },
        },
    ];
    unsafe {
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

fn post_hook_reinstall(reason_code: usize) {
    let tid = HOOK_THREAD_ID_GLOBAL.load(Ordering::SeqCst);
    if tid != 0 {
        unsafe {
            let _ = PostThreadMessageW(tid, WM_HOOK_REINSTALL, WPARAM(reason_code), LPARAM(0));
        }
    }
    let mtid = MOUSE_HOOK_THREAD_ID_GLOBAL.load(Ordering::SeqCst);
    if mtid != 0 {
        unsafe {
            let _ = PostThreadMessageW(mtid, WM_HOOK_REINSTALL, WPARAM(reason_code), LPARAM(0));
        }
    }
}

fn reinstall_reason_label(code: usize) -> &'static str {
    match code {
        REINSTALL_REASON_WATCHDOG => "watchdog_eviction",
        REINSTALL_REASON_UNLOCK => "session_unlock",
        REINSTALL_REASON_RESUME => "power_resume",
        _ => "manual_refresh",
    }
}

unsafe fn query_token_integrity_rid(token: windows::Win32::Foundation::HANDLE) -> Option<u32> {
    let mut needed = 0u32;
    let _ = unsafe { GetTokenInformation(token, TokenIntegrityLevel, None, 0, &mut needed) };
    if needed == 0 {
        return None;
    }
    let mut buf = vec![0u8; needed as usize];
    if unsafe {
        GetTokenInformation(
            token,
            TokenIntegrityLevel,
            Some(buf.as_mut_ptr().cast()),
            needed,
            &mut needed,
        )
    }
    .is_err()
    {
        return None;
    }
    let label = unsafe { &*(buf.as_ptr() as *const TOKEN_MANDATORY_LABEL) };
    let sid = label.Label.Sid;
    if sid.0.is_null() {
        return None;
    }
    let count_ptr = unsafe { GetSidSubAuthorityCount(sid) };
    if count_ptr.is_null() {
        return None;
    }
    let count = unsafe { *count_ptr };
    if count == 0 {
        return None;
    }
    let rid_ptr = unsafe { GetSidSubAuthority(sid, u32::from(count - 1)) };
    if rid_ptr.is_null() {
        return None;
    }
    Some(unsafe { *rid_ptr })
}

/// Returns `true` if the current foreground window belongs to a process at or below our own
/// Windows Mandatory Integrity Level (`TokenIntegrityLevel` RID comparison — `BUG-24`),
/// so a silent `WH_KEYBOARD_LL` gap is genuinely hook eviction rather than UIPI blocking.
fn is_foreground_same_or_lower_integrity() -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, Some(&mut pid));
        if pid == 0 {
            return false;
        }
        let Ok(fg_proc) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut fg_tok = windows::Win32::Foundation::HANDLE::default();
        let fg_ok = OpenProcessToken(fg_proc, TOKEN_QUERY, &mut fg_tok).is_ok();
        let _ = CloseHandle(fg_proc);
        if !fg_ok {
            return false;
        }
        let fg_rid = query_token_integrity_rid(fg_tok);
        let _ = CloseHandle(fg_tok);

        let mut self_tok = windows::Win32::Foundation::HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut self_tok).is_err() {
            return false;
        }
        let self_rid = query_token_integrity_rid(self_tok);
        let _ = CloseHandle(self_tok);

        matches!((fg_rid, self_rid), (Some(f), Some(s)) if f <= s)
    }
}

/// Non-blocking ~1 µs kernel read of the active foreground window, focused child control (`hwndFocus`),
/// caret owner (`hwndCaret`), and lock-free mouse click sequence.
/// Never calls `SendMessage` and never stalls even if the target application is unresponsive.
#[inline]
unsafe fn query_live_input_context() -> InputWindowContext {
    let click_seq = Some(current_mouse_click_seq());
    let fg = unsafe { GetForegroundWindow() };
    if fg.0.is_null() {
        return InputWindowContext {
            fg_hwnd: 0,
            focus_hwnd: None,
            caret_hwnd: None,
            click_seq,
        };
    }
    let tid = unsafe { GetWindowThreadProcessId(fg, None) };
    if tid == 0 {
        return InputWindowContext {
            fg_hwnd: fg.0 as isize,
            focus_hwnd: None,
            caret_hwnd: None,
            click_seq,
        };
    }
    let mut gui = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetGUIThreadInfo(tid, &mut gui) }.is_ok() {
        InputWindowContext {
            fg_hwnd: fg.0 as isize,
            focus_hwnd: Some(gui.hwndFocus.0 as isize),
            caret_hwnd: Some(gui.hwndCaret.0 as isize),
            click_seq,
        }
    } else {
        InputWindowContext {
            fg_hwnd: fg.0 as isize,
            focus_hwnd: None,
            caret_hwnd: None,
            click_seq,
        }
    }
}

/// Ensures `hwnd` owns the process-wide Raw Input Keyboard (`0x01/0x06`, `RIDEV_INPUTSINK`) registration
/// for hook-eviction watchdog heartbeats, automatically reclaiming it if `winit::EventLoop` overwrote it.
unsafe fn ensure_raw_keyboard_registered(hwnd: HWND) {
    let dev_size = std::mem::size_of::<RAWINPUTDEVICE>() as u32;
    let mut count = 0u32;
    let _ = unsafe { GetRegisteredRawInputDevices(None, &mut count, dev_size) };
    if count > 0 && count <= 64 {
        let mut list = vec![RAWINPUTDEVICE::default(); count as usize];
        let got = unsafe {
            GetRegisteredRawInputDevices(Some(list.as_mut_ptr()), &mut count, dev_size)
        };
        if got != u32::MAX {
            let already_ours = list[..(got as usize)].iter().any(|d| {
                d.usUsagePage == 0x01
                    && d.usUsage == 0x06
                    && d.hwndTarget == hwnd
                    && (d.dwFlags.0 & RIDEV_INPUTSINK.0) != 0
            });
            if already_ours {
                return;
            }
        }
    }

    let raw_kbd = [RAWINPUTDEVICE {
        usUsagePage: 0x01,
        usUsage: 0x06, // Generic Desktop: Keyboard (liveness watchdog only; mouse clicks use lock-free WH_MOUSE_LL)
        dwFlags: RIDEV_INPUTSINK,
        hwndTarget: hwnd,
    }];
    let _ = unsafe { RegisterRawInputDevices(&raw_kbd, dev_size) };
}

/// Manages the dedicated high-priority Win32 `WH_KEYBOARD_LL` thread, the zero-lock `WH_MOUSE_LL`
/// click-sequence thread (immune to `winit` Raw Input takeover), and the companion Raw Keyboard /
/// Session / Power watchdog thread.
pub struct HookRunner {
    thread_id: Arc<AtomicU32>,
    mouse_thread_id: Arc<AtomicU32>,
    watchdog_hwnd: Arc<AtomicIsize>,
    mouse_handle: Option<JoinHandle<()>>,
    watchdog_handle: Option<JoinHandle<()>>,
    join_handle: Option<JoinHandle<()>>,
}

impl HookRunner {
    pub fn start(state: Arc<SharedState>) -> Self {
        PHYS_MOD_MASK.store(0, Ordering::Relaxed);
        for slot in &MOD_DOWN_MS {
            slot.store(0, Ordering::Relaxed);
        }
        CTRL_SHIFT_ARMED.store(false, Ordering::Relaxed);
        ALT_SHIFT_ARMED.store(false, Ordering::Relaxed);
        ALT_Z_HELD.store(false, Ordering::Relaxed);
        VI_CUSTOM_HOTKEY_HELD.store(false, Ordering::Relaxed);
        AI_HOTKEY_HELD.store(false, Ordering::Relaxed);
        QUICK_CONVERT_HELD.store(false, Ordering::Relaxed);
        SWALLOWED_HOTKEY_VK.store(0, Ordering::Relaxed);
        CONSECUTIVE_MISSED_KEYS.store(0, Ordering::Relaxed);
        let now = monotonic_ms();
        LAST_LL_HOOK_MS.store(now, Ordering::Relaxed);
        LAST_REINSTALL_MS.store(now, Ordering::Relaxed);

        if let Ok(mut slot) = GLOBAL_HOOK_STATE.write() {
            *slot = Some(Arc::clone(&state));
        }

        let thread_id = Arc::new(AtomicU32::new(0));
        let tid_clone = Arc::clone(&thread_id);
        let (ready_tx, ready_rx) = mpsc::sync_channel::<()>(1);
        let state_for_hook = Arc::clone(&state);

        let handle = thread::Builder::new()
            .name("minkey-win32-hook".to_string())
            .spawn(move || unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
                let current_tid = GetCurrentThreadId();

                // Force creation of the thread message queue before exposing `thread_id` so
                // `PostThreadMessageW(..., WM_QUIT / WM_HOOK_REINSTALL)` can never race.
                let mut init_msg = MSG::default();
                let _ = PeekMessageW(&mut init_msg, None, 0, 0, PM_NOREMOVE);

                let mut kbd_hook: HHOOK =
                    match SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook_proc), None, 0) {
                        Ok(h) => h,
                        Err(err) => {
                            let _ = ready_tx.send(());
                            state_for_hook.emit(PlatformEvent::HookError {
                                message: format!("Failed to install WH_KEYBOARD_LL: {err}"),
                            });
                            return;
                        }
                    };

                LAST_LL_HOOK_MS.store(monotonic_ms(), Ordering::Relaxed);
                tid_clone.store(current_tid, Ordering::SeqCst);
                HOOK_THREAD_ID_GLOBAL.store(current_tid, Ordering::SeqCst);
                let _ = ready_tx.send(());

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    if msg.message == WM_QUIT {
                        break;
                    }
                    if msg.message == WM_HOOK_REINSTALL {
                        if !kbd_hook.is_invalid() {
                            let _ = UnhookWindowsHookEx(kbd_hook);
                            kbd_hook = HHOOK::default();
                        }
                        match SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook_proc), None, 0) {
                            Ok(new_h) => {
                                kbd_hook = new_h;
                                let now = monotonic_ms();
                                LAST_LL_HOOK_MS.store(now, Ordering::Relaxed);
                                LAST_REINSTALL_MS.store(now, Ordering::Relaxed);
                                CONSECUTIVE_MISSED_KEYS.store(0, Ordering::Relaxed);
                                reconcile_modifier_state_from_os();
                                state_for_hook.reset_word_buffer();
                                let reason = reinstall_reason_label(msg.wParam.0);
                                state_for_hook.record_hook_reinstall(reason);
                            }
                            Err(err) => {
                                state_for_hook.emit(PlatformEvent::HookError {
                                    message: format!("Failed to reinstall WH_KEYBOARD_LL: {err}"),
                                });
                            }
                        }
                        continue;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                HOOK_THREAD_ID_GLOBAL.store(0, Ordering::SeqCst);
                tid_clone.store(0, Ordering::SeqCst);
                if !kbd_hook.is_invalid() {
                    let _ = UnhookWindowsHookEx(kbd_hook);
                }
            })
            .expect("failed to spawn minkey-win32-hook thread");

        let _ = ready_rx.recv();

        // Dedicated zero-lock `WH_MOUSE_LL` thread: returns immediately on `WM_MOUSEMOVE` (~50 ns,
        // zero locks/atomics -> zero cursor stutter) and increments `MOUSE_CLICK_SEQ` on button-down
        // (covers physical mice, Precision Touchpads, touchscreens, pens & side buttons, and cannot
        // be overwritten by `winit::EventLoop`'s process-wide `RegisterRawInputDevices` call!).
        let mouse_thread_id = Arc::new(AtomicU32::new(0));
        let mtid_clone = Arc::clone(&mouse_thread_id);
        let (m_tx, m_rx) = mpsc::sync_channel::<()>(1);

        let mouse_handle = thread::Builder::new()
            .name("minkey-mouse-hook".to_string())
            .spawn(move || unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
                let current_tid = GetCurrentThreadId();

                let mut init_msg = MSG::default();
                let _ = PeekMessageW(&mut init_msg, None, 0, 0, PM_NOREMOVE);

                let mut mouse_hook: HHOOK =
                    SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), None, 0)
                        .unwrap_or_default();

                mtid_clone.store(current_tid, Ordering::SeqCst);
                MOUSE_HOOK_THREAD_ID_GLOBAL.store(current_tid, Ordering::SeqCst);
                let _ = m_tx.send(());

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    if msg.message == WM_QUIT {
                        break;
                    }
                    if msg.message == WM_HOOK_REINSTALL {
                        if !mouse_hook.is_invalid() {
                            let _ = UnhookWindowsHookEx(mouse_hook);
                            mouse_hook = HHOOK::default();
                        }
                        if let Ok(new_h) =
                            SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), None, 0)
                        {
                            mouse_hook = new_h;
                        }
                        continue;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                MOUSE_HOOK_THREAD_ID_GLOBAL.store(0, Ordering::SeqCst);
                mtid_clone.store(0, Ordering::SeqCst);
                if !mouse_hook.is_invalid() {
                    let _ = UnhookWindowsHookEx(mouse_hook);
                }
            })
            .expect("failed to spawn minkey-mouse-hook thread");

        let _ = m_rx.recv();

        // Companion watchdog + non-blocking Raw Keyboard / Session / Power observer thread
        let watchdog_hwnd = Arc::new(AtomicIsize::new(0));
        let wd_hwnd_clone = Arc::clone(&watchdog_hwnd);
        let (wd_tx, wd_rx) = mpsc::sync_channel::<()>(1);

        let watchdog_handle = thread::Builder::new()
            .name("minkey-hook-watchdog".to_string())
            .spawn(move || unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
                let hinstance = GetModuleHandleW(None).unwrap_or_default();
                let class_name: Vec<u16> = "MinKeyHookWatchdogWndClass\0".encode_utf16().collect();

                let wc = WNDCLASSW {
                    lpfnWndProc: Some(watchdog_wnd_proc),
                    hInstance: hinstance.into(),
                    lpszClassName: PCWSTR(class_name.as_ptr()),
                    ..Default::default()
                };
                let _ = RegisterClassW(&wc);

                // Top-level hidden tool window (NOT `HWND_MESSAGE`) so it receives BOTH
                // `WM_INPUT` (`RIDEV_INPUTSINK`), `WM_WTSSESSION_CHANGE`, AND broadcast `WM_POWERBROADCAST`!
                let Ok(hwnd) = CreateWindowExW(
                    WS_EX_TOOLWINDOW,
                    PCWSTR(class_name.as_ptr()),
                    PCWSTR(class_name.as_ptr()),
                    WINDOW_STYLE(0),
                    0,
                    0,
                    0,
                    0,
                    None,
                    None,
                    hinstance,
                    None,
                ) else {
                    let _ = wd_tx.send(());
                    return;
                };

                let wts_ok = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION).is_ok();
                WATCHDOG_WTS_REGISTERED.with(|c| c.set(wts_ok));

                // Register passive non-blocking Raw Input for Keyboard ONLY (detects silent Windows
                // `LowLevelHooksTimeout` eviction), plus a 5s timer to reclaim if `winit` overwrites it!
                ensure_raw_keyboard_registered(hwnd);
                let _ = SetTimer(
                    hwnd,
                    WATCHDOG_RAW_CHECK_TIMER_ID,
                    WATCHDOG_RAW_CHECK_INTERVAL_MS,
                    None,
                );

                wd_hwnd_clone.store(hwnd.0 as isize, Ordering::SeqCst);
                let _ = wd_tx.send(());

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                let _ = UnregisterClassW(PCWSTR(class_name.as_ptr()), hinstance);
            })
            .expect("failed to spawn minkey-hook-watchdog thread");

        let _ = wd_rx.recv();

        Self {
            thread_id,
            mouse_thread_id,
            watchdog_hwnd,
            mouse_handle: Some(mouse_handle),
            watchdog_handle: Some(watchdog_handle),
            join_handle: Some(handle),
        }
    }

    /// Re-claims the process-wide Raw Input Keyboard (`0x01/0x06`, `RIDEV_INPUTSINK`) watchdog
    /// immediately after `winit::EventLoop::new()` finishes overwriting it during UI boot.
    pub fn reclaim_keyboard_watchdog(&self) {
        let wd_raw = self.watchdog_hwnd.load(Ordering::SeqCst);
        if wd_raw != 0 {
            unsafe {
                let _ = PostMessageW(
                    HWND(wd_raw as *mut core::ffi::c_void),
                    WM_WATCHDOG_RECLAIM_RAW_KBD,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    }

    /// Manually refreshes the foreground window state, clears any stale modifier bits,
    /// and cleanly reinstalls `WH_KEYBOARD_LL` & `WH_MOUSE_LL` at the top of the Windows hook chain.
    pub fn request_reinstall(&self) {
        reconcile_modifier_state_from_os();
        if let Ok(guard) = GLOBAL_HOOK_STATE.read()
            && let Some(state) = guard.as_ref()
        {
            recheck_foreground_app(state);
        }
        post_hook_reinstall(REINSTALL_REASON_MANUAL);
    }

    pub fn stop(&mut self) {
        // Unhook both low-level hooks FIRST so keyboard/mouse input is never stalled during shutdown!
        let tid = self.thread_id.swap(0, Ordering::SeqCst);
        HOOK_THREAD_ID_GLOBAL.store(0, Ordering::SeqCst);
        if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        let mtid = self.mouse_thread_id.swap(0, Ordering::SeqCst);
        MOUSE_HOOK_THREAD_ID_GLOBAL.store(0, Ordering::SeqCst);
        if mtid != 0 {
            unsafe {
                let _ = PostThreadMessageW(mtid, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }

        if let Some(handle) = self.join_handle.take() {
            let _ = handle.join();
        }
        if let Some(mh) = self.mouse_handle.take() {
            let _ = mh.join();
        }

        let wd_raw = self.watchdog_hwnd.swap(0, Ordering::SeqCst);
        if wd_raw != 0 {
            unsafe {
                let _ = PostMessageW(
                    HWND(wd_raw as *mut core::ffi::c_void),
                    WM_WATCHDOG_SHUTDOWN,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
        if let Some(wh) = self.watchdog_handle.take() {
            let _ = wh.join();
        }
        if let Ok(mut slot) = GLOBAL_HOOK_STATE.write() {
            *slot = None;
        }
    }
}

impl Drop for HookRunner {
    fn drop(&mut self) {
        self.stop();
    }
}

unsafe extern "system" fn watchdog_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_INPUT => {
            unsafe { handle_raw_input(lparam) };
            LRESULT(0)
        }
        WM_WTSSESSION_CHANGE => {
            let event_code = wparam.0 as u32;
            if matches!(
                event_code,
                WTS_SESSION_UNLOCK | WTS_CONSOLE_CONNECT | WTS_REMOTE_CONNECT
            ) {
                reconcile_modifier_state_from_os();
                if let Ok(guard) = GLOBAL_HOOK_STATE.read()
                    && let Some(state) = guard.as_ref()
                {
                    recheck_foreground_app(state);
                }
                post_hook_reinstall(REINSTALL_REASON_UNLOCK);
            }
            LRESULT(0)
        }
        WM_POWERBROADCAST => {
            let event_code = wparam.0 as u32;
            if matches!(event_code, PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND) {
                reconcile_modifier_state_from_os();
                if let Ok(guard) = GLOBAL_HOOK_STATE.read()
                    && let Some(state) = guard.as_ref()
                {
                    recheck_foreground_app(state);
                }
                post_hook_reinstall(REINSTALL_REASON_RESUME);
            }
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            // Detect Windows 10/11 Dark/Light theme switches (`ImmersiveColorSet`) for `FEAT-09` System Theme!
            let is_theme_change = if lparam.0 == 0 {
                true
            } else {
                let ptr = lparam.0 as *const u16;
                let mut len = 0usize;
                unsafe {
                    while len < 64 && *ptr.add(len) != 0 {
                        len += 1;
                    }
                    let slice = std::slice::from_raw_parts(ptr, len);
                    let text = String::from_utf16_lossy(slice);
                    text.eq_ignore_ascii_case("ImmersiveColorSet")
                }
            };
            if is_theme_change
                && let Ok(guard) = GLOBAL_HOOK_STATE.read()
                && let Some(state) = guard.as_ref()
            {
                let is_light = query_windows_apps_use_light_theme();
                state.emit(PlatformEvent::SystemThemeChanged { is_light });
            }
            LRESULT(0)
        }
        WM_WATCHDOG_RECLAIM_RAW_KBD => {
            unsafe { ensure_raw_keyboard_registered(hwnd) };
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == WATCHDOG_RAW_CHECK_TIMER_ID {
                unsafe { ensure_raw_keyboard_registered(hwnd) };
            }
            LRESULT(0)
        }
        WM_WATCHDOG_SHUTDOWN => {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            // Stop watchdog timer and unregister WTS session notification BEFORE HWND finishes destroying (`BUG-24`)!
            unsafe {
                let _ = KillTimer(hwnd, WATCHDOG_RAW_CHECK_TIMER_ID);
            }
            if WATCHDOG_WTS_REGISTERED.with(|c| c.replace(false)) {
                unsafe {
                    let _ = WTSUnRegisterSessionNotification(hwnd);
                }
            }
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Zero-lock low-level mouse observer: returns in ~50 ns on `WM_MOUSEMOVE` (0 locks, 0 atomics)
/// and atomically increments `MOUSE_CLICK_SEQ` on any button-down event so the next keystroke on
/// `WH_KEYBOARD_LL` resets stale word buffers inside its single `Engine` critical section.
unsafe extern "system" fn mouse_hook_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code == HC_ACTION as i32 {
        let msg = wparam.0 as u32;
        if msg != WM_MOUSEMOVE {
            if matches!(
                msg,
                WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
            ) {
                MOUSE_CLICK_SEQ.fetch_add(1, Ordering::Release);
                CTRL_SHIFT_ARMED.store(false, Ordering::Relaxed);
                ALT_SHIFT_ARMED.store(false, Ordering::Relaxed);
            } else if msg == WM_MOUSEWHEEL || msg == WM_MOUSEHWHEEL {
                CTRL_SHIFT_ARMED.store(false, Ordering::Relaxed);
                ALT_SHIFT_ARMED.store(false, Ordering::Relaxed);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

unsafe fn handle_raw_input(lparam: LPARAM) {
    let mut raw = RAWINPUT::default();
    let mut size = std::mem::size_of::<RAWINPUT>() as u32;
    let header_size = std::mem::size_of::<RAWINPUTHEADER>() as u32;
    let read = unsafe {
        GetRawInputData(
            HRAWINPUT(lparam.0 as *mut core::ffi::c_void),
            RID_INPUT,
            Some((&mut raw as *mut RAWINPUT).cast()),
            &mut size,
            header_size,
        )
    };
    if read == u32::MAX || read < header_size {
        return;
    }

    if raw.header.dwType == RIM_TYPEKEYBOARD.0 {
        // Ignore synthetic `SendInput` events (`hDevice == null`) and key releases
        if raw.header.hDevice.is_invalid() {
            return;
        }
        let kb = unsafe { raw.data.keyboard };
        let is_keyup = (u32::from(kb.Flags) & RI_KEY_BREAK) != 0;
        if is_keyup {
            return;
        }

        let now = monotonic_ms();
        let last_hook = LAST_LL_HOOK_MS.load(Ordering::Relaxed);
        if now.saturating_sub(last_hook) > WATCHDOG_HOOK_SILENCE_MS {
            let misses = CONSECUTIVE_MISSED_KEYS.fetch_add(1, Ordering::Relaxed) + 1;
            let last_reinstall = LAST_REINSTALL_MS.load(Ordering::Relaxed);
            if misses >= 2
                && now.saturating_sub(last_reinstall) >= WATCHDOG_REINSTALL_COOLDOWN_MS
                && is_foreground_same_or_lower_integrity()
            {
                LAST_REINSTALL_MS.store(now, Ordering::Relaxed);
                CONSECUTIVE_MISSED_KEYS.store(0, Ordering::Relaxed);
                if let Ok(guard) = GLOBAL_HOOK_STATE.read()
                    && let Some(state) = guard.as_ref()
                {
                    recheck_foreground_app(state);
                }
                post_hook_reinstall(REINSTALL_REASON_WATCHDOG);
            }
        } else {
            CONSECUTIVE_MISSED_KEYS.store(0, Ordering::Relaxed);
        }
    }
}

unsafe extern "system" fn keyboard_hook_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code < 0 || code != HC_ACTION as i32 {
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }

    let kb = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
    let msg = wparam.0 as u32;
    let is_keydown = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    let is_keyup = msg == WM_KEYUP || msg == WM_SYSKEYUP;
    let vk = kb.vkCode;

    // 1. O(1) bypass for MinKey's own injected events!
    // Never touch locks here — guarantees 0% chance of SendInput re-entrancy deadlock.
    if kb.dwExtraInfo == MINKEY_EXTRA_INFO {
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }

    // External synthetic input (PowerToys, AutoHotkey, OSK, Voice Typing):
    // always reset our active word buffer on non-modifier keydowns so our buffer never desyncs!
    if (kb.flags.0 & LLKHF_INJECTED.0) != 0 {
        if is_keydown
            && modifier_bit_for_vk(vk) == 0
            && let Ok(guard) = GLOBAL_HOOK_STATE.read()
            && let Some(state) = guard.as_ref()
        {
            state.reset_word_buffer();
        }
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }

    // Record hook liveness heartbeat for the self-healing Raw Input Watchdog
    let now_ms = monotonic_ms();
    LAST_LL_HOOK_MS.store(now_ms, Ordering::Relaxed);
    CONSECUTIVE_MISSED_KEYS.store(0, Ordering::Relaxed);

    // Ignore AltGr's synthetic `VK_LCONTROL` (scanCode == 0x21D / extended flag) BEFORE updating
    // `PHYS_MOD_MASK` so AltGr never pollutes `MOD_LCTRL` or arms `Ctrl+Shift` (`BUG-13`)!
    let is_altgr_lctrl = vk == u32::from(VK_LCONTROL.0)
        && (kb.scanCode == 0x21D || (kb.flags.0 & LLKHF_EXTENDED.0) != 0);

    // Update deterministic physical modifier bitmask + timestamp BEFORE reading modifiers
    if !is_altgr_lctrl
        && let Some(mod_idx) = modifier_bit_index(vk)
    {
        let mod_bit = 1u8 << mod_idx;
        if is_keydown {
            MOD_DOWN_MS[mod_idx].store(now_ms, Ordering::Relaxed);
            PHYS_MOD_MASK.fetch_or(mod_bit, Ordering::Relaxed);
        } else if is_keyup {
            PHYS_MOD_MASK.fetch_and(!mod_bit, Ordering::Relaxed);
            MOD_DOWN_MS[mod_idx].store(0, Ordering::Relaxed);
        }
    }

    // Clear auto-repeat latches and swallow matching `KEYUP` of swallowed hotkeys (`BUG-31`)
    if is_keyup {
        if vk == 0x5A {
            ALT_Z_HELD.store(false, Ordering::Relaxed);
        }
        let swallowed = SWALLOWED_HOTKEY_VK.load(Ordering::Relaxed);
        if swallowed != 0 && swallowed == vk {
            SWALLOWED_HOTKEY_VK.store(0, Ordering::Relaxed);
            AI_HOTKEY_HELD.store(false, Ordering::Relaxed);
            QUICK_CONVERT_HELD.store(false, Ordering::Relaxed);
            VI_CUSTOM_HOTKEY_HELD.store(false, Ordering::Relaxed);
            return LRESULT(1);
        }
    }

    let start_ts = Instant::now();

    let state = {
        let Ok(guard) = GLOBAL_HOOK_STATE.read() else {
            return unsafe { CallNextHookEx(None, code, wparam, lparam) };
        };
        let Some(s) = guard.as_ref() else {
            return unsafe { CallNextHookEx(None, code, wparam, lparam) };
        };
        Arc::clone(s)
    };

    // 2. Fullscreen Game / Per-App `BypassHook`: pass EVERY physical key directly through untouched!
    if state.is_bypassed_for_current_app() {
        CTRL_SHIFT_ARMED.store(false, Ordering::Relaxed);
        ALT_SHIFT_ARMED.store(false, Ordering::Relaxed);
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }

    let mods = query_deterministic_modifiers(Some(&state));

    // 3a. Smart `Ctrl + Shift` chord detection (fires ONLY on clean release with no 3rd key/scroll!)
    // 3. Suspend all global hotkey & chord interception while the Dashboard Hotkey Recorder is capturing (`P1-02`)
    if state.is_hotkey_recording_active() {
        CTRL_SHIFT_ARMED.store(false, Ordering::Relaxed);
        ALT_SHIFT_ARMED.store(false, Ordering::Relaxed);
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }

    if (is_ctrl_vk(vk) && !is_altgr_lctrl) || is_shift_vk(vk) {
        if is_keydown {
            if is_ctrl_vk(vk) {
                // Pressing Ctrl during `Alt+Shift` (`Ctrl+Shift+Alt`) disarms `Alt+Shift` (`P2-16`)
                ALT_SHIFT_ARMED.store(false, Ordering::Relaxed);
            }
            let both_now = (is_ctrl_vk(vk) && mods.shift) || (is_shift_vk(vk) && mods.ctrl);
            if both_now && !mods.alt && !mods.win {
                CTRL_SHIFT_ARMED.store(true, Ordering::Relaxed);
            }
            let alt_shift_now = is_shift_vk(vk) && mods.alt && !mods.ctrl && !mods.win;
            if alt_shift_now {
                ALT_SHIFT_ARMED.store(true, Ordering::Relaxed);
            }
        } else if is_keyup {
            let triggered_cs = CTRL_SHIFT_ARMED.swap(false, Ordering::Relaxed)
                && state.is_ctrl_shift_toggle_enabled();
            let triggered_as = !triggered_cs
                && is_shift_vk(vk)
                && ALT_SHIFT_ARMED.swap(false, Ordering::Relaxed)
                && state.is_alt_shift_toggle_enabled();
            if triggered_cs || triggered_as {
                let next_vi = state.toggle_vietnamese_mode();
                play_switch_sound_async(&state, next_vi);
            }
        }
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }

    // 3b. Smart `Alt + Shift` chord detection (`FEAT-08`)
    if is_alt_vk(vk) {
        if is_keydown {
            // Pressing Alt during `Ctrl+Shift` (`Ctrl+Shift+Alt`) disarms `Ctrl+Shift` (`P2-16`)
            CTRL_SHIFT_ARMED.store(false, Ordering::Relaxed);
            if mods.shift && !mods.ctrl && !mods.win {
                ALT_SHIFT_ARMED.store(true, Ordering::Relaxed);
            }
        } else if is_keyup
            && ALT_SHIFT_ARMED.swap(false, Ordering::Relaxed)
            && state.is_alt_shift_toggle_enabled()
        {
            let next_vi = state.toggle_vietnamese_mode();
            play_switch_sound_async(&state, next_vi);
        }
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }

    // Any non-modifier key immediately disarms modifier chords so `Ctrl+Shift+P`/`Alt+Shift+Tab` never toggle IME!
    if is_keydown {
        CTRL_SHIFT_ARMED.store(false, Ordering::Relaxed);
        ALT_SHIFT_ARMED.store(false, Ordering::Relaxed);
    }

    if !is_keydown {
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }

    // Pressing Win key alone (Start Menu / Windows Search / Taskbar) breaks typing context -> reset buffer!
    if vk == u32::from(VK_LWIN.0) || vk == u32::from(VK_RWIN.0) {
        state.reset_word_buffer();
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }

    // 4. Global Hotkeys (`Alt + Z` toggle VI/EN, custom AI Bar hotkey, custom Quick Convert Clipboard hotkey)
    // `Alt + Z` (`0x5A`) — mask Alt menu activation (`SC_KEYMENU`) and ignore key auto-repeat!
    if vk == 0x5A
        && mods.alt
        && !mods.ctrl
        && !mods.win
        && !mods.shift
        && state.is_alt_z_toggle_enabled()
    {
        SWALLOWED_HOTKEY_VK.store(vk, Ordering::Relaxed);
        if !ALT_Z_HELD.swap(true, Ordering::Relaxed) {
            unsafe { send_menu_mask_key() };
            let next_vi = state.toggle_vietnamese_mode();
            play_switch_sound_async(&state, next_vi);
        }
        return LRESULT(1);
    }

    // User-recorded custom VI/EN toggle shortcut (`Interactive Hotkey Recorder`)
    let vi_custom_hk = state.vi_toggle_custom_hotkey();
    if vi_custom_hk.matches(vk, mods) {
        SWALLOWED_HOTKEY_VK.store(vk, Ordering::Relaxed);
        if !VI_CUSTOM_HOTKEY_HELD.swap(true, Ordering::Relaxed) {
            if mods.alt {
                unsafe { send_menu_mask_key() };
            }
            let next_vi = state.toggle_vietnamese_mode();
            play_switch_sound_async(&state, next_vi);
        }
        return LRESULT(1);
    }

    // Configurable AI Inline Assistant hotkey (default `Ctrl + Shift + Space`, `FEAT-08`)
    let ai_hk = state.ai_hotkey();
    if ai_hk.matches(vk, mods) {
        SWALLOWED_HOTKEY_VK.store(vk, Ordering::Relaxed);
        if !AI_HOTKEY_HELD.swap(true, Ordering::Relaxed) {
            if mods.alt {
                unsafe { send_menu_mask_key() };
            }
            state.reset_word_buffer();
            state.emit(PlatformEvent::AiAssistantHotkey);
        }
        return LRESULT(1);
    }

    // Configurable Quick Convert Clipboard Charset hotkey (default `Ctrl + Shift + F6`, `FEAT-03`)
    let qc_hk = state.quick_convert_hotkey();
    if qc_hk.matches(vk, mods) {
        SWALLOWED_HOTKEY_VK.store(vk, Ordering::Relaxed);
        if !QUICK_CONVERT_HELD.swap(true, Ordering::Relaxed) {
            if mods.alt {
                unsafe { send_menu_mask_key() };
            }
            state.reset_word_buffer();
            state.emit(PlatformEvent::QuickConvertClipboardRequested);
        }
        return LRESULT(1);
    }

    // 5. Bypass command chords (`Ctrl+...`, `Alt+...`, `Win+...`)
    if mods.has_command_modifier() {
        state.reset_word_buffer();
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }

    // 6. Map Virtual Key -> Engine Action respecting foreground physical keyboard layout (`P1-07`)
    let fg_hkl: HKL = unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            HKL::default()
        } else {
            let tid = GetWindowThreadProcessId(fg, None);
            GetKeyboardLayout(tid)
        }
    };
    let mapped = map_virtual_key_for_layout(vk, kb.scanCode, mods, fg_hkl);
    if matches!(mapped, MappedKey::Modifier | MappedKey::Ignore) {
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }

    // Zero-race synchronous barrier: read live `(fg_hwnd, hwndFocus, hwndCaret, click_seq)` on the
    // hook thread and pass it directly into the single `Engine` critical section — eliminating all
    // cross-thread TOCTOU races with `minkey-app-watcher` and guaranteeing clicks, tab/control
    // changes, and idle timeouts reset stale buffers before any keystroke reaches `Engine`!
    let live_ctx = unsafe { query_live_input_context() };
    let fg_now = live_ctx.fg_hwnd;

    let (action, injection_mode, fg_exe_lower) = match mapped {
        MappedKey::Modifier | MappedKey::Ignore => unreachable!(),
        MappedKey::NavigationOrReset => {
            state.reset_word_buffer_with_context(live_ctx);
            return unsafe { CallNextHookEx(None, code, wparam, lparam) };
        }
        MappedKey::Escape => {
            if state.is_esc_restore_enabled() {
                state.restore_raw_word_in_context(live_ctx, start_ts)
            } else {
                state.reset_word_buffer_with_context(live_ctx);
                return unsafe { CallNextHookEx(None, code, wparam, lparam) };
            }
        }
        MappedKey::Backspace => state.process_backspace_in_context(live_ctx, start_ts),
        MappedKey::Char(ch) => {
            // Lock-free atomic check + cached clipboard read (populated off-hook via `WM_CLIPBOARDUPDATE`):
            // 0ms latency, NEVER calls `OpenClipboard` or sleeps inside `WH_KEYBOARD_LL`!
            let clip_text = if !ch.is_ascii_alphanumeric() && state.has_clipboard_snippet() {
                read_cached_clipboard_text()
            } else {
                String::new()
            };
            let ctx = SnippetContext {
                timestamp: chrono::Local::now(),
                clipboard_text: clip_text,
            };
            state.process_char_in_context(ch, &ctx, live_ctx, start_ts)
        }
    };

    // 7. Execute OS injection OUTSIDE any Mutex lock!
    match action {
        KeyAction::PassThrough => unsafe { CallNextHookEx(None, code, wparam, lparam) },
        KeyAction::Replace {
            backspace_count,
            insert_text,
            cursor_move_left,
        } => {
            let auto_focus = state.is_browser_autocomplete_focused();
            // Offload very large expansions (> 200 chars) off-hook so `WH_KEYBOARD_LL` NEVER exceeds
            // Windows' 300ms `LowLevelHooksTimeout` (`BUG-13`), aborting if foreground switched!
            if insert_text.chars().count() > 200 {
                let expected_fg = fg_now;
                let _ = thread::Builder::new()
                    .name("minkey-long-inject".to_string())
                    .spawn(move || {
                        if expected_fg != 0
                            && unsafe { GetForegroundWindow().0 as isize } != expected_fg
                        {
                            return;
                        }
                        let _ = inject_replacement_with_context(
                            backspace_count,
                            &insert_text,
                            cursor_move_left,
                            injection_mode,
                            &fg_exe_lower,
                            auto_focus,
                        );
                    });
                return LRESULT(1);
            }

            let sent_ok = inject_replacement_with_context(
                backspace_count,
                &insert_text,
                cursor_move_left,
                injection_mode,
                &fg_exe_lower,
                auto_focus,
            );
            if !sent_ok {
                // If `SendInput` was blocked (e.g., UIPI mismatch against an elevated window),
                // reset the engine buffer and let the original physical key pass through!
                state.reset_word_buffer();
                return unsafe { CallNextHookEx(None, code, wparam, lparam) };
            }
            LRESULT(1)
        }
    }
}
