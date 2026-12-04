use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::{Arc, RwLock, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use minkey_core::{KeyAction, SnippetContext};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
    SendInput, VIRTUAL_KEY, VK_CAPITAL, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_NONAME,
    VK_NUMLOCK, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT,
    LLKHF_EXTENDED, LLKHF_INJECTED, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW,
    SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, WH_KEYBOARD_LL, WH_MOUSE_LL,
    WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_MOUSEHWHEEL, WM_MOUSEWHEEL, WM_QUIT,
    WM_RBUTTONDOWN, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_XBUTTONDOWN,
};

use crate::clipboard::read_cached_clipboard_text;
use crate::injector::{MINKEY_EXTRA_INFO, inject_replacement_with_context};
use crate::state::{PlatformEvent, SharedState};
use crate::vk_mapper::{MappedKey, ModifierSnapshot, is_ctrl_vk, is_shift_vk, map_virtual_key};

static GLOBAL_HOOK_STATE: RwLock<Option<Arc<SharedState>>> = RwLock::new(None);

/// Tracks whether `Ctrl + Shift` was pressed cleanly without any intervening third key or mouse event.
static CTRL_SHIFT_ARMED: AtomicBool = AtomicBool::new(false);
/// Prevents OS key auto-repeat from strobing `Alt+Z` or spawning duplicate AI Inline captures.
static ALT_Z_HELD: AtomicBool = AtomicBool::new(false);
static AI_HOTKEY_HELD: AtomicBool = AtomicBool::new(false);

/// Deterministic bitmask of physically held modifier keys tracked on the hook thread
/// (eliminates `GetAsyncKeyState` race/lag during fast touch typing!).
const MOD_LSHIFT: u8 = 1 << 0;
const MOD_RSHIFT: u8 = 1 << 1;
const MOD_LCTRL: u8 = 1 << 2;
const MOD_RCTRL: u8 = 1 << 3;
const MOD_LALT: u8 = 1 << 4;
const MOD_RALT: u8 = 1 << 5;
const MOD_LWIN: u8 = 1 << 6;
const MOD_RWIN: u8 = 1 << 7;
static PHYS_MOD_MASK: AtomicU8 = AtomicU8::new(0);

fn modifier_bit_for_vk(vk: u32) -> u8 {
    match VIRTUAL_KEY(vk as u16) {
        VK_LSHIFT => MOD_LSHIFT,
        VK_RSHIFT => MOD_RSHIFT,
        VK_LCONTROL => MOD_LCTRL,
        VK_RCONTROL => MOD_RCTRL,
        VK_LMENU => MOD_LALT,
        VK_RMENU => MOD_RALT,
        VK_LWIN => MOD_LWIN,
        VK_RWIN => MOD_RWIN,
        _ => 0,
    }
}

