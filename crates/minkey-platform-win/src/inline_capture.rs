use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, MapVirtualKeyW, SendInput,
    VIRTUAL_KEY, VK_C, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_RCONTROL, VK_RMENU, VK_RSHIFT,
    VK_RWIN, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, IsIconic, IsWindow, SW_RESTORE, SetForegroundWindow, ShowWindow,
};

use crate::app_watcher::{query_caret_or_cursor_point, query_foreground_app};
use crate::clipboard::{
    clear_clipboard, clipboard_sequence_number, has_irreplaceable_clipboard_content,
    is_clipboard_excluded_from_monitoring, read_clipboard_text, write_clipboard_text_restored,
    write_clipboard_text_transient,
};
use crate::injector::{MINKEY_EXTRA_INFO, inject_unicode_text_direct};

const CAPTURE_SENTINEL: &str = "__MINKEY_INLINE_CAPTURE_SENTINEL__";

fn is_terminal_executable(exe_lower: &str) -> bool {
    matches!(
        exe_lower,
        "windowsterminal.exe"
            | "cmd.exe"
            | "powershell.exe"
            | "pwsh.exe"
            | "conhost.exe"
            | "openconsole.exe"
            | "mintty.exe"
            | "wezterm-gui.exe"
            | "alacritty.exe"
            | "kitty.exe"
            | "conemu.exe"
            | "conemu64.exe"
            | "putty.exe"
            | "tabby.exe"
            | "warp.exe"
            | "hyper.exe"
            | "mobaxterm.exe"
            | "rio.exe"
            | "ghostty.exe"
            | "wsl.exe"
            | "bash.exe"
            | "git-bash.exe"
    )
}

/// Context captured when the user invokes the global AI Inline Assistant shortcut (`Ctrl + Shift + Space`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CapturedSelection {
    pub target_hwnd: isize,
    pub selected_text: String,
    pub anchor_point: (i32, i32),
}

/// Safely captures the currently selected text from the active foreground application
/// while preserving the user's previous Clipboard contents (including non-text images/files/HTML),
/// excluding transient sentinel text from Windows `Win+V` Clipboard History, and never sending
/// `Ctrl+C` (SIGINT) into interactive terminal processes.
pub fn capture_inline_selection() -> CapturedSelection {
    let fg_info = query_foreground_app();
    let target_hwnd = fg_info
        .as_ref()
        .map(|f| f.hwnd)
        .unwrap_or_else(|| unsafe { GetForegroundWindow().0 as isize });
    let anchor_point = query_caret_or_cursor_point();

    // Never send `Ctrl+C` into terminal shells — it triggers SIGINT and aborts running commands!
    if let Some(ref info) = fg_info
        && is_terminal_executable(&info.exe_name)
    {
        return CapturedSelection {
            target_hwnd,
            selected_text: String::new(),
            anchor_point,
        };
    }

    // Do not destroy genuinely irreplaceable clipboard items (screenshots, copied files, Excel sheets)
    // or password-manager secrets (`BUG-11`, `BUG-12`). HTML/RTF bundled with Chrome/VS Code plain text IS safe!
    if has_irreplaceable_clipboard_content() || is_clipboard_excluded_from_monitoring() {
        return CapturedSelection {
            target_hwnd,
            selected_text: String::new(),
            anchor_point,
        };
    }

    let previous_clip = read_clipboard_text();
    // Abort safely if sentinel write failed (clipboard locked by another app) so we NEVER send stale clipboard to AI!
    if !write_clipboard_text_transient(CAPTURE_SENTINEL) {
        return CapturedSelection {
            target_hwnd,
            selected_text: String::new(),
            anchor_point,
        };
    }
    let seq_after_sentinel = clipboard_sequence_number();

    // Brief yield so physical hotkey modifiers settle cleanly
    thread::sleep(Duration::from_millis(35));
    let _ = send_ctrl_chord(VK_C);

    let mut captured = String::new();
    for _ in 0..14 {
        thread::sleep(Duration::from_millis(18));
        if clipboard_sequence_number() != seq_after_sentinel
            && let Some(now) = read_clipboard_text()
            && now != CAPTURE_SENTINEL
        {
            captured = now;
            break;
        }
    }

    // Immediately restore previous Clipboard content quietly without poisoning future captures/snippets!
    if let Some(prev) = previous_clip {
        let _ = write_clipboard_text_restored(&prev);
    } else {
        let _ = clear_clipboard();
    }

    CapturedSelection {
        target_hwnd,
        selected_text: captured,
        anchor_point,
    }
}

