use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

/// Six phonological tones of Vietnamese.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    #[default]
    Ngang = 0,
    Sac = 1,
    Huyen = 2,
    Hoi = 3,
    Nga = 4,
    Nang = 5,
}

impl Tone {
    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn vietnamese_name(self) -> &'static str {
        match self {
            Self::Ngang => "Ngang",
            Self::Sac => "Sắc",
            Self::Huyen => "Huyền",
            Self::Hoi => "Hỏi",
            Self::Nga => "Ngã",
            Self::Nang => "Nặng",
        }
    }
}

/// Six base Latin vowel families used in Vietnamese.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BaseVowel {
    A,
    E,
    I,
    O,
    U,
    Y,
}

impl BaseVowel {
    pub const fn as_ascii_lower(self) -> char {
        match self {
            Self::A => 'a',
            Self::E => 'e',
            Self::I => 'i',
            Self::O => 'o',
            Self::U => 'u',
            Self::Y => 'y',
        }
    }

    pub const fn from_ascii(ch: char) -> Option<Self> {
        match ch.to_ascii_lowercase() {
            'a' => Some(Self::A),
            'e' => Some(Self::E),
            'i' => Some(Self::I),
            'o' => Some(Self::O),
            'u' => Some(Self::U),
            'y' => Some(Self::Y),
            _ => None,
        }
    }
}

/// Diacritic vowel quality modification (independent of tone).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum VowelMod {
    #[default]
    None,
    /// `^` (`â`, `ê`, `ô`)
    Circumflex,
    /// `˘` (`ă`)
    Breve,
    /// `̛` (`ơ`, `ư`)
    Horn,
}

/// A structured letter inside a Vietnamese syllable buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VnLetter {
    Vowel {
        base: BaseVowel,
        modifier: VowelMod,
        tone: Tone,
        uppercase: bool,
        /// Tracks if this `ư` was produced by a standalone `w` keystroke in Telex.
        from_standalone_w: bool,
    },
    Consonant {
        base: char, // lowercase ASCII consonant ('b'..'z')
        d_stroke: bool,
        uppercase: bool,
    },
}

const VOWEL_TABLE_LOWER: [[char; 6]; 12] = [
    // 0: a
    ['a', 'á', 'à', 'ả', 'ã', 'ạ'],
    // 1: ă
    ['ă', 'ắ', 'ằ', 'ẳ', 'ẵ', 'ặ'],
    // 2: â
    ['â', 'ấ', 'ầ', 'ẩ', 'ẫ', 'ậ'],
    // 3: e
    ['e', 'é', 'è', 'ẻ', 'ẽ', 'ẹ'],
    // 4: ê
    ['ê', 'ế', 'ề', 'ể', 'ễ', 'ệ'],
    // 5: i
    ['i', 'í', 'ì', 'ỉ', 'ĩ', 'ị'],
    // 6: o
    ['o', 'ó', 'ò', 'ỏ', 'õ', 'ọ'],
    // 7: ô
    ['ô', 'ố', 'ồ', 'ổ', 'ỗ', 'ộ'],
    // 8: ơ
    ['ơ', 'ớ', 'ờ', 'ở', 'ỡ', 'ợ'],
    // 9: u
    ['u', 'ú', 'ù', 'ủ', 'ũ', 'ụ'],
    // 10: ư
    ['ư', 'ứ', 'ừ', 'ử', 'ữ', 'ự'],
    // 11: y
    ['y', 'ý', 'ỳ', 'ỷ', 'ỹ', 'ỵ'],
];

const VOWEL_TABLE_UPPER: [[char; 6]; 12] = [
    ['A', 'Á', 'À', 'Ả', 'Ã', 'Ạ'],
    ['Ă', 'Ắ', 'Ằ', 'Ẳ', 'Ẵ', 'Ặ'],
    ['Â', 'Ấ', 'Ầ', 'Ẩ', 'Ẫ', 'Ậ'],
    ['E', 'É', 'È', 'Ẻ', 'Ẽ', 'Ẹ'],
    ['Ê', 'Ế', 'Ề', 'Ể', 'Ễ', 'Ệ'],
    ['I', 'Í', 'Ì', 'Ỉ', 'Ĩ', 'Ị'],
    ['O', 'Ó', 'Ò', 'Ỏ', 'Õ', 'Ọ'],
    ['Ô', 'Ố', 'Ồ', 'Ổ', 'Ỗ', 'Ộ'],
    ['Ơ', 'Ớ', 'Ờ', 'Ở', 'Ỡ', 'Ợ'],
    ['U', 'Ú', 'Ù', 'Ủ', 'Ũ', 'Ụ'],
    ['Ư', 'Ứ', 'Ừ', 'Ử', 'Ữ', 'Ự'],
    ['Y', 'Ý', 'Ỳ', 'Ỷ', 'Ỹ', 'Ỵ'],
];

const VOWEL_SPECS: [(BaseVowel, VowelMod); 12] = [
    (BaseVowel::A, VowelMod::None),
    (BaseVowel::A, VowelMod::Breve),
    (BaseVowel::A, VowelMod::Circumflex),
    (BaseVowel::E, VowelMod::None),
    (BaseVowel::E, VowelMod::Circumflex),
    (BaseVowel::I, VowelMod::None),
    (BaseVowel::O, VowelMod::None),
    (BaseVowel::O, VowelMod::Circumflex),
    (BaseVowel::O, VowelMod::Horn),
    (BaseVowel::U, VowelMod::None),
    (BaseVowel::U, VowelMod::Horn),
    (BaseVowel::Y, VowelMod::None),
];

const ALL_TONES: [Tone; 6] = [
    Tone::Ngang,
    Tone::Sac,
    Tone::Huyen,
    Tone::Hoi,
    Tone::Nga,
    Tone::Nang,
];

