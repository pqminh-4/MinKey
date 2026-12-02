use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, MapVirtualKeyW, SendInput, VIRTUAL_KEY, VK_C, VK_LCONTROL,
    VK_LMENU, VK_LSHIFT, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow};

use crate::app_watcher::{query_caret_or_cursor_point, query_foreground_app};
use crate::clipboard::{
    clear_clipboard, has_non_text_clipboard_content, read_clipboard_text, write_clipboard_text,
};
use crate::injector::MINKEY_EXTRA_INFO;

const CAPTURE_SENTINEL: &str = "__MINKEY_INLINE_CAPTURE_SENTINEL__";

fn is_terminal_executable(exe_lower: &str) -> bool {
    matches!(
        exe_lower,
        "windowsterminal.exe"
            | "cmd.exe"
            | "powershell.exe"
            | "pwsh.exe"
            | "conhost.exe"
            | "mintty.exe"
            | "wezterm-gui.exe"
            | "alacritty.exe"
            | "kitty.exe"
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
/// while preserving the user's previous Clipboard contents (including non-text images/files)
/// and never sending `Ctrl+C` (SIGINT) into interactive terminal processes.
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

    // Do not destroy non-text clipboard items (images, copied files) with our sentinel probe!
    if has_non_text_clipboard_content() {
        return CapturedSelection {
            target_hwnd,
            selected_text: String::new(),
            anchor_point,
        };
    }

    let previous_clip = read_clipboard_text();
    let _ = write_clipboard_text(CAPTURE_SENTINEL);

    // Brief yield so physical hotkey modifiers (`Ctrl+Shift+Space`) settle
    thread::sleep(Duration::from_millis(35));
    send_ctrl_chord(VK_C);

    let mut captured = String::new();
    for _ in 0..10 {
        thread::sleep(Duration::from_millis(18));
        if let Some(now) = read_clipboard_text()
            && now != CAPTURE_SENTINEL
        {
            captured = now;
            break;
        }
    }

    // Immediately restore previous Clipboard content so user never loses copied data
    if let Some(prev) = previous_clip {
        let _ = write_clipboard_text(&prev);
    } else if read_clipboard_text().as_deref() == Some(CAPTURE_SENTINEL) {
        let _ = clear_clipboard();
    }

    CapturedSelection {
        target_hwnd,
        selected_text: captured,
        anchor_point,
    }
}

/// Refocuses the original window (`target_hwnd`) and pastes `replacement` cleanly in-place,
/// restoring the user's Clipboard immediately afterward.
pub fn commit_inline_replacement(target_hwnd: isize, replacement: &str) {
    if replacement.is_empty() {
        refocus_window(target_hwnd);
        return;
    }

    let had_non_text = has_non_text_clipboard_content();
    let previous_clip = read_clipboard_text();
    let _ = write_clipboard_text(replacement);

    refocus_window(target_hwnd);
    thread::sleep(Duration::from_millis(60));
    send_ctrl_chord(VK_V);

    // Allow target app to consume `Ctrl + V` before restoring user's original Clipboard
    thread::sleep(Duration::from_millis(120));
    if let Some(prev) = previous_clip {
        let _ = write_clipboard_text(&prev);
    } else if !had_non_text {
        let _ = clear_clipboard();
    }
}

/// Restores focus cleanly back to `target_hwnd` (e.g. when dismissing AI Bar with Escape).
pub fn refocus_window(target_hwnd: isize) {
    if target_hwnd != 0 {
        unsafe {
            let _ = SetForegroundWindow(HWND(target_hwnd as *mut core::ffi::c_void));
        }
    }
}

/// Emits a clean `Ctrl + <vk>` chord via `SendInput`, releasing any held `Shift` / `Alt` modifiers first.
fn send_ctrl_chord(vk: VIRTUAL_KEY) {
    let mut inputs: Vec<INPUT> = Vec::with_capacity(12);

    unsafe {
        for modifier in [VK_LSHIFT, VK_RSHIFT, VK_LMENU, VK_RMENU, VK_RCONTROL] {
            if GetAsyncKeyState(i32::from(modifier.0)) < 0 {
                push_key(&mut inputs, modifier, KEYEVENTF_KEYUP);
            }
        }
    }

    push_key(&mut inputs, VK_LCONTROL, KEYBD_EVENT_FLAGS(0));
    push_key(&mut inputs, vk, KEYBD_EVENT_FLAGS(0));
    push_key(&mut inputs, vk, KEYEVENTF_KEYUP);
    push_key(&mut inputs, VK_LCONTROL, KEYEVENTF_KEYUP);

    unsafe {
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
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
