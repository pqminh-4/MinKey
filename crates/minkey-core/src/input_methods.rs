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
    /// Apply circumflex `^` to matching vowels (`a`, `e`, `o` bitflags).
    Circumflex { a: bool, e: bool, o: bool },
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
            if method == InputMethod::Telex && telex_brackets {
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
                'a' => KeyIntent::Circumflex {
                    a: true,
                    e: false,
                    o: false,
                },
                'e' => KeyIntent::Circumflex {
                    a: false,
                    e: true,
                    o: false,
                },
                'o' => KeyIntent::Circumflex {
                    a: false,
                    e: false,
                    o: true,
                },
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
            '6' => KeyIntent::Circumflex {
                a: true,
                e: true,
                o: true,
            },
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
            '^' => KeyIntent::Circumflex {
                a: true,
                e: true,
                o: true,
            },
            '+' | '*' => KeyIntent::HornOU,
            '(' => KeyIntent::BreveA,
            'd' | 'D' => KeyIntent::StrokeD,
            _ => KeyIntent::Literal,
        },
        InputMethod::Custom => {
            let ca = custom.circumflex_a.to_ascii_lowercase();
            let ce = custom.circumflex_e.to_ascii_lowercase();
            let co = custom.circumflex_o.to_ascii_lowercase();
            let ba = custom.breve_a.to_ascii_lowercase();
            let ho = custom.horn_ou.to_ascii_lowercase();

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
            } else if lower == ca || lower == ce || lower == co {
                KeyIntent::Circumflex {
                    a: lower == ca,
                    e: lower == ce,
                    o: lower == co,
                }
            } else if lower == ba && ba == ho {
                KeyIntent::TelexW {
                    allow_standalone_u_horn: lower == 'w',
                }
            } else if lower == ba {
                KeyIntent::BreveA
            } else if lower == ho {
                KeyIntent::HornOU
            } else {
                KeyIntent::Literal
            }
        }
    }
}

/// Returns whether `ch` can act as part of a word rather than a word separator under `method`.
pub fn is_word_key(
    ch: char,
    method: InputMethod,
    telex_brackets: bool,
    custom: &CustomKeymap,
) -> bool {
    if ch.is_ascii_alphabetic() || crate::chars::VnLetter::from_unicode(ch).is_some() {
        return true;
    }
    match method {
        InputMethod::Telex => telex_brackets && matches!(ch, '[' | ']' | '{' | '}'),
        InputMethod::SimpleTelex => false,
        InputMethod::Vni => ch.is_ascii_digit(),
        InputMethod::Viqr => {
            matches!(
                ch,
                '\'' | '`' | '?' | '~' | '.' | '^' | '+' | '*' | '(' | '\\'
            )
        }
        InputMethod::Custom => custom.contains_key(ch),
    }
}
