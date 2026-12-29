use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, HKL, ToUnicodeEx, VIRTUAL_KEY, VK_ADD, VK_APPS, VK_BACK,
    VK_CAPITAL, VK_CLEAR, VK_CONTROL, VK_DECIMAL, VK_DELETE, VK_DIVIDE, VK_DOWN, VK_END,
    VK_ESCAPE, VK_HOME, VK_INSERT, VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU,
    VK_MULTIPLY, VK_NEXT, VK_NUMLOCK, VK_NUMPAD0, VK_NUMPAD9, VK_OEM_1, VK_OEM_2, VK_OEM_3,
    VK_OEM_4, VK_OEM_5, VK_OEM_6, VK_OEM_7, VK_OEM_102, VK_OEM_COMMA, VK_OEM_MINUS,
    VK_OEM_PERIOD, VK_OEM_PLUS, VK_PACKET, VK_PRIOR, VK_PROCESSKEY, VK_RCONTROL, VK_RETURN,
    VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_SPACE, VK_SUBTRACT, VK_TAB, VK_UP,
};

/// Decoded action from a Win32 virtual key code and active keyboard modifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MappedKey {
    Char(char),
    Backspace,
    /// `Esc` key — may restore the current Vietnamese word back to raw ASCII (`FEAT-01`),
    /// otherwise passes straight through to the OS.
    Escape,
    NavigationOrReset,
    Modifier,
    Ignore,
}

/// Snapshot of physical modifier keys at the instant of a hook event.
#[derive(Debug, Clone, Copy, Default)]
pub struct ModifierSnapshot {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub win: bool,
    pub caps_lock: bool,
    pub num_lock: bool,
}

impl ModifierSnapshot {
    pub fn query_current() -> Self {
        unsafe {
            let shift = is_down(VK_SHIFT) || is_down(VK_LSHIFT) || is_down(VK_RSHIFT);
            let ctrl = is_down(VK_CONTROL) || is_down(VK_LCONTROL) || is_down(VK_RCONTROL);
            let alt = is_down(VK_MENU) || is_down(VK_LMENU) || is_down(VK_RMENU);
            let win = is_down(VK_LWIN) || is_down(VK_RWIN);
            let caps_lock = (GetKeyState(i32::from(VK_CAPITAL.0)) & 1) != 0;
            let num_lock = (GetKeyState(i32::from(VK_NUMLOCK.0)) & 1) != 0;
            Self {
                shift,
                ctrl,
                alt,
                win,
                caps_lock,
                num_lock,
            }
        }
    }

    pub const fn has_command_modifier(self) -> bool {
        self.ctrl || self.alt || self.win
    }
}

#[inline]
unsafe fn is_down(vk: VIRTUAL_KEY) -> bool {
    (unsafe { GetAsyncKeyState(i32::from(vk.0)) } as u16 & 0x8000) != 0
}

pub fn is_ctrl_vk(vk: u32) -> bool {
    vk == u32::from(VK_CONTROL.0) || vk == u32::from(VK_LCONTROL.0) || vk == u32::from(VK_RCONTROL.0)
}

pub fn is_shift_vk(vk: u32) -> bool {
    vk == u32::from(VK_SHIFT.0) || vk == u32::from(VK_LSHIFT.0) || vk == u32::from(VK_RSHIFT.0)
}

