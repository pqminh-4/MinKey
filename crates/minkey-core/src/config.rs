use serde::{Deserialize, Serialize};

/// Supported Vietnamese input methods.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum InputMethod {
    #[default]
    Telex,
    SimpleTelex,
    Vni,
    Viqr,
    Custom,
}

/// Orthographic style for open syllables with medial glides (`hoa`, `hoe`, `uy`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ToneStyle {
    /// Chuẩn mới (Bộ GD&ĐT): `hoà`, `khoẻ`, `thuỷ`
    #[default]
    Modern,
    /// Chuẩn truyền thống (Cũ): `hòa`, `khỏe`, `thủy`
    Traditional,
}

/// Output character encodings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Charset {
    /// Precomposed Unicode (NFC) - Standard universal UTF-8
    #[default]
    Unicode,
    /// Decomposed / Composite Unicode (NFD)
    UnicodeComposite,
    /// Legacy 2-byte VNI Windows encoding
    VniWindows,
    /// Legacy 1-byte TCVN3 (ABC) encoding
    Tcvn3,
    /// Windows-1258 Vietnamese code page
    Cp1258,
}

/// Custom user-definable key bindings for Vietnamese marks and tones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomKeymap {
    pub tone_sac: char,
    pub tone_huyen: char,
    pub tone_hoi: char,
    pub tone_nga: char,
    pub tone_nang: char,
    pub remove_tone: char,
    pub circumflex_a: char,
    pub circumflex_e: char,
    pub circumflex_o: char,
    pub breve_a: char,
    pub horn_ou: char,
    pub stroke_d: char,
}

impl CustomKeymap {
    /// Returns `true` if `ch` (case-insensitive for ASCII) matches any configured binding.
    pub fn contains_key(&self, ch: char) -> bool {
        let lower = ch.to_ascii_lowercase();
        [
            self.tone_sac,
            self.tone_huyen,
            self.tone_hoi,
            self.tone_nga,
            self.tone_nang,
            self.remove_tone,
            self.circumflex_a,
            self.circumflex_e,
            self.circumflex_o,
            self.breve_a,
            self.horn_ou,
            self.stroke_d,
        ]
        .iter()
        .any(|k| k.to_ascii_lowercase() == lower)
    }

    /// Returns duplicate bindings where the same key (case-insensitive ASCII) is assigned
    /// to incompatible actions (`breve_a` and `horn_ou` are intentionally allowed to share a key like `w`).
    pub fn find_conflicts(&self) -> Vec<(char, Vec<&'static str>)> {
        let bindings: [(&'static str, char); 12] = [
            ("tone_sac", self.tone_sac),
            ("tone_huyen", self.tone_huyen),
            ("tone_hoi", self.tone_hoi),
            ("tone_nga", self.tone_nga),
            ("tone_nang", self.tone_nang),
            ("remove_tone", self.remove_tone),
            ("circumflex_a", self.circumflex_a),
            ("circumflex_e", self.circumflex_e),
            ("circumflex_o", self.circumflex_o),
            ("breve_a", self.breve_a),
            ("horn_ou", self.horn_ou),
            ("stroke_d", self.stroke_d),
        ];
        let mut groups: Vec<(char, Vec<&'static str>)> = Vec::new();
        for (name, key) in bindings {
            let norm = key.to_ascii_lowercase();
            if let Some((_, names)) = groups.iter_mut().find(|(k, _)| *k == norm) {
                names.push(name);
            } else {
                groups.push((norm, vec![name]));
            }
        }
        groups
            .into_iter()
            .filter(|(_, names)| {
                if names.len() <= 1 {
                    return false;
                }
                // Sharing a key exclusively among `circumflex_*` (e.g. `6` or `^`)
                // or between `breve_a` & `horn_ou` (e.g. `w`) is valid by design.
                let all_circumflex = names
                    .iter()
                    .all(|n| matches!(*n, "circumflex_a" | "circumflex_e" | "circumflex_o"));
                let breve_and_horn_only = names.iter().all(|n| matches!(*n, "breve_a" | "horn_ou"));
                !(all_circumflex || breve_and_horn_only)
            })
            .collect()
    }
}

impl Default for CustomKeymap {
    fn default() -> Self {
        Self {
            tone_sac: 's',
            tone_huyen: 'f',
            tone_hoi: 'r',
            tone_nga: 'x',
            tone_nang: 'j',
            remove_tone: 'z',
            circumflex_a: 'a',
            circumflex_e: 'e',
            circumflex_o: 'o',
            breve_a: 'w',
            horn_ou: 'w',
            stroke_d: 'd',
        }
    }
}

/// Runtime configuration for the MinKey core typing engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EngineConfig {
    /// Master Vietnamese mode (`true` = VI, `false` = EN).
    pub vietnamese_enabled: bool,
    /// Active input method (Telex, VNI, VIQR, Custom).
    pub input_method: InputMethod,
    /// Active output character encoding.
    pub charset: Charset,
    /// Tone placement rule (`Modern` `hoà` vs `Traditional` `hòa`).
    pub tone_style: ToneStyle,
    /// Allow placing tone/modifier keys anywhere within the syllable (`true` recommended).
    pub free_tone_marking: bool,
    /// Enable Vietnamese phonotactic spelling validation.
    pub spellcheck_enabled: bool,
    /// Automatically restore original English keystrokes when phonotactics fail.
    pub smart_english_restore: bool,
    /// Allow foreign initial consonants (`f`, `j`, `w`, `z`) as valid Vietnamese initials.
    pub allow_foreign_consonants: bool,
    /// Enable shorthand initial consonants (`cc=ch, gg=gi, kk=kh, nn=ng, qq=qu, pp=ph, tt=th`).
    pub quick_start_consonants: bool,
    /// Enable shorthand final consonants (`g=ng, h=nh, k=ch`).
    pub quick_end_consonants: bool,
    /// Enable bracket keys `[` -> `ơ` and `]` -> `ư` in Telex mode.
    pub telex_bracket_vowels: bool,
    /// Expand dynamic snippets / macros on word boundary.
    pub snippets_enabled: bool,
    /// Allow snippet expansion even while in English (`EN`) mode.
    pub snippets_in_english_mode: bool,
    /// Automatically capitalize the first letter after sentence-ending punctuation or Enter.
    pub auto_capitalize: bool,
    /// User-defined English / technical words that should always stay literal ASCII.
    pub user_english_whitelist: Vec<String>,
    /// User-defined Vietnamese slang / proper nouns exempt from spellcheck auto-restore.
    pub user_vietnamese_words: Vec<String>,
    /// User-defined keymap when `input_method == InputMethod::Custom`.
    pub custom_keymap: CustomKeymap,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            vietnamese_enabled: true,
            input_method: InputMethod::Telex,
            charset: Charset::Unicode,
            tone_style: ToneStyle::Modern,
            free_tone_marking: true,
            spellcheck_enabled: true,
            smart_english_restore: true,
            allow_foreign_consonants: false,
            quick_start_consonants: false,
            quick_end_consonants: false,
            telex_bracket_vowels: true,
            snippets_enabled: true,
            snippets_in_english_mode: false,
            auto_capitalize: false,
            user_english_whitelist: Vec::new(),
            user_vietnamese_words: Vec::new(),
            custom_keymap: CustomKeymap::default(),
        }
    }
}
