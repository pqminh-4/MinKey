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
    pub fn resolve_for_process(self, exe_name_lower: &str) -> Self {
        match self {
            Self::Auto => {
                if is_autocomplete_heavy_app(exe_name_lower) {
                    Self::AutocompleteSafe
                } else {
                    Self::FastAtomic
                }
            }
            explicit => explicit,
        }
    }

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
            | "msedge.exe"
            | "brave.exe"
            | "firefox.exe"
            | "coccoc.exe"
            | "opera.exe"
            | "vivaldi.exe"
            | "arc.exe"
            | "zen.exe"
    )
}

pub fn is_autocomplete_heavy_app(exe_lower: &str) -> bool {
    exe_lower == "excel.exe" || is_browser_app(exe_lower)
}

const MAX_INJECT_CHARS: usize = 4096;
const SEND_INPUT_CHUNK_SIZE: usize = 200;

/// Injects `backspace_count` deletions followed by `insert_text` and `cursor_move_left` left-arrow steps
/// via Win32 `SendInput`. Returns `true` if input events were accepted by Windows (or nothing needed sending).
pub fn inject_replacement(
    backspace_count: usize,
    insert_text: &str,
    cursor_move_left: usize,
    mode: InjectionMode,
    foreground_exe_lower: &str,
) -> bool {
    inject_replacement_with_context(
        backspace_count,
        insert_text,
        cursor_move_left,
        mode,
        foreground_exe_lower,
        is_browser_app(foreground_exe_lower),
    )
}

/// Context-aware injection supporting narrowed browser autocomplete detection, Shift anti-sticky guard,
/// chunked `SendInput` batching, and UIPI failure reporting.
pub fn inject_replacement_with_context(
    backspace_count: usize,
    insert_text: &str,
    cursor_move_left: usize,
    mode: InjectionMode,
    foreground_exe_lower: &str,
    browser_autocomplete_focused: bool,
) -> bool {
    let resolved_mode = mode.resolve_for_context(foreground_exe_lower, browser_autocomplete_focused);
    let use_autocomplete_fix =
        backspace_count > 0 && resolved_mode == InjectionMode::AutocompleteSafe;

    // Cap overly huge expansions (e.g., giant `{{clipboard}}` snippets) to protect the OS input queue
    let safe_insert: String;
    let text_to_emit: &str = if insert_text.chars().count() > MAX_INJECT_CHARS {
        safe_insert = insert_text.chars().take(MAX_INJECT_CHARS).collect();
        &safe_insert
    } else {
        insert_text
    };

    let estimated_events =
        (backspace_count + text_to_emit.len() + cursor_move_left + 8) * 2;
    let mut inputs: Vec<INPUT> = Vec::with_capacity(estimated_events.min(8192));

    // Release physically held Shift before `VK_BACK` / `VK_LEFT` / `VK_RETURN` / `VK_TAB`
    // so apps/terminals don't interpret `Shift+Backspace`, `Shift+Left`, `Shift+Enter`, or `Shift+Tab`.
    let needs_unshifted_nav = backspace_count > 0
        || cursor_move_left > 0
        || text_to_emit.contains(['\n', '\t']);
    let (phys_lshift, phys_rshift) = crate::hook::is_physical_shift_down();
    let lshift_down = needs_unshifted_nav
        && (phys_lshift || unsafe { GetAsyncKeyState(i32::from(VK_LSHIFT.0)) } < 0);
    let rshift_down = needs_unshifted_nav
        && (phys_rshift || unsafe { GetAsyncKeyState(i32::from(VK_RSHIFT.0)) } < 0);
    if lshift_down {
        push_vk_event(&mut inputs, VK_LSHIFT, KEYEVENTF_KEYUP);
    }
    if rshift_down {
        push_vk_event(&mut inputs, VK_RSHIFT, KEYEVENTF_KEYUP);
    }

    // 1. Browser Omnibox / Excel inline autocomplete fix:
    // Inject a harmless non-breaking space `\u{00A0}` to dismiss highlighted suggestion suffix,
    // then immediately delete that `\u{00A0}` before deleting the target characters!
    if use_autocomplete_fix {
        push_unicode_unit(&mut inputs, 0x00A0);
        push_vk_tap(&mut inputs, VK_BACK, false);
    }

    // 2. Delete previous characters via `VK_BACK`
    for _ in 0..backspace_count {
        push_vk_tap(&mut inputs, VK_BACK, false);
    }

    // 3. Emit replacement text (`\n` -> VK_RETURN, `\t` -> VK_TAB, everything else -> UTF-16 Unicode)
    for ch in text_to_emit.chars() {
        match ch {
            '\n' => push_vk_tap(&mut inputs, VK_RETURN, false),
            '\r' => {}
            '\t' => push_vk_tap(&mut inputs, VK_TAB, false),
            _ => {
                let mut utf16_buf = [0u16; 2];
                for &unit in ch.encode_utf16(&mut utf16_buf).iter() {
                    push_unicode_unit(&mut inputs, unit);
                }
            }
        }
    }

    // 4. Reposition caret if a Dynamic Snippet used `{{cursor}}`
    // `VK_LEFT` MUST include `KEYEVENTF_EXTENDEDKEY` so it is never confused with Numpad 4 when NumLock is ON!
    for _ in 0..cursor_move_left {
        push_vk_tap(&mut inputs, VK_LEFT, true);
    }

    if inputs.is_empty() {
        return true;
    }

    let mut all_sent = true;
    for chunk in inputs.chunks(SEND_INPUT_CHUNK_SIZE) {
        let sent = unsafe { SendInput(chunk, std::mem::size_of::<INPUT>() as i32) };
        if sent == 0 {
            all_sent = false;
            break;
        }
    }

    // 5. Anti-Sticky-Shift restore: only re-press Shift when our physical hook mask confirms
    // Shift is genuinely held (unlike `GetAsyncKeyState`, which our own synthetic KEYUP above cleared!).
    let (still_phys_l, still_phys_r) = crate::hook::is_physical_shift_down();
    let mut restore_shift: Vec<INPUT> = Vec::with_capacity(2);
    if lshift_down && still_phys_l {
        push_vk_event(&mut restore_shift, VK_LSHIFT, KEYBD_EVENT_FLAGS(0));
    }
    if rshift_down && still_phys_r {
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