/// Maps a Win32 `vkCode` into a `MappedKey` without mutating OS dead-key state.
pub fn map_virtual_key(vk_code: u32, mods: ModifierSnapshot) -> MappedKey {
    let vk = VIRTUAL_KEY(vk_code as u16);

    // 1. Modifiers
    if matches!(
        vk,
        VK_SHIFT
            | VK_LSHIFT
            | VK_RSHIFT
            | VK_CONTROL
            | VK_LCONTROL
            | VK_RCONTROL
            | VK_MENU
            | VK_LMENU
            | VK_RMENU
            | VK_LWIN
            | VK_RWIN
            | VK_CAPITAL
            | VK_NUMLOCK
    ) {
        return MappedKey::Modifier;
    }

    // 2. Backspace & Escape
    if vk == VK_BACK {
        return MappedKey::Backspace;
    }
    if vk == VK_ESCAPE {
        return MappedKey::Escape;
    }

    // 3. Navigation, editing & function keys that move the caret or break typing flow
    if matches!(
        vk,
        VK_LEFT
            | VK_RIGHT
            | VK_UP
            | VK_DOWN
            | VK_HOME
            | VK_END
            | VK_PRIOR
            | VK_NEXT
            | VK_DELETE
            | VK_INSERT
            | VK_CLEAR
            | VK_APPS
            | VK_PACKET
            | VK_PROCESSKEY
            | VK_OEM_102
    ) || (0x70..=0x87).contains(&vk_code)
    {
        return MappedKey::NavigationOrReset;
    }

    // 4. Alphabetic keys `A`..`Z` (`0x41`..=`0x5A`)
    if (0x41..=0x5A).contains(&vk_code) {
        let upper = mods.shift ^ mods.caps_lock;
        let base_ascii = (vk_code as u8) - b'A' + if upper { b'A' } else { b'a' };
        return MappedKey::Char(base_ascii as char);
    }

    // 5. Top-row digits `0`..`9` (`0x30`..=`0x39`)
    if (0x30..=0x39).contains(&vk_code) {
        let ch = if mods.shift {
            match vk_code - 0x30 {
                0 => ')',
                1 => '!',
                2 => '@',
                3 => '#',
                4 => '$',
                5 => '%',
                6 => '^',
                7 => '&',
                8 => '*',
                9 => '(',
                _ => unreachable!(),
            }
        } else {
            ((vk_code as u8) - 0x30 + b'0') as char
        };
        return MappedKey::Char(ch);
    }

    // 6. Numpad digits & operators: ALWAYS commit/reset the active Vietnamese word buffer and pass
    //    straight through to the target app so Numpad `0`..`9` NEVER trigger VNI tone marks (`P1-03`:
    //    typing `ma` + Numpad `1` in Excel/accounting produces `ma1`, matching UniKey/EVKey!).
    if vk_code >= u32::from(VK_NUMPAD0.0) && vk_code <= u32::from(VK_NUMPAD9.0) {
        return MappedKey::NavigationOrReset;
    }

    match vk {
        VK_SPACE => MappedKey::Char(' '),
        // `Shift + Enter` inserts a soft line break in Zalo, Discord, Slack, Teams — NEVER inject plain `VK_RETURN`!
        VK_RETURN => {
            if mods.shift {
                MappedKey::NavigationOrReset
            } else {
                MappedKey::Char('\n')
            }
        }
        VK_TAB => {
            if mods.shift {
                MappedKey::NavigationOrReset
            } else {
                MappedKey::Char('\t')
            }
        }
        // Numpad math operators should never trigger VIQR diacritics (`+`/`*`/`.`) or snippet expansions!
        VK_MULTIPLY | VK_ADD | VK_SUBTRACT | VK_DECIMAL | VK_DIVIDE => MappedKey::NavigationOrReset,
        VK_OEM_1 => MappedKey::Char(if mods.shift { ':' } else { ';' }),
        VK_OEM_PLUS => MappedKey::Char(if mods.shift { '+' } else { '=' }),
        VK_OEM_COMMA => MappedKey::Char(if mods.shift { '<' } else { ',' }),
        VK_OEM_MINUS => MappedKey::Char(if mods.shift { '_' } else { '-' }),
        VK_OEM_PERIOD => MappedKey::Char(if mods.shift { '>' } else { '.' }),
        VK_OEM_2 => MappedKey::Char(if mods.shift { '?' } else { '/' }),
        VK_OEM_3 => MappedKey::Char(if mods.shift { '~' } else { '`' }),
        VK_OEM_4 => MappedKey::Char(if mods.shift { '{' } else { '[' }),
        VK_OEM_5 => MappedKey::Char(if mods.shift { '|' } else { '\\' }),
        VK_OEM_6 => MappedKey::Char(if mods.shift { '}' } else { ']' }),
        VK_OEM_7 => MappedKey::Char(if mods.shift { '"' } else { '\'' }),
        _ => MappedKey::Ignore,
    }
}

/// Returns `true` when the Win32 `HKL` refers to the standard US-QWERTY physical layout (`0x0409`).
#[inline]
pub fn is_us_qwerty_layout(hkl: HKL) -> bool {
    let raw = hkl.0 as usize;
    if raw == 0 {
        return true;
    }
    let device_id = (raw >> 16) & 0xFFFF;
    let lang_id = raw & 0xFFFF;
    // Standard US keyboard layout has device_id == 0x0409 (even when display language is VI/EN-GB),
    // and non-aliased layouts (high nibble != 0xF) with lang_id == 0x0409 are also US-QWERTY.
    device_id == 0x0409 || (device_id == 0 && lang_id == 0x0409)
}