/// Refocuses the original window (`target_hwnd`) and inserts `replacement` cleanly in-place:
/// - Verifies `IsWindow(target_hwnd)` and `GetForegroundWindow() == target_hwnd` before pasting
///   so AI output is NEVER accidentally pasted into an unrelated window!
/// - Preserves irreplaceable clipboard items (screenshots/files/Excel) by injecting directly via
///   `SendInput` Unicode instead of overwriting the clipboard (`BUG-12`)!
///
/// Returns `true` if replacement succeeded.
pub fn commit_inline_replacement(target_hwnd: isize, replacement: &str) -> bool {
    if replacement.is_empty() {
        return refocus_window_verified(target_hwnd);
    }

    if !refocus_window_verified(target_hwnd) {
        // Focus could not be restored to target_hwnd (closed or foreground-locked): abort safely!
        return false;
    }

    // Preserve screenshots/files/Excel/secrets on the clipboard (or inside terminals where Ctrl+V fails)
    // by using direct Unicode `SendInput` instead of touching the clipboard!
    let had_irreplaceable =
        has_irreplaceable_clipboard_content() || is_clipboard_excluded_from_monitoring();
    let target_is_terminal =
        query_foreground_app().is_some_and(|f| is_terminal_executable(&f.exe_name));

    if had_irreplaceable || (target_is_terminal && replacement.chars().count() <= 4096) {
        thread::sleep(Duration::from_millis(45));
        return inject_unicode_text_direct(replacement);
    }

    let previous_clip = read_clipboard_text();
    if !write_clipboard_text_transient(replacement) {
        return false;
    }
    let seq_after_write = clipboard_sequence_number();

    thread::sleep(Duration::from_millis(55));
    // Re-verify foreground window immediately before sending `Ctrl+V`
    if target_hwnd != 0 {
        let fg = unsafe { GetForegroundWindow() };
        if fg.0 as isize != target_hwnd {
            if clipboard_sequence_number() == seq_after_write {
                if let Some(prev) = previous_clip {
                    let _ = write_clipboard_text_restored(&prev);
                } else {
                    let _ = clear_clipboard();
                }
            }
            return false;
        }
    }

    let pasted_ok = send_ctrl_chord(VK_V);

    // Allow slow Electron / Chrome / Office targets enough time (280ms) to consume `Ctrl + V` before restoring,
    // and verify the user didn't copy something new in the meantime before overwriting!
    thread::sleep(Duration::from_millis(280));
    if clipboard_sequence_number() == seq_after_write {
        if let Some(prev) = previous_clip {
            let _ = write_clipboard_text_restored(&prev);
        } else {
            let _ = clear_clipboard();
        }
    }
    pasted_ok
}

/// Restores focus cleanly back to `target_hwnd` (e.g. when dismissing AI Bar with Escape).
pub fn refocus_window(target_hwnd: isize) {
    let _ = refocus_window_verified(target_hwnd);
}

fn refocus_window_verified(target_hwnd: isize) -> bool {
    if target_hwnd == 0 {
        return false;
    }
    let hwnd = HWND(target_hwnd as *mut core::ffi::c_void);
    unsafe {
        if !IsWindow(hwnd).as_bool() {
            return false;
        }
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
        for _ in 0..8 {
            if GetForegroundWindow() == hwnd {
                return true;
            }
            thread::sleep(Duration::from_millis(12));
        }
        GetForegroundWindow() == hwnd
    }
}

/// Emits a clean `Ctrl + <vk>` chord via `SendInput`, releasing any held modifiers with proper extended flags.
/// Returns `true` if all input events were accepted by Windows (detects UIPI blocks).
fn send_ctrl_chord(vk: VIRTUAL_KEY) -> bool {
    let mut inputs: Vec<INPUT> = Vec::with_capacity(14);
    let lctrl_already_down = unsafe { GetAsyncKeyState(i32::from(VK_LCONTROL.0)) < 0 };

    unsafe {
        for (modifier, extended) in [
            (VK_LSHIFT, false),
            (VK_RSHIFT, false),
            (VK_LMENU, false),
            (VK_RMENU, true),
            (VK_RCONTROL, true),
            (VK_LWIN, true),
            (VK_RWIN, true),
        ] {
            if GetAsyncKeyState(i32::from(modifier.0)) < 0 {
                let flags = if extended {
                    KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP
                } else {
                    KEYEVENTF_KEYUP
                };
                push_key(&mut inputs, modifier, flags);
            }
        }
    }

    if !lctrl_already_down {
        push_key(&mut inputs, VK_LCONTROL, KEYBD_EVENT_FLAGS(0));
    }
    push_key(&mut inputs, vk, KEYBD_EVENT_FLAGS(0));
    push_key(&mut inputs, vk, KEYEVENTF_KEYUP);
    if !lctrl_already_down {
        push_key(&mut inputs, VK_LCONTROL, KEYEVENTF_KEYUP);
    }

    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    sent as usize == inputs.len()
}

fn push_key(inputs: &mut Vec<INPUT>, vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) {
    let scan = unsafe { MapVirtualKeyW(u32::from(vk.0), MAPVK_VK_TO_VSC) } as u16;
    inputs.push(INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: MINKEY_EXTRA_INFO,
            },
        },
    });
}
