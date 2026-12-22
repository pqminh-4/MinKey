use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC, MapVirtualKeyW,
    SendInput, VIRTUAL_KEY, VK_BACK, VK_LEFT, VK_LSHIFT, VK_RETURN, VK_RSHIFT, VK_TAB,
};

/// Magic signature written to `KEYBDINPUT.dwExtraInfo` so our `WH_KEYBOARD_LL` hook
/// recognizes and ignores synthetic events emitted by MinKey in O(1) time.
pub const MINKEY_EXTRA_INFO: usize = 0x4D49_4E4B;

/// Strategy used to inject replacement Vietnamese text into target Windows applications.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum InjectionMode {
    /// Automatically uses `AutocompleteSafe` in browsers/spreadsheets and `FastAtomic` elsewhere.
    #[default]
    Auto,
    /// Fastest single-call `SendInput` (`VK_BACK` + `KEYEVENTF_UNICODE`).
    FastAtomic,
    /// Dismisses inline URL/cell autocomplete selection (`\u{00A0}` + extra `VK_BACK`) before replacing.
    AutocompleteSafe,
}

impl InjectionMode {
    /// Narrowed smart `Auto` resolution:
    /// - `excel.exe` always uses `AutocompleteSafe` (formula/cell suggestions).
    /// - Browsers (`chrome.exe`, `msedge.exe`, `brave.exe`, `firefox.exe`, etc.) use `AutocompleteSafe`
    ///   ONLY when the focused control is detected as an address bar / search combobox (`browser_autocomplete_focused`),
    ///   avoiding `\u{00A0}` + Backspace issues in Google Docs, Notion, Messenger, and `<input maxlength>`!
    pub fn resolve_for_context(
        self,
        exe_name_lower: &str,
        browser_autocomplete_focused: bool,
    ) -> Self {
        match self {
            Self::Auto => {
                if exe_name_lower == "excel.exe"
                    || (is_browser_app(exe_name_lower) && browser_autocomplete_focused)
                {
                    Self::AutocompleteSafe
                } else {
                    Self::FastAtomic
                }
            }
            explicit => explicit,
        }
    }
}

pub fn is_browser_app(exe_lower: &str) -> bool {
    matches!(
        exe_lower,
        "chrome.exe"
            | "chromium.exe"
            | "msedge.exe"
            | "msedgewebview2.exe"
            | "brave.exe"
            | "firefox.exe"
            | "firefoxdeveloperedition.exe"
            | "coccoc.exe"
            | "opera.exe"
            | "vivaldi.exe"
            | "arc.exe"
            | "zen.exe"
            | "floorp.exe"
            | "waterfox.exe"
            | "librewolf.exe"
            | "thorium.exe"
            | "yandex.exe"
            | "browser.exe"
            | "tor.exe"
    )
}

/// Returns `true` for desktop chat messengers where plain `Enter` sends a message prematurely
/// and `Shift+Enter` inserts a soft line break inside multi-line snippets.
pub fn is_chat_app(exe_lower: &str) -> bool {
    matches!(
        exe_lower,
        "zalo.exe"
            | "discord.exe"
            | "slack.exe"
            | "ms-teams.exe"
            | "teams.exe"
            | "telegram.exe"
            | "messenger.exe"
            | "whatsapp.exe"
    )
}

const MAX_INJECT_CHARS: usize = 4096;
const SEND_INPUT_CHUNK_SIZE: usize = 200;