/// Maps a Win32 `(vk_code, scan_code)` respecting the foreground window's physical keyboard layout
/// (`AZERTY`, `QWERTZ`, `UK`, `JIS`, `ISO`, `Dvorak`, `Colemak`, etc. — `P1-07`).
/// Keeps a zero-overhead fast path for standard US-QWERTY (`0x0409`), and uses `ToUnicodeEx` with
/// Windows 10 1607+ flag `0x04` (read-only, never mutates OS dead-key state!) for non-US layouts.
pub fn map_virtual_key_for_layout(
    vk_code: u32,
    scan_code: u32,
    mods: ModifierSnapshot,
    hkl: HKL,
) -> MappedKey {
    if is_us_qwerty_layout(hkl) {
        return map_virtual_key(vk_code, mods);
    }

    let vk = VIRTUAL_KEY(vk_code as u16);

    // Modifiers, Backspace, Escape, Space, Return, Tab, Numpad, and Navigation keys behave identically across layouts
    // (EXCEPT `VK_OEM_102`, which is a real printable `< > | \` key on ISO/UK/DE/FR keyboards!).
    if vk != VK_OEM_102
        && !((0x41..=0x5A).contains(&vk_code)
            || (0x30..=0x39).contains(&vk_code)
            || matches!(
                vk,
                VK_OEM_1
                    | VK_OEM_PLUS
                    | VK_OEM_COMMA
                    | VK_OEM_MINUS
                    | VK_OEM_PERIOD
                    | VK_OEM_2
                    | VK_OEM_3
                    | VK_OEM_4
                    | VK_OEM_5
                    | VK_OEM_6
                    | VK_OEM_7
            ))
    {
        return map_virtual_key(vk_code, mods);
    }

    // Build a clean minimal 256-byte keyboard state array from `mods` and invoke `ToUnicodeEx(..., 0x04)`
    // (`0x04` = do not change keyboard state -> safe inside `WH_KEYBOARD_LL` on Windows 10/11).
    let mut key_state = [0u8; 256];
    if mods.shift {
        key_state[usize::from(VK_SHIFT.0)] = 0x80;
    }
    if mods.caps_lock {
        key_state[usize::from(VK_CAPITAL.0)] = 0x01;
    }
    if mods.ctrl && mods.alt {
        // AltGr layer for European layouts
        key_state[usize::from(VK_CONTROL.0)] = 0x80;
        key_state[usize::from(VK_MENU.0)] = 0x80;
    }

    let mut buf = [0u16; 8];
    let rc = unsafe { ToUnicodeEx(vk_code, scan_code, &key_state, &mut buf, 0x04, hkl) };
    if rc == 1 {
        if let Some(ch) = char::from_u32(u32::from(buf[0]))
            && !ch.is_control()
        {
            return MappedKey::Char(ch);
        }
    } else if rc < 0 {
        // Dead key on non-US layout: reset active Vietnamese word buffer and let OS dead key compose naturally
        return MappedKey::NavigationOrReset;
    }

    if vk == VK_OEM_102 {
        return MappedKey::NavigationOrReset;
    }
    map_virtual_key(vk_code, mods)
}

pub fn is_alt_vk(vk: u32) -> bool {
    vk == u32::from(VK_MENU.0) || vk == u32::from(VK_LMENU.0) || vk == u32::from(VK_RMENU.0)
}

/// Formats a Win32 Virtual-Key code into a human-readable UI keycap label (e.g. `Space`, `F6`, `Z`, `Insert`, `Num1`).
pub fn vk_to_label(vk: u32) -> String {
    match vk {
        0 => String::new(),
        0x20 => "Space".to_string(),
        0x09 => "Tab".to_string(),
        0x0D => "Enter".to_string(),
        0x1B => "Esc".to_string(),
        0x21 => "PageUp".to_string(),
        0x22 => "PageDown".to_string(),
        0x23 => "End".to_string(),
        0x24 => "Home".to_string(),
        0x2D => "Insert".to_string(),
        0x2E => "Delete".to_string(),
        0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x41..=0x5A => ((vk as u8) as char).to_string(),
        0x60..=0x69 => format!("Num{}", vk - 0x60),
        0x70..=0x87 => format!("F{}", vk - 0x70 + 1),
        0xC0 => "`".to_string(),
        0xBA => ";".to_string(),
        0xBB => "=".to_string(),
        0xBC => ",".to_string(),
        0xBD => "-".to_string(),
        0xBE => ".".to_string(),
        0xBF => "/".to_string(),
        0xDB => "[".to_string(),
        0xDC => "\\".to_string(),
        0xDD => "]".to_string(),
        0xDE => "'".to_string(),
        other => format!("VK_{other:02X}"),
    }
}
