use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, RwLock, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use minkey_core::{KeyAction, SnippetContext};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT,
    LLKHF_INJECTED, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_KEYUP,
    WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_QUIT, WM_RBUTTONDOWN, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use crate::injector::{MINKEY_EXTRA_INFO, inject_replacement};
use crate::state::{PlatformEvent, SharedState};
use crate::vk_mapper::{MappedKey, ModifierSnapshot, is_ctrl_vk, is_shift_vk, map_virtual_key};

static GLOBAL_HOOK_STATE: RwLock<Option<Arc<SharedState>>> = RwLock::new(None);

/// Tracks whether `Ctrl + Shift` was pressed cleanly without any intervening third key or mouse click.
static CTRL_SHIFT_ARMED: AtomicBool = AtomicBool::new(false);

/// Manages the dedicated high-priority Win32 `WH_KEYBOARD_LL` + `WH_MOUSE_LL` thread.
pub struct HookRunner {
    thread_id: Arc<AtomicU32>,
    join_handle: Option<JoinHandle<()>>,
}

impl HookRunner {
    pub fn start(state: Arc<SharedState>) -> Self {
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
                tid_clone.store(current_tid, Ordering::SeqCst);

                let kbd_hook: HHOOK =
                    match SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook_proc), None, 0) {
                        Ok(h) => h,
                        Err(err) => {
                            let _ = ready_tx.send(());
                            state.emit(PlatformEvent::HookError(format!(
                                "Failed to install WH_KEYBOARD_LL: {err}"
                            )));
                            return;
                        }
                    };

                let mouse_hook: Option<HHOOK> =
                    SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), None, 0).ok();

                let _ = ready_tx.send(());

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    if msg.message == WM_QUIT {
                        break;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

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
        let tid = self.thread_id.load(Ordering::SeqCst);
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
        if matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN) {
            CTRL_SHIFT_ARMED.store(false, Ordering::Relaxed);
            if let Ok(guard) = GLOBAL_HOOK_STATE.read()
                && let Some(state) = guard.as_ref()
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

    // 1. O(1) bypass for MinKey's own injected events or any synthetic keystrokes!
    // Never touch locks here — guarantees 0% chance of SendInput re-entrancy deadlock.
    if kb.dwExtraInfo == MINKEY_EXTRA_INFO || (kb.flags.0 & LLKHF_INJECTED.0) != 0 {
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }

    let start_ts = Instant::now();
    let msg = wparam.0 as u32;
    let is_keydown = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    let is_keyup = msg == WM_KEYUP || msg == WM_SYSKEYUP;
    let vk = kb.vkCode;

    let state = {
        let Ok(guard) = GLOBAL_HOOK_STATE.read() else {
            return unsafe { CallNextHookEx(None, code, wparam, lparam) };
        };
        let Some(s) = guard.as_ref() else {
            return unsafe { CallNextHookEx(None, code, wparam, lparam) };
        };
        Arc::clone(s)
    };

    // 2. Fullscreen Game / Per-App `BypassHook`: pass EVERY physical key (including Ctrl+Shift,
    // Alt+Z for NVIDIA Overlay, and Ctrl+Shift+Space) directly through untouched!
    if state.is_bypassed_for_current_app() {
        CTRL_SHIFT_ARMED.store(false, Ordering::Relaxed);
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }

    let mods = ModifierSnapshot::query_current();

    // 3. Smart `Ctrl + Shift` chord detection (fires ONLY on clean release with no 3rd key!)
    if is_ctrl_vk(vk) || is_shift_vk(vk) {
        if is_keydown {
            // If one modifier is already down and the other just went down (with no Alt/Win)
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
    // `Alt + Z` (`0x5A`)
    if vk == 0x5A && mods.alt && !mods.ctrl && !mods.win && !mods.shift && state.is_alt_z_toggle_enabled()
    {
        state.toggle_vietnamese_mode();
        return LRESULT(1); // Swallow `Alt + Z` so target app doesn't beep
    }

    // `Ctrl + Shift + Space` (`0x20`) -> Trigger AI Inline Assistant ONLY when enabled!
    if vk == 0x20
        && mods.ctrl
        && mods.shift
        && !mods.alt
        && !mods.win
        && state.is_ai_hotkey_enabled()
    {
        state.reset_word_buffer();
        state.emit(PlatformEvent::AiAssistantHotkey);
        return LRESULT(1);
    }

    // 5. Bypass command chords (`Ctrl+...`, `Alt+...`, `Win+...`)
    if mods.has_command_modifier() {
        state.reset_word_buffer();
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }

    // 5. Map Virtual Key -> Engine Action (holding lock ONLY for microsecond in-memory Engine step!)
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
            // Only query OS Clipboard on boundary keys when an active snippet uses `{{clipboard}}`
            let clip_text = if !ch.is_ascii_alphanumeric() && state.has_clipboard_snippet() {
                crate::clipboard::read_clipboard_text().unwrap_or_default()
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

    // 6. Execute OS injection OUTSIDE any Mutex lock!
    match action {
        KeyAction::PassThrough => unsafe { CallNextHookEx(None, code, wparam, lparam) },
        KeyAction::Replace {
            backspace_count,
            insert_text,
            cursor_move_left,
        } => {
            inject_replacement(
                backspace_count,
                &insert_text,
                cursor_move_left,
                injection_mode,
                &fg_exe_lower,
            );
            LRESULT(1) // Swallow the raw keystroke since replacement text was injected
        }
    }
}
