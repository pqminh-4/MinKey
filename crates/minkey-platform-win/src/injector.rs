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
}

pub fn is_autocomplete_heavy_app(exe_lower: &str) -> bool {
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
            | "excel.exe"
    )
}

/// Injects `backspace_count` deletions followed by `insert_text` and `cursor_move_left` left-arrow steps
/// in a single atomic Win32 `SendInput` batch.
pub fn inject_replacement(
    backspace_count: usize,
    insert_text: &str,
    cursor_move_left: usize,
    mode: InjectionMode,
    foreground_exe_lower: &str,
) {
    let resolved_mode = mode.resolve_for_process(foreground_exe_lower);
    let use_autocomplete_fix =
        backspace_count > 0 && resolved_mode == InjectionMode::AutocompleteSafe;

    let estimated_events =
        (backspace_count + insert_text.len() + cursor_move_left + 8) * 2;
    let mut inputs: Vec<INPUT> = Vec::with_capacity(estimated_events);

    // Release physically held Shift before `VK_BACK` / `VK_LEFT` so apps/terminals don't interpret
    // `Shift+Backspace` or select text with `Shift+Left`, then re-press Shift at the end of the batch!
    let needs_unshifted_nav = backspace_count > 0 || cursor_move_left > 0;
    let lshift_down =
        needs_unshifted_nav && unsafe { GetAsyncKeyState(i32::from(VK_LSHIFT.0)) } < 0;
    let rshift_down =
        needs_unshifted_nav && unsafe { GetAsyncKeyState(i32::from(VK_RSHIFT.0)) } < 0;
    if lshift_down {
        push_vk_event(&mut inputs, VK_LSHIFT, KEYEVENTF_KEYUP);
    }
    if rshift_down {
        push_vk_event(&mut inputs, VK_RSHIFT, KEYEVENTF_KEYUP);
    }

    // 1. Browser / Excel inline autocomplete fix:
    // Inject a harmless non-breaking space `\u{00A0}` to overwrite any highlighted suggestion suffix,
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
    for ch in insert_text.chars() {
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

    // 5. Restore physically held Shift keys so continuous uppercase typing stays unbroken
    if lshift_down {
        push_vk_event(&mut inputs, VK_LSHIFT, KEYBD_EVENT_FLAGS(0));
    }
    if rshift_down {
        push_vk_event(&mut inputs, VK_RSHIFT, KEYBD_EVENT_FLAGS(0));
    }

    if !inputs.is_empty() {
        unsafe {
            let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        }
    }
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