const fn vowel_row_index(base: BaseVowel, modifier: VowelMod) -> Option<usize> {
    match (base, modifier) {
        (BaseVowel::A, VowelMod::None) => Some(0),
        (BaseVowel::A, VowelMod::Breve) => Some(1),
        (BaseVowel::A, VowelMod::Circumflex) => Some(2),
        (BaseVowel::E, VowelMod::None) => Some(3),
        (BaseVowel::E, VowelMod::Circumflex) => Some(4),
        (BaseVowel::I, VowelMod::None) => Some(5),
        (BaseVowel::O, VowelMod::None) => Some(6),
        (BaseVowel::O, VowelMod::Circumflex) => Some(7),
        (BaseVowel::O, VowelMod::Horn) => Some(8),
        (BaseVowel::U, VowelMod::None) => Some(9),
        (BaseVowel::U, VowelMod::Horn) => Some(10),
        (BaseVowel::Y, VowelMod::None) => Some(11),
        _ => None,
    }
}

impl VnLetter {
    pub fn from_ascii(ch: char) -> Option<Self> {
        if !ch.is_ascii_alphabetic() {
            return None;
        }
        let uppercase = ch.is_ascii_uppercase();
        if let Some(base) = BaseVowel::from_ascii(ch) {
            Some(Self::Vowel {
                base,
                modifier: VowelMod::None,
                tone: Tone::Ngang,
                uppercase,
                from_standalone_w: false,
            })
        } else {
            Some(Self::Consonant {
                base: ch.to_ascii_lowercase(),
                d_stroke: false,
                uppercase,
            })
        }
    }

    pub fn from_unicode(ch: char) -> Option<Self> {
        if ch.is_ascii_alphabetic() {
            return Self::from_ascii(ch);
        }
        if ch == 'đ' {
            return Some(Self::Consonant {
                base: 'd',
                d_stroke: true,
                uppercase: false,
            });
        }
        if ch == 'Đ' {
            return Some(Self::Consonant {
                base: 'd',
                d_stroke: true,
                uppercase: true,
            });
        }
        for (row, &(base, modifier)) in VOWEL_SPECS.iter().enumerate() {
            for (col, &tone) in ALL_TONES.iter().enumerate() {
                if VOWEL_TABLE_LOWER[row][col] == ch {
                    return Some(Self::Vowel {
                        base,
                        modifier,
                        tone,
                        uppercase: false,
                        from_standalone_w: false,
                    });
                }
                if VOWEL_TABLE_UPPER[row][col] == ch {
                    return Some(Self::Vowel {
                        base,
                        modifier,
                        tone,
                        uppercase: true,
                        from_standalone_w: false,
                    });
                }
            }
        }
        None
    }

    pub const fn to_unicode(self) -> char {
        match self {
            Self::Vowel {
                base,
                modifier,
                tone,
                uppercase,
                ..
            } => {
                if let Some(row) = vowel_row_index(base, modifier) {
                    if uppercase {
                        VOWEL_TABLE_UPPER[row][tone.index()]
                    } else {
                        VOWEL_TABLE_LOWER[row][tone.index()]
                    }
                } else if uppercase {
                    base.as_ascii_lower().to_ascii_uppercase()
                } else {
                    base.as_ascii_lower()
                }
            }
            Self::Consonant {
                base,
                d_stroke,
                uppercase,
            } => {
                if d_stroke && base == 'd' {
                    if uppercase { 'Đ' } else { 'đ' }
                } else if uppercase {
                    base.to_ascii_uppercase()
                } else {
                    base
                }
            }
        }
    }

    /// Lowercase Vietnamese vowel without tone (`a, ă, â, e, ê, i, o, ô, ơ, u, ư, y`) or consonant (`b..z, đ`).
    pub const fn toneless_lower_char(self) -> char {
        match self {
            Self::Vowel { base, modifier, .. } => {
                if let Some(row) = vowel_row_index(base, modifier) {
                    VOWEL_TABLE_LOWER[row][0]
                } else {
                    base.as_ascii_lower()
                }
            }
            Self::Consonant { base, d_stroke, .. } => {
                if d_stroke && base == 'd' {
                    'đ'
                } else {
                    base
                }
            }
        }
    }

    pub const fn is_vowel(self) -> bool {
        matches!(self, Self::Vowel { .. })
    }

    pub const fn is_uppercase(self) -> bool {
        match self {
            Self::Vowel { uppercase, .. } | Self::Consonant { uppercase, .. } => uppercase,
        }
    }

    pub const fn has_diacritic_modifier(self) -> bool {
        match self {
            Self::Vowel { modifier, .. } => !matches!(modifier, VowelMod::None),
            Self::Consonant { d_stroke, .. } => d_stroke,
        }
    }

    pub fn set_tone(&mut self, new_tone: Tone) {
        if let Self::Vowel { tone, .. } = self {
            *tone = new_tone;
        }
    }

    pub const fn tone(self) -> Tone {
        match self {
            Self::Vowel { tone, .. } => tone,
            Self::Consonant { .. } => Tone::Ngang,
        }
    }
}

/// Strip all Vietnamese tones and vowel/consonant diacritics, preserving ASCII case.
pub fn strip_diacritics(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.nfc() {
        if let Some(letter) = VnLetter::from_unicode(ch) {
            match letter {
                VnLetter::Vowel {
                    base, uppercase, ..
                } => {
                    let c = base.as_ascii_lower();
                    out.push(if uppercase { c.to_ascii_uppercase() } else { c });
                }
                VnLetter::Consonant {
                    base, uppercase, ..
                } => {
                    out.push(if uppercase {
                        base.to_ascii_uppercase()
                    } else {
                        base
                    });
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}