/// Pure testable builder converting a replacement operation into atomic `SendInput` chunks.
/// Never bisects a KEYDOWN/KEYUP pair, `Shift+Enter` chord, or UTF-16 surrogate pair across chunks,
/// and strips `\r` BEFORE measuring `MAX_INJECT_CHARS` / `cursor_move_left`.
#[allow(clippy::too_many_arguments)]
pub fn build_injection_chunks(
    backspace_count: usize,
    insert_text: &str,
    cursor_move_left: usize,
    use_autocomplete_fix: bool,
    use_shift_enter_for_newline: bool,
    release_lshift: bool,
    release_rshift: bool,
) -> Vec<Vec<INPUT>> {
    // Strip `\r` BEFORE measuring character counts so CRLF snippets never drift `cursor_move_left`!
    let normalized_insert: String = insert_text.chars().filter(|&c| c != '\r').collect();
    let original_char_len = normalized_insert.chars().count();
    let (text_to_emit, effective_cursor_left): (String, usize) =
        if original_char_len > MAX_INJECT_CHARS {
            let truncated: String = normalized_insert.chars().take(MAX_INJECT_CHARS).collect();
            let dropped = original_char_len - MAX_INJECT_CHARS;
            (
                truncated,
                cursor_move_left
                    .saturating_sub(dropped)
                    .min(MAX_INJECT_CHARS),
            )
        } else {
            (normalized_insert, cursor_move_left)
        };

    let mut chunks: Vec<Vec<INPUT>> = Vec::with_capacity(4);
    chunks.push(Vec::with_capacity(
        ((backspace_count + text_to_emit.len() + effective_cursor_left + 8) * 2)
            .min(SEND_INPUT_CHUNK_SIZE),
    ));

    let push_group = |chunks: &mut Vec<Vec<INPUT>>, group: &[INPUT]| {
        if chunks
            .last()
            .is_some_and(|c| !c.is_empty() && c.len() + group.len() > SEND_INPUT_CHUNK_SIZE)
        {
            chunks.push(Vec::with_capacity(SEND_INPUT_CHUNK_SIZE));
        }
        if let Some(cur) = chunks.last_mut() {
            cur.extend_from_slice(group);
        }
    };

    if release_lshift {
        let mut g = Vec::with_capacity(1);
        push_vk_event(&mut g, VK_LSHIFT, KEYEVENTF_KEYUP);
        push_group(&mut chunks, &g);
    }
    if release_rshift {
        let mut g = Vec::with_capacity(1);
        push_vk_event(&mut g, VK_RSHIFT, KEYEVENTF_KEYUP);
        push_group(&mut chunks, &g);
    }

    // 1. Browser Omnibox / Excel inline autocomplete fix
    if use_autocomplete_fix && backspace_count > 0 {
        let mut g = Vec::with_capacity(4);
        push_unicode_unit(&mut g, 0x00A0);
        push_vk_tap(&mut g, VK_BACK, false);
        push_group(&mut chunks, &g);
    }

    // 2. Delete previous characters via `VK_BACK`
    if backspace_count > 0 {
        let mut tap = Vec::with_capacity(2);
        push_vk_tap(&mut tap, VK_BACK, false);
        for _ in 0..backspace_count {
            push_group(&mut chunks, &tap);
        }
    }

    // 3. Emit replacement text (`\n` -> `Shift+Enter` in chat apps when enabled or `VK_RETURN`, `\t` -> `VK_TAB`)
    for ch in text_to_emit.chars() {
        let mut g = Vec::with_capacity(4);
        match ch {
            '\n' => {
                if use_shift_enter_for_newline {
                    push_vk_event(&mut g, VK_LSHIFT, KEYBD_EVENT_FLAGS(0));
                    push_vk_tap(&mut g, VK_RETURN, false);
                    push_vk_event(&mut g, VK_LSHIFT, KEYEVENTF_KEYUP);
                } else {
                    push_vk_tap(&mut g, VK_RETURN, false);
                }
            }
            '\t' => push_vk_tap(&mut g, VK_TAB, false),
            _ => {
                let mut utf16_buf = [0u16; 2];
                for &unit in ch.encode_utf16(&mut utf16_buf).iter() {
                    push_unicode_unit(&mut g, unit);
                }
            }
        }
        push_group(&mut chunks, &g);
    }

    // 4. Reposition caret if a Dynamic Snippet used `{{cursor}}`
    if effective_cursor_left > 0 {
        let mut tap = Vec::with_capacity(2);
        push_vk_tap(&mut tap, VK_LEFT, true);
        for _ in 0..effective_cursor_left {
            push_group(&mut chunks, &tap);
        }
    }

    chunks
}

