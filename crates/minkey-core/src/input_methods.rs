use crate::chars::Tone;
use crate::config::{CustomKeymap, InputMethod};

/// Semantic intent classified from a raw character under the active `InputMethod`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyIntent {
    /// Apply or toggle a tone mark (`Sắc, Huyền, Hỏi, Ngã, Nặng`).
    Tone(Tone),
    /// Strip existing tone back to `Tone::Ngang` (`z` in Telex, `0` in VNI).
    RemoveTone,
    /// Toggle `đ` stroke on initial `d`.
    StrokeD,
    /// Apply circumflex `^` to matching vowel (`Some('a'|'e'|'o')` in Telex, `None` = any of a/e/o in VNI/VIQR).
    Circumflex(Option<char>),
    /// Apply Telex `w` transformation (`ươ`, `ă`, `ơ`, `ư`, or standalone `ư`).
    TelexW { allow_standalone_u_horn: bool },
    /// Apply breve `˘` specifically to `a` (`8` in VNI, `(` in VIQR).
    BreveA,
    /// Apply horn `̛` specifically to `o` / `u` (`7` in VNI, `+` in VIQR).
    HornOU,
    /// Direct bracket vowel insertion (`[` -> `ơ`, `]` -> `ư`).
    BracketVowel { base: char, uppercase: bool },
    /// Ordinary character (not a special mark key, or fallback).
    Literal,
}

pub fn classify_key(
    ch: char,
    method: InputMethod,
    telex_brackets: bool,
    custom: &CustomKeymap,
) -> KeyIntent {
    let lower = ch.to_ascii_lowercase();
    match method {
        InputMethod::Telex | InputMethod::SimpleTelex => {
            if telex_brackets {
                match ch {
                    '[' => {
                        return KeyIntent::BracketVowel {
                            base: 'o',
                            uppercase: false,
                        };
                    }
                    '{' => {
                        return KeyIntent::BracketVowel {
                            base: 'o',
                            uppercase: true,
                        };
                    }
                    ']' => {
                        return KeyIntent::BracketVowel {
                            base: 'u',
                            uppercase: false,
                        };
                    }
                    '}' => {
                        return KeyIntent::BracketVowel {
                            base: 'u',
                            uppercase: true,
                        };
                    }
                    _ => {}
                }
            }
            match lower {
                's' => KeyIntent::Tone(Tone::Sac),
                'f' => KeyIntent::Tone(Tone::Huyen),
                'r' => KeyIntent::Tone(Tone::Hoi),
                'x' => KeyIntent::Tone(Tone::Nga),
                'j' => KeyIntent::Tone(Tone::Nang),
                'z' => KeyIntent::RemoveTone,
                'd' => KeyIntent::StrokeD,
                'a' => KeyIntent::Circumflex(Some('a')),
                'e' => KeyIntent::Circumflex(Some('e')),
                'o' => KeyIntent::Circumflex(Some('o')),
                'w' => KeyIntent::TelexW {
                    allow_standalone_u_horn: method == InputMethod::Telex,
                },
                _ => KeyIntent::Literal,
            }
        }
        InputMethod::Vni => match ch {
            '1' => KeyIntent::Tone(Tone::Sac),
            '2' => KeyIntent::Tone(Tone::Huyen),
            '3' => KeyIntent::Tone(Tone::Hoi),
            '4' => KeyIntent::Tone(Tone::Nga),
            '5' => KeyIntent::Tone(Tone::Nang),
            '0' => KeyIntent::RemoveTone,
            '6' => KeyIntent::Circumflex(None),
            '7' => KeyIntent::HornOU,
            '8' => KeyIntent::BreveA,
            '9' => KeyIntent::StrokeD,
            _ => KeyIntent::Literal,
        },
        InputMethod::Viqr => match ch {
            '\'' => KeyIntent::Tone(Tone::Sac),
            '`' => KeyIntent::Tone(Tone::Huyen),
            '?' => KeyIntent::Tone(Tone::Hoi),
            '~' => KeyIntent::Tone(Tone::Nga),
            '.' => KeyIntent::Tone(Tone::Nang),
            '^' => KeyIntent::Circumflex(None),
            '+' | '*' => KeyIntent::HornOU,
            '(' => KeyIntent::BreveA,
            'd' | 'D' => KeyIntent::StrokeD,
            _ => KeyIntent::Literal,
        },
        InputMethod::Custom => {
            if lower == custom.tone_sac.to_ascii_lowercase() {
                KeyIntent::Tone(Tone::Sac)
            } else if lower == custom.tone_huyen.to_ascii_lowercase() {
                KeyIntent::Tone(Tone::Huyen)
            } else if lower == custom.tone_hoi.to_ascii_lowercase() {
                KeyIntent::Tone(Tone::Hoi)
            } else if lower == custom.tone_nga.to_ascii_lowercase() {
                KeyIntent::Tone(Tone::Nga)
            } else if lower == custom.tone_nang.to_ascii_lowercase() {
                KeyIntent::Tone(Tone::Nang)
            } else if lower == custom.remove_tone.to_ascii_lowercase() {
                KeyIntent::RemoveTone
            } else if lower == custom.stroke_d.to_ascii_lowercase() {
                KeyIntent::StrokeD
            } else if lower == custom.circumflex_a.to_ascii_lowercase() && lower == 'a' {
                KeyIntent::Circumflex(Some('a'))
            } else if lower == custom.circumflex_e.to_ascii_lowercase() && lower == 'e' {
                KeyIntent::Circumflex(Some('e'))
            } else if lower == custom.circumflex_o.to_ascii_lowercase() && lower == 'o' {
                KeyIntent::Circumflex(Some('o'))
            } else if lower == custom.circumflex_a.to_ascii_lowercase()
                && custom.circumflex_a == custom.circumflex_e
                && custom.circumflex_e == custom.circumflex_o
            {
                KeyIntent::Circumflex(None)
            } else if lower == custom.breve_a.to_ascii_lowercase()
                && custom.breve_a == custom.horn_ou
            {
                KeyIntent::TelexW {
                    allow_standalone_u_horn: true,
                }
            } else if lower == custom.breve_a.to_ascii_lowercase() {
                KeyIntent::BreveA
            } else if lower == custom.horn_ou.to_ascii_lowercase() {
                KeyIntent::HornOU
            } else {
                KeyIntent::Literal
            }
        }
    }
}

/// Returns whether `ch` can act as part of a word rather than a word separator under `method`.
pub fn is_word_key(ch: char, method: InputMethod, telex_brackets: bool) -> bool {
    if ch.is_ascii_alphabetic() || crate::chars::VnLetter::from_unicode(ch).is_some() {
        return true;
    }
    match method {
        InputMethod::Telex | InputMethod::SimpleTelex => {
            telex_brackets && matches!(ch, '[' | ']' | '{' | '}')
        }
        InputMethod::Vni => ch.is_ascii_digit(),
        InputMethod::Viqr => matches!(ch, '\'' | '`' | '?' | '~' | '.' | '^' | '+' | '*' | '('),
        InputMethod::Custom => ch.is_ascii_alphanumeric(),
    }
}