fn query_deterministic_modifiers() -> ModifierSnapshot {
    let mask = PHYS_MOD_MASK.load(Ordering::Relaxed);
    let async_snap = ModifierSnapshot::query_current();
    // Combine tracked physical state with live OS state (if a keyup was missed across UAC/lockscreen,
    // `async_snap` clears stale bits; during rapid typing, `mask` preserves exact event-order press!).
    let shift = (mask & (MOD_LSHIFT | MOD_RSHIFT)) != 0;
    let ctrl = (mask & (MOD_LCTRL | MOD_RCTRL)) != 0;
    let alt = (mask & (MOD_LALT | MOD_RALT)) != 0;
    let win = (mask & (MOD_LWIN | MOD_RWIN)) != 0;

    let caps_lock = unsafe { (GetKeyState(i32::from(VK_CAPITAL.0)) & 1) != 0 };
    let num_lock = unsafe { (GetKeyState(i32::from(VK_NUMLOCK.0)) & 1) != 0 };

    ModifierSnapshot {
        shift: shift || async_snap.shift,
        ctrl: ctrl || async_snap.ctrl,
        alt: alt || async_snap.alt,
        win: win || async_snap.win,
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

/// Manages the dedicated high-priority Win32 `WH_KEYBOARD_LL` + `WH_MOUSE_LL` thread.
pub struct HookRunner {
    thread_id: Arc<AtomicU32>,
    join_handle: Option<JoinHandle<()>>,
}

impl HookRunner {
    pub fn start(state: Arc<SharedState>) -> Self {
        PHYS_MOD_MASK.store(0, Ordering::Relaxed);
        CTRL_SHIFT_ARMED.store(false, Ordering::Relaxed);
        ALT_Z_HELD.store(false, Ordering::Relaxed);
        AI_HOTKEY_HELD.store(false, Ordering::Relaxed);

        if let Ok(mut slot) = GLOBAL_HOOK_STATE.write() {
            *slot = Some(Arc::clone(&state));
        }

        let thread_id = Arc::new(AtomicU32::new(0));
        let tid_clone = Arc::clone(&thread_id);
        let (ready_tx, ready_rx) = mpsc::sync_channel::<()>(1);

        let handle = thread::Builder::new()
            .name("minkey-win32-hook".to_string())
            .spawn(move || unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
                let current_tid = GetCurrentThreadId();

                // Force creation of the thread message queue before exposing `thread_id` so
                // `PostThreadMessageW(..., WM_QUIT)` can never race on immediate shutdown.
                let mut init_msg = MSG::default();
                let _ = PeekMessageW(&mut init_msg, None, 0, 0, PM_NOREMOVE);

                let kbd_hook: HHOOK =
                    match SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook_proc), None, 0) {
                        Ok(h) => h,
                        Err(err) => {
                            let _ = ready_tx.send(());
                            state.emit(PlatformEvent::HookError {
                                message: format!("Failed to install WH_KEYBOARD_LL: {err}"),
                            });
                            return;
                        }
                    };

                let mouse_hook: Option<HHOOK> =
                    SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), None, 0).ok();

                tid_clone.store(current_tid, Ordering::SeqCst);
                let _ = ready_tx.send(());

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    if msg.message == WM_QUIT {
                        break;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                tid_clone.store(0, Ordering::SeqCst);
                let _ = UnhookWindowsHookEx(kbd_hook);
                if let Some(mh) = mouse_hook {
                    let _ = UnhookWindowsHookEx(mh);
                }
            })
            .expect("failed to spawn minkey-win32-hook thread");

        let _ = ready_rx.recv();

        Self {
            thread_id,
            join_handle: Some(handle),
        }
    }

    pub fn stop(&mut self) {
        let tid = self.thread_id.swap(0, Ordering::SeqCst);
        if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(handle) = self.join_handle.take() {
            let _ = handle.join();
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

unsafe extern "system" fn mouse_hook_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code == HC_ACTION as i32 {
        let msg = wparam.0 as u32;
        if matches!(
            msg,
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL | WM_XBUTTONDOWN
        ) {
            // Disarm `Ctrl+Shift` on horizontal scroll (`Ctrl+Shift+Scroll`) or side-button clicks!
            CTRL_SHIFT_ARMED.store(false, Ordering::Relaxed);
        } else if matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN) {
            CTRL_SHIFT_ARMED.store(false, Ordering::Relaxed);
            if let Ok(guard) = GLOBAL_HOOK_STATE.read()
                && let Some(state) = guard.as_ref()
                && !state.is_bypassed_for_current_app()
            {
                state.reset_word_buffer();
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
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
    // reset our active word buffer on non-modifier keydowns so our buffer never desyncs!
    if (kb.flags.0 & LLKHF_INJECTED.0) != 0 {
        if is_keydown
            && modifier_bit_for_vk(vk) == 0
            && let Ok(guard) = GLOBAL_HOOK_STATE.read()
            && let Some(state) = guard.as_ref()
            && !state.is_bypassed_for_current_app()
        {
            state.reset_word_buffer();
        }
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }

    // Update deterministic physical modifier bitmask BEFORE reading modifiers
    let mod_bit = modifier_bit_for_vk(vk);
    if mod_bit != 0 {
        if is_keydown {
            PHYS_MOD_MASK.fetch_or(mod_bit, Ordering::Relaxed);
        } else if is_keyup {
            PHYS_MOD_MASK.fetch_and(!mod_bit, Ordering::Relaxed);
        }
    }

    // Clear auto-repeat latches on key release
    if is_keyup {
        if vk == 0x5A {
            ALT_Z_HELD.store(false, Ordering::Relaxed);
        } else if vk == 0x20 {
            AI_HOTKEY_HELD.store(false, Ordering::Relaxed);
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
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }

    let mods = query_deterministic_modifiers();

    // Ignore AltGr's synthetic `VK_LCONTROL` (scanCode == 0x21D / extended flag) so `Shift+AltGr` never arms `Ctrl+Shift`
    let is_altgr_lctrl =
        vk == u32::from(VK_LCONTROL.0) && (kb.scanCode == 0x21D || (kb.flags.0 & LLKHF_EXTENDED.0) != 0);

    // 3. Smart `Ctrl + Shift` chord detection (fires ONLY on clean release with no 3rd key/scroll!)
    if (is_ctrl_vk(vk) && !is_altgr_lctrl) || is_shift_vk(vk) {
        if is_keydown {
            let both_now = (is_ctrl_vk(vk) && mods.shift) || (is_shift_vk(vk) && mods.ctrl);
            if both_now && !mods.alt && !mods.win {
                CTRL_SHIFT_ARMED.store(true, Ordering::Relaxed);
            }
        } else if is_keyup
            && CTRL_SHIFT_ARMED.swap(false, Ordering::Relaxed)
            && state.is_ctrl_shift_toggle_enabled()
        {
            state.toggle_vietnamese_mode();
        }
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }

    // Any non-Ctrl/Shift key immediately disarms `Ctrl + Shift` so `Ctrl+Shift+P/T/Arrow` never toggles IME!
    if is_keydown {
        CTRL_SHIFT_ARMED.store(false, Ordering::Relaxed);
    }

    if !is_keydown {
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }

    // 4. Global Hotkeys (`Alt + Z` toggle VI/EN, `Ctrl + Shift + Space` AI Inline Bar when enabled)
    // `Alt + Z` (`0x5A`) — mask Alt menu activation (`SC_KEYMENU`) and ignore key auto-repeat!
    if vk == 0x5A
        && mods.alt
        && !mods.ctrl
        && !mods.win
        && !mods.shift
        && state.is_alt_z_toggle_enabled()
    {
        if !ALT_Z_HELD.swap(true, Ordering::Relaxed) {
            unsafe { send_menu_mask_key() };
            state.toggle_vietnamese_mode();
        }
        return LRESULT(1);
    }

    // `Ctrl + Shift + Space` (`0x20`) -> Trigger AI Inline Assistant ONCE per press (ignore auto-repeat!)
    if vk == 0x20
        && mods.ctrl
        && mods.shift
        && !mods.alt
        && !mods.win
        && state.is_ai_hotkey_enabled()
    {
        if !AI_HOTKEY_HELD.swap(true, Ordering::Relaxed) {
            state.reset_word_buffer();
            state.emit(PlatformEvent::AiAssistantHotkey);
        }
        return LRESULT(1);
    }

    // 5. Bypass command chords (`Ctrl+...`, `Alt+...`, `Win+...`)
    if mods.has_command_modifier() {
        state.reset_word_buffer();
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }

    // 6. Map Virtual Key -> Engine Action (holding lock ONLY for microsecond in-memory Engine step!)
    let mapped = map_virtual_key(vk, mods);
    let (action, injection_mode, fg_exe_lower) = match mapped {
        MappedKey::Modifier | MappedKey::Ignore => {
            return unsafe { CallNextHookEx(None, code, wparam, lparam) };
        }
        MappedKey::NavigationOrReset => {
            state.reset_word_buffer();
            return unsafe { CallNextHookEx(None, code, wparam, lparam) };
        }
        MappedKey::Backspace => state.process_backspace_locked(),
        MappedKey::Char(ch) => {
            // Lock-free cached clipboard read (populated off-hook via `WM_CLIPBOARDUPDATE`):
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
            state.process_char_locked(ch, &ctx)
        }
    };

    let elapsed_us = start_ts.elapsed().as_micros() as u64;
    state.record_latency_us(elapsed_us);

    // 7. Execute OS injection OUTSIDE any Mutex lock!
    match action {
        KeyAction::PassThrough => unsafe { CallNextHookEx(None, code, wparam, lparam) },
        KeyAction::Replace {
            backspace_count,
            insert_text,
            cursor_move_left,
        } => {
            let sent_ok = inject_replacement_with_context(
                backspace_count,
                &insert_text,
                cursor_move_left,
                injection_mode,
                &fg_exe_lower,
                state.is_browser_autocomplete_focused(),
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