/// Context-aware injection supporting narrowed browser autocomplete detection, Shift anti-sticky guard,
/// optional `Shift+Enter` multi-line snippet injection for chat apps, paced chunking (safe against
/// Windows' 10,000 `USERPostMessageLimit`), and UIPI failure reporting.
pub fn inject_replacement_with_context(
    backspace_count: usize,
    insert_text: &str,
    cursor_move_left: usize,
    mode: InjectionMode,
    foreground_exe_lower: &str,
    browser_autocomplete_focused: bool,
) -> bool {
    inject_replacement_full(
        backspace_count,
        insert_text,
        cursor_move_left,
        mode,
        foreground_exe_lower,
        browser_autocomplete_focused,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn inject_replacement_full(
    backspace_count: usize,
    insert_text: &str,
    cursor_move_left: usize,
    mode: InjectionMode,
    foreground_exe_lower: &str,
    browser_autocomplete_focused: bool,
    snippet_multiline_shift_enter: bool,
) -> bool {
    let resolved_mode =
        mode.resolve_for_context(foreground_exe_lower, browser_autocomplete_focused);
    let use_autocomplete_fix =
        backspace_count > 0 && resolved_mode == InjectionMode::AutocompleteSafe;
    // Use Shift+Enter for embedded newlines (not single trailing '\n' Enter key) inside chat apps
    let use_shift_enter = snippet_multiline_shift_enter
        && is_chat_app(foreground_exe_lower)
        && insert_text.chars().count() > 1;

    let needs_unshifted_nav =
        backspace_count > 0 || cursor_move_left > 0 || insert_text.contains(['\n', '\t']);
    let (phys_lshift, phys_rshift) = crate::hook::is_physical_shift_down();
    let lshift_down = needs_unshifted_nav
        && (phys_lshift || unsafe { GetAsyncKeyState(i32::from(VK_LSHIFT.0)) } < 0);
    let rshift_down = needs_unshifted_nav
        && (phys_rshift || unsafe { GetAsyncKeyState(i32::from(VK_RSHIFT.0)) } < 0);

    let chunks = build_injection_chunks(
        backspace_count,
        insert_text,
        cursor_move_left,
        use_autocomplete_fix,
        use_shift_enter,
        lshift_down,
        rshift_down,
    );

    if chunks.iter().all(Vec::is_empty) {
        return true;
    }

    let mut all_sent = true;
    for (idx, chunk) in chunks.iter().enumerate() {
        if chunk.is_empty() {
            continue;
        }
        // Pace very large injections (>2400 events) so the target app's 10,000-message queue never overflows
        if idx > 0 && idx % 12 == 0 {
            thread::sleep(Duration::from_millis(2));
        }
        let sent = unsafe { SendInput(chunk, std::mem::size_of::<INPUT>() as i32) };
        if sent as usize != chunk.len() {
            all_sent = false;
            break;
        }
    }

    // Anti-Sticky-Shift restore: only re-press Shift when physical hook mask confirms
    // Shift is genuinely still held AND the OS doesn't already consider it down.
    let (still_phys_l, still_phys_r) = crate::hook::is_physical_shift_down();
    let mut restore_shift: Vec<INPUT> = Vec::with_capacity(2);
    if lshift_down && still_phys_l && unsafe { GetAsyncKeyState(i32::from(VK_LSHIFT.0)) } >= 0 {
        push_vk_event(&mut restore_shift, VK_LSHIFT, KEYBD_EVENT_FLAGS(0));
    }
    if rshift_down && still_phys_r && unsafe { GetAsyncKeyState(i32::from(VK_RSHIFT.0)) } >= 0 {
        push_vk_event(&mut restore_shift, VK_RSHIFT, KEYBD_EVENT_FLAGS(0));
    }
    if !restore_shift.is_empty() {
        unsafe {
            let _ = SendInput(&restore_shift, std::mem::size_of::<INPUT>() as i32);
        }
    }

    all_sent
}

/// Directly injects plain Unicode text via `SendInput` (without touching the Windows Clipboard).
/// Useful for short inline replacements when preserving rich/image clipboard contents!
pub fn inject_unicode_text_direct(text: &str) -> bool {
    inject_replacement_with_context(0, text, 0, InjectionMode::FastAtomic, "", false)
}

fn push_vk_tap(inputs: &mut Vec<INPUT>, vk: VIRTUAL_KEY, extended: bool) {
    let ext_flag = if extended {
        KEYEVENTF_EXTENDEDKEY
    } else {
        KEYBD_EVENT_FLAGS(0)
    };
    push_vk_event(inputs, vk, ext_flag);
    push_vk_event(inputs, vk, ext_flag | KEYEVENTF_KEYUP);
}

fn push_vk_event(inputs: &mut Vec<INPUT>, vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) {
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

fn push_unicode_unit(inputs: &mut Vec<INPUT>, utf16_unit: u16) {
    inputs.push(INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: utf16_unit,
                dwFlags: KEYEVENTF_UNICODE,
                time: 0,
                dwExtraInfo: MINKEY_EXTRA_INFO,
            },
        },
    });
    inputs.push(INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: utf16_unit,
                dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                time: 0,
                dwExtraInfo: MINKEY_EXTRA_INFO,
            },
        },
    });
}
