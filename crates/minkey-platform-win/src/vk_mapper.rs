use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, HKL, ToUnicodeEx, VIRTUAL_KEY, VK_ADD, VK_APPS, VK_BACK, VK_BROWSER_BACK,
    VK_BROWSER_FAVORITES, VK_BROWSER_FORWARD, VK_BROWSER_HOME, VK_BROWSER_REFRESH,
    VK_BROWSER_SEARCH, VK_BROWSER_STOP, VK_CAPITAL, VK_CLEAR, VK_CONTROL, VK_DECIMAL, VK_DELETE,
    VK_DIVIDE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_INSERT, VK_LCONTROL, VK_LEFT, VK_LMENU,
    VK_LSHIFT, VK_LWIN, VK_MENU, VK_MULTIPLY, VK_NEXT, VK_NUMLOCK, VK_NUMPAD0, VK_NUMPAD9,
    VK_OEM_1, VK_OEM_2, VK_OEM_3, VK_OEM_4, VK_OEM_5, VK_OEM_6, VK_OEM_7, VK_OEM_8, VK_OEM_102,
    VK_OEM_COMMA, VK_OEM_MINUS, VK_OEM_PERIOD, VK_OEM_PLUS, VK_PACKET, VK_PRIOR, VK_PROCESSKEY,
    VK_RCONTROL, VK_RETURN, VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_SPACE,
    VK_SUBTRACT, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

/// Windows 10 1607+ flag for `ToUnicodeEx`: do NOT mutate kernel dead-key state!
const TOUNICODEEX_NO_MUTATE_DEAD_KEY: u32 = 0x0000_0004;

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
    pub const fn has_command_modifier(self) -> bool {
        self.ctrl || self.alt || self.win
    }
}

pub fn is_ctrl_vk(vk: u32) -> bool {
    vk == u32::from(VK_CONTROL.0)
        || vk == u32::from(VK_LCONTROL.0)
        || vk == u32::from(VK_RCONTROL.0)
}

pub fn is_shift_vk(vk: u32) -> bool {
    vk == u32::from(VK_SHIFT.0) || vk == u32::from(VK_LSHIFT.0) || vk == u32::from(VK_RSHIFT.0)
}

/// Maps a Win32 `vkCode` + `scanCode` respecting the active foreground window's keyboard layout
/// (`UK`, `AZERTY`, `QWERTZ`, `Dvorak`, `Colemak`, ISO `VK_OEM_102`) via Win10+ `ToUnicodeEx`
/// with flag `0x04` (never mutating OS dead-key state!), falling back to US-ANSI `map_virtual_key`.
pub fn map_virtual_key_for_foreground(
    vk_code: u32,
    scan_code: u32,
    mods: ModifierSnapshot,
) -> MappedKey {
    // Fast-path non-character keys, space, enter, tab, numpad & browser keys directly
    let vk = VIRTUAL_KEY(vk_code as u16);
    if !is_layout_sensitive_vk(vk_code, vk) {
        return map_virtual_key(vk_code, mods);
    }

    let hkl = unsafe {
        let fg = GetForegroundWindow();
        let tid = if fg.0.is_null() {
            0
        } else {
            GetWindowThreadProcessId(fg, None)
        };
        GetKeyboardLayout(tid)
    };

    // Fast path for US English QWERTY (`0x0409`) avoids `ToUnicodeEx` overhead altogether
    let lang_id = (hkl.0 as usize) & 0xFFFF;
    let layout_id = ((hkl.0 as usize) >> 16) & 0xFFFF;
    if lang_id == 0x0409 && (layout_id == 0x0409 || layout_id == 0x0000) && vk != VK_OEM_102 {
        return map_virtual_key(vk_code, mods);
    }

    if let Some(ch) = translate_vk_with_layout(vk_code, scan_code, mods, hkl) {
        return MappedKey::Char(ch);
    }

    map_virtual_key(vk_code, mods)
}

fn is_layout_sensitive_vk(vk_code: u32, vk: VIRTUAL_KEY) -> bool {
    (0x30..=0x39).contains(&vk_code)
        || (0x41..=0x5A).contains(&vk_code)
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
                | VK_OEM_8
                | VK_OEM_102
        )
}

fn translate_vk_with_layout(
    vk_code: u32,
    scan_code: u32,
    mods: ModifierSnapshot,
    hkl: HKL,
) -> Option<char> {
    let mut kb_state = [0u8; 256];
    if mods.shift {
        kb_state[usize::from(VK_SHIFT.0)] = 0x80;
        kb_state[usize::from(VK_LSHIFT.0)] = 0x80;
    }
    if mods.caps_lock {
        kb_state[usize::from(VK_CAPITAL.0)] = 0x01;
    }
    let mut buf = [0u16; 8];
    let n = unsafe {
        ToUnicodeEx(
            vk_code,
            scan_code,
            &kb_state,
            &mut buf,
            TOUNICODEEX_NO_MUTATE_DEAD_KEY,
            hkl,
        )
    };
    if n == 1 {
        let ch = char::from_u32(u32::from(buf[0]))?;
        if !ch.is_control() {
            return Some(ch);
        }
    }
    None
}

/// Deterministic US-ANSI `vkCode` mapper (zero OS calls, safe for unit tests and US layout fast-path).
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

    // 3. Navigation, editing, browser & function keys that move the caret or break typing flow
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
            | VK_BROWSER_BACK
            | VK_BROWSER_FORWARD
            | VK_BROWSER_REFRESH
            | VK_BROWSER_STOP
            | VK_BROWSER_SEARCH
            | VK_BROWSER_FAVORITES
            | VK_BROWSER_HOME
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

    // 6. Numpad digits & operators: NEVER trigger VNI tones (`1..9, 0`) or VIQR diacritics (`+`/`*`/`.`)!
    // Resetting the word buffer & passing straight through guarantees clean numeric keypad input.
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

pub fn is_alt_vk(vk: u32) -> bool {
    vk == u32::from(VK_MENU.0) || vk == u32::from(VK_LMENU.0) || vk == u32::from(VK_RMENU.0)
}

/// Formats a Win32 Virtual-Key code into a human-readable UI keycap label (e.g. `Space`, `F6`, `Z`, `` ` ``).
pub fn vk_to_label(vk: u32) -> String {
    match vk {
        0 => String::new(),
        0x20 => "Space".to_string(),
        0x09 => "Tab".to_string(),
        0x0D => "Enter".to_string(),
        0x1B => "Esc".to_string(),
        0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x41..=0x5A => ((vk as u8) as char).to_string(),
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
