use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use crate::chars::{BaseVowel, Tone, VnLetter, VowelMod, strip_diacritics};
use crate::config::Charset;
use crate::phonotactics::validate_complete_word;

/// High-level text transformation utilities for the MinKey Clipboard Toolkit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextCaseTransform {
    Keep,
    UpperCase,
    LowerCase,
    TitleCase,
    SentenceCase,
}

/// Encodes a precomposed UTF-8 string into the target `Charset` representation.
pub fn encode_utf8_to_charset(input: &str, target: Charset) -> String {
    match target {
        Charset::Unicode => input.nfc().collect(),
        Charset::UnicodeComposite => input.nfd().collect(),
        Charset::VniWindows => encode_vni_windows(input),
        Charset::Tcvn3 => encode_tcvn3(input),
        Charset::Cp1258 => encode_cp1258(input),
    }
}

/// Decodes a string from `source` `Charset` into standard precomposed UTF-8 (`Unicode` NFC).
pub fn decode_charset_to_utf8(input: &str, source: Charset) -> String {
    match source {
        Charset::Unicode | Charset::UnicodeComposite => input.nfc().collect(),
        Charset::VniWindows => decode_vni_windows(input),
        Charset::Tcvn3 => decode_tcvn3(input),
        Charset::Cp1258 => decode_cp1258(input),
    }
}

/// Automatically detects the most likely Vietnamese `Charset` of `input` (for Clipboard Quick-Convert
/// and Toolkit Auto-Detect). Defaults to `Charset::Unicode` for pure ASCII or ambiguous text.
pub fn detect_charset(input: &str) -> Charset {
    if input.is_empty() {
        return Charset::Unicode;
    }

    let mut has_combining = false;
    let mut has_vn_precomposed = false;
    let mut has_latin1_ext = false;

    for ch in input.chars() {
        let code = ch as u32;
        if (0x0300..=0x036F).contains(&code) {
            has_combining = true;
        } else if (0x1EA0..=0x1EF9).contains(&code)
            || matches!(
                code,
                0x0102..=0x0103
                    | 0x0110..=0x0111
                    | 0x0128..=0x0129
                    | 0x0168..=0x0169
                    | 0x01A0..=0x01A1
                    | 0x01AF..=0x01B0
            )
        {
            has_vn_precomposed = true;
        } else if (0x00A1..=0x00FE).contains(&code) {
            has_latin1_ext = true;
        }
    }

    if has_combining {
        return Charset::UnicodeComposite;
    }
    if has_vn_precomposed {
        return Charset::Unicode;
    }
    if !has_latin1_ext {
        return Charset::Unicode;
    }

    // Score Unicode NFC alongside legacy encodings (`VniWindows`, `Tcvn3`, `Cp1258`) using both
    // character-level Latin-1 cleanliness and Vietnamese syllable phonotactics so Unicode NFC
    // phrases using only Latin-1 accented letters (`"Cô giáo"`, `"Bánh mì"`, `"Mùa hè"`) are
    // never misclassified as `Tcvn3` or `VniWindows`.
    let score_decoded = |candidate: Charset| -> i32 {
        let decoded = decode_charset_to_utf8(input, candidate);
        let mut vn_marks = 0i32;
        let mut leftover_latin1 = 0i32;
        let mut phonotactic_score = 0i32;

        for ch in decoded.chars() {
            if let Some(vn) = VnLetter::from_unicode(ch) {
                match vn {
                    VnLetter::Vowel { modifier, tone, .. }
                        if modifier != VowelMod::None || tone != Tone::Ngang =>
                    {
                        vn_marks += 3
                    }
                    VnLetter::Consonant { d_stroke: true, .. } => vn_marks += 4,
                    _ => {}
                }
            } else if (0x00A1..=0x00FE).contains(&(ch as u32)) {
                leftover_latin1 += 8;
            }
        }

        // Validate every word containing Vietnamese diacritics/tones using phonotactics
        let mut word_buf: Vec<VnLetter> = Vec::new();
        let mut word_has_vn = false;
        let mut word_invalid_char = false;
        let flush_word = |buf: &mut Vec<VnLetter>,
                          has_vn: &mut bool,
                          invalid_ch: &mut bool,
                          acc: &mut i32| {
            if *has_vn {
                if *invalid_ch {
                    *acc -= 8;
                } else {
                    let mut tones = 0usize;
                    let mut active_tone = Tone::Ngang;
                    for &l in buf.iter() {
                        if l.tone() != Tone::Ngang {
                            tones += 1;
                            active_tone = l.tone();
                        }
                    }
                    if tones > 1 {
                        *acc -= 10;
                    } else {
                        let raw_lower = strip_diacritics(
                            &buf.iter().map(|l| l.to_unicode()).collect::<String>(),
                        )
                        .to_ascii_lowercase();
                        if validate_complete_word(buf, active_tone, &raw_lower, false).is_valid() {
                            *acc += 6;
                        } else {
                            *acc -= 6;
                        }
                    }
                }
            }
            buf.clear();
            *has_vn = false;
            *invalid_ch = false;
        };

        for ch in decoded.chars() {
            if let Some(vn) = VnLetter::from_unicode(ch) {
                if vn.has_diacritic_modifier() || vn.tone() != Tone::Ngang {
                    word_has_vn = true;
                }
                word_buf.push(vn);
            } else if (0x00A1..=0x00FE).contains(&(ch as u32)) {
                word_invalid_char = true;
            } else {
                flush_word(
                    &mut word_buf,
                    &mut word_has_vn,
                    &mut word_invalid_char,
                    &mut phonotactic_score,
                );
            }
        }
        flush_word(
            &mut word_buf,
            &mut word_has_vn,
            &mut word_invalid_char,
            &mut phonotactic_score,
        );

        vn_marks + phonotactic_score - leftover_latin1
    };

    // Prior bias toward Unicode NFC on ambiguous phrases (`"Bánh mì"`, `"toán"`, `"Con cá"`),
    // easily overcome by genuine legacy encodings whose raw bytes fail Unicode cleanliness/phonotactics.
    let unicode_score = score_decoded(Charset::Unicode) + 6;
    let mut vni_score = score_decoded(Charset::VniWindows);
    let mut tcvn_score = score_decoded(Charset::Tcvn3);
    let mut cp1258_score = score_decoded(Charset::Cp1258);

    let chars: Vec<char> = input.chars().collect();
    for pair in chars.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if matches!(
            a,
            'a' | 'A'
                | 'e'
                | 'E'
                | 'o'
                | 'O'
                | 'u'
                | 'U'
                | 'y'
                | 'Y'
                | '\u{00F4}'
                | '\u{00D4}'
                | '\u{00F6}'
                | '\u{00D6}'
        ) && matches!(
            b,
            '\u{00E0}'..='\u{00E5}'
                | '\u{00C0}'..='\u{00C5}'
                | '\u{00E8}'..='\u{00EB}'
                | '\u{00C8}'..='\u{00CB}'
                | '\u{00EF}'
                | '\u{00CF}'
                | '\u{00F5}'
                | '\u{00D5}'
                | '\u{00F8}'..='\u{00FC}'
                | '\u{00D8}'..='\u{00DC}'
        ) {
            // Only grant strong VNI pair bonus when `b` isn't already a valid plain Unicode vowel
            // OR when decoding as VNI actually repairs an invalid Unicode cluster.
            vni_score += if VnLetter::from_unicode(b).is_none() {
                4
            } else {
                2
            };
        }
        if matches!(
            a,
            'a' | 'A'
                | 'e'
                | 'E'
                | 'i'
                | 'I'
                | 'o'
                | 'O'
                | 'u'
                | 'U'
                | 'y'
                | 'Y'
                | '\u{00E3}'
                | '\u{00C3}'
                | '\u{00E2}'
                | '\u{00C2}'
                | '\u{00EA}'
                | '\u{00CA}'
                | '\u{00F4}'
                | '\u{00D4}'
                | '\u{00F5}'
                | '\u{00D5}'
                | '\u{00FD}'
                | '\u{00DD}'
        ) && matches!(
            b,
            '\u{00CC}' | '\u{00EC}' | '\u{00D2}' | '\u{00DE}' | '\u{00F2}'
        ) {
            cp1258_score += 4;
        }
    }
    for &ch in &chars {
        if matches!(ch, '\u{00A1}'..='\u{00AE}' | '\u{00B5}'..='\u{00BE}') {
            tcvn_score += 3;
        }
    }

    let best_legacy = [
        (Charset::VniWindows, vni_score),
        (Charset::Tcvn3, tcvn_score),
        (Charset::Cp1258, cp1258_score),
    ]
    .into_iter()
    .max_by_key(|&(_, s)| s);

    match best_legacy {
        Some((cs, score)) if score > 0 && score > unicode_score => cs,
        _ => Charset::Unicode,
    }
}

/// Full text conversion pipeline: `source_charset -> UTF-8 NFC -> optional strip_accents -> optional case transform -> target_charset`.
pub fn convert_text(
    input: &str,
    source: Charset,
    target: Charset,
    remove_diacritics: bool,
    case_transform: TextCaseTransform,
) -> String {
    let mut utf8 = decode_charset_to_utf8(input, source);
    if remove_diacritics {
        utf8 = strip_diacritics(&utf8);
    }
    utf8 = apply_case_transform(&utf8, case_transform);
    encode_utf8_to_charset(&utf8, target)
}

pub fn apply_case_transform(input: &str, mode: TextCaseTransform) -> String {
    match mode {
        TextCaseTransform::Keep => input.to_string(),
        TextCaseTransform::UpperCase => input.to_uppercase(),
        TextCaseTransform::LowerCase => input.to_lowercase(),
        TextCaseTransform::TitleCase => {
            let mut out = String::with_capacity(input.len());
            let mut capitalize_next = true;
            for ch in input.chars() {
                if ch.is_whitespace()
                    || matches!(
                        ch,
                        '-' | '/'
                            | '\\'
                            | '('
                            | '['
                            | '{'
                            | '"'
                            | '“'
                            | '‘'
                            | '«'
                            | ','
                            | ':'
                            | ';'
                            | '_'
                            | '—'
                            | '–'
                    )
                {
                    capitalize_next = true;
                    out.push(ch);
                } else if ch.is_alphabetic() {
                    if capitalize_next {
                        for u in ch.to_uppercase() {
                            out.push(u);
                        }
                        capitalize_next = false;
                    } else {
                        for l in ch.to_lowercase() {
                            out.push(l);
                        }
                    }
                } else {
                    out.push(ch);
                }
            }
            out
        }
        TextCaseTransform::SentenceCase => {
            let mut out = String::with_capacity(input.len());
            let mut cap_next = true;
            let mut iter = input.chars().peekable();
            while let Some(ch) = iter.next() {
                if ch == '\n' {
                    cap_next = true;
                    out.push(ch);
                } else if matches!(ch, '.' | '!' | '?') {
                    // Do not trigger sentence capitalization on decimal numbers (`3.5`),
                    // version strings (`v0.3.1`), or domain names (`example.com`).
                    let next_is_alnum = iter.peek().is_some_and(|nx| nx.is_alphanumeric());
                    if !next_is_alnum {
                        cap_next = true;
                    }
                    out.push(ch);
                } else if ch.is_alphabetic() {
                    if cap_next {
                        for u in ch.to_uppercase() {
                            out.push(u);
                        }
                        cap_next = false;
                    } else {
                        for l in ch.to_lowercase() {
                            out.push(l);
                        }
                    }
                } else {
                    out.push(ch);
                }
            }
            out
        }
    }
}

// ============================================================================
// VNI Windows Bidirectional Mapping
// ============================================================================

fn encode_vni_windows(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for ch in input.nfc() {
        if let Some(vn) = VnLetter::from_unicode(ch) {
            match vn {
                VnLetter::Consonant {
                    base: 'd',
                    d_stroke: true,
                    uppercase,
                } => {
                    out.push(if uppercase { '\u{00D1}' } else { '\u{00F1}' });
                }
                VnLetter::Consonant { .. } => out.push(ch),
                VnLetter::Vowel {
                    base,
                    modifier,
                    tone,
                    uppercase,
                    ..
                } => {
                    push_vni_vowel(&mut out, base, modifier, tone, uppercase);
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn push_vni_vowel(out: &mut String, base: BaseVowel, modifier: VowelMod, tone: Tone, upper: bool) {
    // 1-char special vowels in VNI Windows: `i` with tones
    if base == BaseVowel::I && modifier == VowelMod::None {
        let c = match (tone, upper) {
            (Tone::Ngang, false) => 'i',
            (Tone::Ngang, true) => 'I',
            (Tone::Sac, false) => '\u{00ED}',
            (Tone::Sac, true) => '\u{00CD}',
            (Tone::Huyen, false) => '\u{00EC}',
            (Tone::Huyen, true) => '\u{00CC}',
            (Tone::Hoi, false) => '\u{00E6}',
            (Tone::Hoi, true) => '\u{00C6}',
            (Tone::Nga, false) => '\u{00F3}',
            (Tone::Nga, true) => '\u{00D3}',
            (Tone::Nang, false) => '\u{00F2}',
            (Tone::Nang, true) => '\u{00D2}',
        };
        out.push(c);
        return;
    }

    // `ỵ` / `Ỵ` is 1-byte in VNI Windows (`\u{00EE}` = `î`, `\u{00CE}` = `Î`).
    if base == BaseVowel::Y && tone == Tone::Nang {
        out.push(if upper { '\u{00CE}' } else { '\u{00EE}' });
        return;
    }

    // Determine first char
    let first = match (base, modifier, upper) {
        (BaseVowel::O, VowelMod::Horn, false) => '\u{00F4}',
        (BaseVowel::O, VowelMod::Horn, true) => '\u{00D4}',
        (BaseVowel::U, VowelMod::Horn, false) => '\u{00F6}',
        (BaseVowel::U, VowelMod::Horn, true) => '\u{00D6}',
        (_, _, false) => base.as_ascii_lower(),
        (_, _, true) => base.as_ascii_lower().to_ascii_uppercase(),
    };
    out.push(first);

    // Determine optional second char (authentic VNI-Windows / VNI-Times diacritic + tone suffix)
    let suffix = match modifier {
        VowelMod::Circumflex => match (tone, upper) {
            (Tone::Ngang, false) => Some('\u{00E2}'),
            (Tone::Sac, false) => Some('\u{00E1}'),
            (Tone::Huyen, false) => Some('\u{00E0}'),
            (Tone::Hoi, false) => Some('\u{00E5}'),
            (Tone::Nga, false) => Some('\u{00E3}'),
            (Tone::Nang, false) => Some('\u{00E4}'),
            (Tone::Ngang, true) => Some('\u{00C2}'),
            (Tone::Sac, true) => Some('\u{00C1}'),
            (Tone::Huyen, true) => Some('\u{00C0}'),
            (Tone::Hoi, true) => Some('\u{00C5}'),
            (Tone::Nga, true) => Some('\u{00C3}'),
            (Tone::Nang, true) => Some('\u{00C4}'),
        },
        VowelMod::Breve => match (tone, upper) {
            (Tone::Ngang, false) => Some('\u{00EA}'),
            (Tone::Sac, false) => Some('\u{00E9}'),
            (Tone::Huyen, false) => Some('\u{00E8}'),
            (Tone::Hoi, false) => Some('\u{00FA}'),
            (Tone::Nga, false) => Some('\u{00FC}'),
            (Tone::Nang, false) => Some('\u{00EB}'),
            (Tone::Ngang, true) => Some('\u{00CA}'),
            (Tone::Sac, true) => Some('\u{00C9}'),
            (Tone::Huyen, true) => Some('\u{00C8}'),
            (Tone::Hoi, true) => Some('\u{00DA}'),
            (Tone::Nga, true) => Some('\u{00DC}'),
            (Tone::Nang, true) => Some('\u{00CB}'),
        },
        VowelMod::None | VowelMod::Horn => match (tone, upper) {
            (Tone::Ngang, _) => None,
            (Tone::Sac, false) => Some('\u{00F9}'),
            (Tone::Huyen, false) => Some('\u{00F8}'),
            (Tone::Hoi, false) => Some('\u{00FB}'),
            (Tone::Nga, false) => Some('\u{00F5}'),
            (Tone::Nang, false) => Some('\u{00EF}'),
            (Tone::Sac, true) => Some('\u{00D9}'),
            (Tone::Huyen, true) => Some('\u{00D8}'),
            (Tone::Hoi, true) => Some('\u{00DB}'),
            (Tone::Nga, true) => Some('\u{00D5}'),
            (Tone::Nang, true) => Some('\u{00CF}'),
        },
    };

    if let Some(s) = suffix {
        out.push(s);
    }
}

fn decode_vni_windows(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();

        // Single-char VNI mappings (`đ`, `Đ`, toned `i`/`I`, `ỵ`/`Ỵ`)
        let single = match c {
            '\u{00F1}' => Some('đ'),
            '\u{00D1}' => Some('Đ'),
            '\u{00ED}' => Some('í'),
            '\u{00CD}' => Some('Í'),
            '\u{00EC}' => Some('ì'),
            '\u{00CC}' => Some('Ì'),
            '\u{00E6}' => Some('ỉ'),
            '\u{00C6}' => Some('Ỉ'),
            '\u{00F3}' => Some('ĩ'),
            '\u{00D3}' => Some('Ĩ'),
            '\u{00F2}' => Some('ị'),
            '\u{00D2}' => Some('Ị'),
            '\u{00EE}' => Some('ỵ'),
            '\u{00CE}' => Some('Ỵ'),
            _ => None,
        };
        if let Some(mapped) = single {
            out.push(mapped);
            i += 1;
            continue;
        }

        // Check if `c` can start a VNI vowel sequence (`a, e, o, u, y, \u{00F4}(ơ), \u{00F6}(ư)` and uppercase)
        let base_info = match c {
            'a' => Some((BaseVowel::A, VowelMod::None, false)),
            'A' => Some((BaseVowel::A, VowelMod::None, true)),
            'e' => Some((BaseVowel::E, VowelMod::None, false)),
            'E' => Some((BaseVowel::E, VowelMod::None, true)),
            'o' => Some((BaseVowel::O, VowelMod::None, false)),
            'O' => Some((BaseVowel::O, VowelMod::None, true)),
            'u' => Some((BaseVowel::U, VowelMod::None, false)),
            'U' => Some((BaseVowel::U, VowelMod::None, true)),
            'y' => Some((BaseVowel::Y, VowelMod::None, false)),
            'Y' => Some((BaseVowel::Y, VowelMod::None, true)),
            '\u{00F4}' => Some((BaseVowel::O, VowelMod::Horn, false)),
            '\u{00D4}' => Some((BaseVowel::O, VowelMod::Horn, true)),
            '\u{00F6}' => Some((BaseVowel::U, VowelMod::Horn, false)),
            '\u{00D6}' => Some((BaseVowel::U, VowelMod::Horn, true)),
            _ => None,
        };

        if let Some((base, mut modifier, uppercase)) = base_info {
            if let Some(nx) = next
                && let Some((suf_mod, suf_tone)) = parse_vni_suffix(base, modifier, nx)
            {
                if suf_mod != VowelMod::None {
                    modifier = suf_mod;
                }
                let ch = VnLetter::Vowel {
                    base,
                    modifier,
                    tone: suf_tone,
                    uppercase,
                    from_standalone_w: false,
                }
                .to_unicode();
                out.push(ch);
                i += 2;
                continue;
            }

            // No suffix consumed (important for `\u{00F4}` -> `ơ` and `\u{00F6}` -> `ư`!)
            let ch = VnLetter::Vowel {
                base,
                modifier,
                tone: Tone::Ngang,
                uppercase,
                from_standalone_w: false,
            }
            .to_unicode();
            out.push(ch);
            i += 1;
            continue;
        }

        out.push(c);
        i += 1;
    }

    out
}

fn parse_vni_suffix(base: BaseVowel, existing_mod: VowelMod, nx: char) -> Option<(VowelMod, Tone)> {
    // Plain tone suffixes (authentic VNI-Windows: Sắc=F9/D9, Huyền=F8/D8, Hỏi=FB/DB, Ngã=F5/D5, Nặng=EF/CF)
    match nx {
        '\u{00F9}' | '\u{00D9}' => return Some((VowelMod::None, Tone::Sac)),
        '\u{00F8}' | '\u{00D8}' => return Some((VowelMod::None, Tone::Huyen)),
        '\u{00FB}' | '\u{00DB}' => return Some((VowelMod::None, Tone::Hoi)),
        '\u{00F5}' | '\u{00D5}' => return Some((VowelMod::None, Tone::Nga)),
        '\u{00EF}' | '\u{00CF}' => return Some((VowelMod::None, Tone::Nang)),
        _ => {}
    }

    if existing_mod != VowelMod::None {
        return None;
    }

    // Circumflex suffixes (valid on A, E, O: Ngang=E2/C2, Sắc=E1/C1, Huyền=E0/C0, Hỏi=E5/C5, Ngã=E3/C3, Nặng=E4/C4)
    if matches!(base, BaseVowel::A | BaseVowel::E | BaseVowel::O) {
        match nx {
            '\u{00E2}' | '\u{00C2}' => return Some((VowelMod::Circumflex, Tone::Ngang)),
            '\u{00E1}' | '\u{00C1}' => return Some((VowelMod::Circumflex, Tone::Sac)),
            '\u{00E0}' | '\u{00C0}' => return Some((VowelMod::Circumflex, Tone::Huyen)),
            '\u{00E5}' | '\u{00C5}' => return Some((VowelMod::Circumflex, Tone::Hoi)),
            '\u{00E3}' | '\u{00C3}' => return Some((VowelMod::Circumflex, Tone::Nga)),
            '\u{00E4}' | '\u{00C4}' => return Some((VowelMod::Circumflex, Tone::Nang)),
            _ => {}
        }
    }

    // Breve suffixes (valid on A: Ngang=EA/CA, Sắc=E9/C9, Huyền=E8/C8, Hỏi=FA/DA, Ngã=FC/DC, Nặng=EB/CB)
    if base == BaseVowel::A {
        match nx {
            '\u{00EA}' | '\u{00CA}' => return Some((VowelMod::Breve, Tone::Ngang)),
            '\u{00E9}' | '\u{00C9}' => return Some((VowelMod::Breve, Tone::Sac)),
            '\u{00E8}' | '\u{00C8}' => return Some((VowelMod::Breve, Tone::Huyen)),
            '\u{00FA}' | '\u{00DA}' => return Some((VowelMod::Breve, Tone::Hoi)),
            '\u{00FC}' | '\u{00DC}' => return Some((VowelMod::Breve, Tone::Nga)),
            '\u{00EB}' | '\u{00CB}' => return Some((VowelMod::Breve, Tone::Nang)),
            _ => {}
        }
    }

    None
}

// ============================================================================
// TCVN3 (ABC) Bidirectional Mapping
// ============================================================================

/// Authentic TCVN3 1-byte pairs `(Unicode char, TCVN3 Latin-1 char)`.
/// Note: TCVN3 encodes lowercase accented tones in 1 byte, plus uppercase toneless diacritics (`Ă, Â, Đ, Ê, Ô, Ơ, Ư`).
const TCVN3_PAIRS: &[(char, char)] = &[
    // Uppercase toneless diacritics
    ('Ă', '\u{00A1}'),
    ('Â', '\u{00A2}'),
    ('Ê', '\u{00A3}'),
    ('Ô', '\u{00A4}'),
    ('Ơ', '\u{00A5}'),
    ('Ư', '\u{00A6}'),
    ('Đ', '\u{00A7}'),
    // Lowercase toneless diacritics
    ('ă', '\u{00A8}'),
    ('â', '\u{00A9}'),
    ('ê', '\u{00AA}'),
    ('ô', '\u{00AB}'),
    ('ơ', '\u{00AC}'),
    ('ư', '\u{00AD}'),
    ('đ', '\u{00AE}'),
    // a tones (`à, ả, ã, á, ạ`)
    ('à', '\u{00B5}'),
    ('ả', '\u{00B6}'),
    ('ã', '\u{00B7}'),
    ('á', '\u{00B8}'),
    ('ạ', '\u{00B9}'),
    // ă tones (`ằ, ẳ, ẵ, ắ, ặ`)
    ('ằ', '\u{00BB}'),
    ('ẳ', '\u{00BC}'),
    ('ẵ', '\u{00BD}'),
    ('ắ', '\u{00BE}'),
    ('ặ', '\u{00C6}'),
    // â tones (`ầ, ẩ, ẫ, ấ, ậ`)
    ('ầ', '\u{00C7}'),
    ('ẩ', '\u{00C8}'),
    ('ẫ', '\u{00C9}'),
    ('ấ', '\u{00CA}'),
    ('ậ', '\u{00CB}'),
    // e tones (`è, ẻ, ẽ, é, ẹ`)
    ('è', '\u{00CC}'),
    ('ẻ', '\u{00CE}'),
    ('ẽ', '\u{00CF}'),
    ('é', '\u{00D0}'),
    ('ẹ', '\u{00D1}'),
    // ê tones (`ề, ể, ễ, ế, ệ`)
    ('ề', '\u{00D2}'),
    ('ể', '\u{00D3}'),
    ('ễ', '\u{00D4}'),
    ('ế', '\u{00D5}'),
    ('ệ', '\u{00D6}'),
    // i tones (`ì, ỉ, ĩ, í, ị`)
    ('ì', '\u{00D7}'),
    ('ỉ', '\u{00D8}'),
    ('ĩ', '\u{00DC}'),
    ('í', '\u{00DD}'),
    ('ị', '\u{00DE}'),
    // o tones (`ò, ỏ, õ, ó, ọ`)
    ('ò', '\u{00DF}'),
    ('ỏ', '\u{00E1}'),
    ('õ', '\u{00E2}'),
    ('ó', '\u{00E3}'),
    ('ọ', '\u{00E4}'),
    // ô tones (`ồ, ổ, ỗ, ố, ộ`)
    ('ồ', '\u{00E5}'),
    ('ổ', '\u{00E6}'),
    ('ỗ', '\u{00E7}'),
    ('ố', '\u{00E8}'),
    ('ộ', '\u{00E9}'),
    // ơ tones (`ờ, ở, ỡ, ớ, ợ`)
    ('ờ', '\u{00EA}'),
    ('ở', '\u{00EB}'),
    ('ỡ', '\u{00EC}'),
    ('ớ', '\u{00ED}'),
    ('ợ', '\u{00EE}'),
    // u tones (`ù, ủ, ũ, ú, ụ`)
    ('ù', '\u{00EF}'),
    ('ủ', '\u{00F1}'),
    ('ũ', '\u{00F2}'),
    ('ú', '\u{00F3}'),
    ('ụ', '\u{00F4}'),
    // ư tones (`ừ, ử, ữ, ứ, ự`)
    ('ừ', '\u{00F5}'),
    ('ử', '\u{00F6}'),
    ('ữ', '\u{00F7}'),
    ('ứ', '\u{00F8}'),
    ('ự', '\u{00F9}'),
    // y tones (`ỳ, ỷ, ỹ, ý, ỵ`)
    ('ỳ', '\u{00FA}'),
    ('ỷ', '\u{00FB}'),
    ('ỹ', '\u{00FC}'),
    ('ý', '\u{00FD}'),
    ('ỵ', '\u{00FE}'),
];

fn encode_tcvn3(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.nfc() {
        if let Some(&(_, tcvn)) = TCVN3_PAIRS.iter().find(|&&(u, _)| u == ch) {
            out.push(tcvn);
        } else if ch.is_uppercase() {
            // TCVN3 has no distinct 1-byte codepoints for uppercase toned vowels; standard TCVN3
            // maps uppercase toned vowels to their lowercase TCVN3 toned codepoint (like UniKey).
            let lower = ch.to_lowercase().next().unwrap_or(ch);
            if let Some(&(_, tcvn)) = TCVN3_PAIRS.iter().find(|&&(u, _)| u == lower) {
                out.push(tcvn);
            } else {
                out.push(ch);
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn decode_tcvn3(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if let Some(&(uni, _)) = TCVN3_PAIRS.iter().find(|&&(_, t)| t == ch) {
            out.push(uni);
        } else {
            out.push(ch);
        }
    }
    out
}

// ============================================================================
// CP1258 (Windows Vietnamese) Bidirectional Mapping
// ============================================================================

fn encode_cp1258(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for ch in input.nfc() {
        if let Some(vn) = VnLetter::from_unicode(ch) {
            match vn {
                VnLetter::Consonant {
                    base: 'd',
                    d_stroke: true,
                    uppercase,
                } => {
                    out.push(if uppercase { '\u{00D0}' } else { '\u{00F0}' });
                }
                VnLetter::Consonant { .. } => out.push(ch),
                VnLetter::Vowel {
                    base,
                    modifier,
                    tone,
                    uppercase,
                    ..
                } => {
                    // CP1258 precomposes modified vowel base (`ă, â, ê, ô, ơ, ư`) and appends a CP1258 combining tone byte
                    let base_cp = match (base, modifier, uppercase) {
                        (BaseVowel::A, VowelMod::Breve, false) => '\u{00E3}',
                        (BaseVowel::A, VowelMod::Breve, true) => '\u{00C3}',
                        (BaseVowel::A, VowelMod::Circumflex, false) => '\u{00E2}',
                        (BaseVowel::A, VowelMod::Circumflex, true) => '\u{00C2}',
                        (BaseVowel::E, VowelMod::Circumflex, false) => '\u{00EA}',
                        (BaseVowel::E, VowelMod::Circumflex, true) => '\u{00CA}',
                        (BaseVowel::O, VowelMod::Circumflex, false) => '\u{00F4}',
                        (BaseVowel::O, VowelMod::Circumflex, true) => '\u{00D4}',
                        (BaseVowel::O, VowelMod::Horn, false) => '\u{00F5}',
                        (BaseVowel::O, VowelMod::Horn, true) => '\u{00D5}',
                        (BaseVowel::U, VowelMod::Horn, false) => '\u{00FD}',
                        (BaseVowel::U, VowelMod::Horn, true) => '\u{00DD}',
                        (_, _, false) => base.as_ascii_lower(),
                        (_, _, true) => base.as_ascii_lower().to_ascii_uppercase(),
                    };
                    out.push(base_cp);
                    let tone_cp = match tone {
                        Tone::Ngang => None,
                        Tone::Huyen => Some('\u{00CC}'),
                        Tone::Sac => Some('\u{00EC}'),
                        Tone::Hoi => Some('\u{00D2}'),
                        Tone::Nga => Some('\u{00DE}'),
                        Tone::Nang => Some('\u{00F2}'),
                    };
                    if let Some(t) = tone_cp {
                        out.push(t);
                    }
                }
            }
        } else if ch == '\u{20AB}' {
            // Windows-1258 Vietnamese Đồng sign (`₫` -> 0xFE)
            out.push('\u{00FE}');
        } else {
            out.push(ch);
        }
    }
    out
}

fn decode_cp1258(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];
        if c == '\u{00F0}' {
            out.push('đ');
            i += 1;
            continue;
        }
        if c == '\u{00D0}' {
            out.push('Đ');
            i += 1;
            continue;
        }
        if c == '\u{00FE}' {
            out.push('\u{20AB}');
            i += 1;
            continue;
        }

        let base_info = match c {
            '\u{00E3}' => Some((BaseVowel::A, VowelMod::Breve, false)),
            '\u{00C3}' => Some((BaseVowel::A, VowelMod::Breve, true)),
            '\u{00E2}' => Some((BaseVowel::A, VowelMod::Circumflex, false)),
            '\u{00C2}' => Some((BaseVowel::A, VowelMod::Circumflex, true)),
            '\u{00EA}' => Some((BaseVowel::E, VowelMod::Circumflex, false)),
            '\u{00CA}' => Some((BaseVowel::E, VowelMod::Circumflex, true)),
            '\u{00F4}' => Some((BaseVowel::O, VowelMod::Circumflex, false)),
            '\u{00D4}' => Some((BaseVowel::O, VowelMod::Circumflex, true)),
            '\u{00F5}' => Some((BaseVowel::O, VowelMod::Horn, false)),
            '\u{00D5}' => Some((BaseVowel::O, VowelMod::Horn, true)),
            '\u{00FD}' => Some((BaseVowel::U, VowelMod::Horn, false)),
            '\u{00DD}' => Some((BaseVowel::U, VowelMod::Horn, true)),
            _ => BaseVowel::from_ascii(c).map(|bv| (bv, VowelMod::None, c.is_ascii_uppercase())),
        };

        if let Some((base, modifier, uppercase)) = base_info {
            let next_tone = chars.get(i + 1).and_then(|&nx| match nx {
                '\u{00CC}' => Some(Tone::Huyen),
                '\u{00EC}' => Some(Tone::Sac),
                '\u{00D2}' => Some(Tone::Hoi),
                '\u{00DE}' => Some(Tone::Nga),
                '\u{00F2}' => Some(Tone::Nang),
                _ => None,
            });
            let tone = next_tone.unwrap_or(Tone::Ngang);
            out.push(
                VnLetter::Vowel {
                    base,
                    modifier,
                    tone,
                    uppercase,
                    from_standalone_w: false,
                }
                .to_unicode(),
            );
            i += if next_tone.is_some() { 2 } else { 1 };
        } else {
            out.push(c);
            i += 1;
        }
    }

    out
}

// ============================================================================
// Rich Text Format (RTF) Stream Charset Conversion (`P1-08`)
// ============================================================================

#[derive(Debug, Clone, Copy)]
struct RtfGroupState {
    uc: usize,
    skip_text: bool,
    in_fonttbl: bool,
}

const RTF_IGNORED_DESTINATIONS: &[&str] = &[
    "colortbl",
    "stylesheet",
    "info",
    "pict",
    "object",
    "listtable",
    "listoverridetable",
    "revtbl",
    "rsidtbl",
    "themedata",
    "colorschememapping",
    "datastore",
    "latentstyles",
    "mmathPr",
    "pgdsctbl",
    "generator",
    "filetbl",
    "bkmkstart",
    "bkmkend",
    "xe",
    "tc",
    "rxe",
    "fldinst",
    "datafield",
];

fn parse_hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn remap_legacy_rtf_font_name(font_segment: &str, src: Charset, dst: Charset) -> String {
    if !matches!(dst, Charset::Unicode | Charset::UnicodeComposite)
        || !matches!(src, Charset::Tcvn3 | Charset::VniWindows)
    {
        return font_segment.to_string();
    }
    let trimmed = font_segment.trim();
    let (name_part, suffix) = match trimmed.strip_suffix(';') {
        Some(n) => (n.trim(), ";"),
        None => (trimmed, ""),
    };
    let lower = name_part.to_ascii_lowercase();
    let replacement = if src == Charset::Tcvn3 && lower.starts_with(".vn") {
        if lower.contains("arial") || lower.contains("helv") || lower.contains("avant") {
            Some("Arial")
        } else if lower.contains("courier") {
            Some("Courier New")
        } else if lower.contains("tahoma") {
            Some("Tahoma")
        } else if lower.contains("verdana") {
            Some("Verdana")
        } else {
            Some("Times New Roman")
        }
    } else if src == Charset::VniWindows && lower.starts_with("vni-") {
        if lower.contains("helve") || lower.contains("arial") || lower.contains("aptima") {
            Some("Arial")
        } else if lower.contains("courier") {
            Some("Courier New")
        } else if lower.contains("tahoma") {
            Some("Tahoma")
        } else if lower.contains("verdana") {
            Some("Verdana")
        } else {
            Some("Times New Roman")
        }
    } else {
        None
    };

    if let Some(new_name) = replacement {
        let leading_ws_len = font_segment.len() - font_segment.trim_start().len();
        format!("{}{new_name}{suffix}", &font_segment[..leading_ws_len])
    } else {
        font_segment.to_string()
    }
}

fn escape_text_for_rtf(text: &str, dst: Charset, uc: usize) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 2);
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str(r"\\"),
            '{' => out.push_str(r"\{"),
            '}' => out.push_str(r"\}"),
            '\x20'..='\x7E' => out.push(ch),
            _ => {
                let code = ch as u32;
                if matches!(dst, Charset::Tcvn3 | Charset::VniWindows | Charset::Cp1258)
                    && code <= 0xFF
                {
                    use std::fmt::Write;
                    let _ = write!(out, "\\'{:02x}", code as u8);
                } else {
                    let mut utf16 = [0u16; 2];
                    let encoded = ch.encode_utf16(&mut utf16);
                    for &unit in encoded.iter() {
                        let signed = unit as i16;
                        use std::fmt::Write;
                        let _ = write!(out, "\\u{signed}");
                        if uc == 0 {
                            out.push(' ');
                        } else {
                            for _ in 0..uc {
                                out.push('?');
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

fn skip_rtf_fallback_units(bytes: &[u8], mut i: usize, uc: usize) -> usize {
    let mut skipped = 0;
    while skipped < uc && i < bytes.len() {
        if bytes[i] == b'\\' {
            if i + 3 < bytes.len()
                && bytes[i + 1] == b'\''
                && parse_hex_nibble(bytes[i + 2]).is_some()
                && parse_hex_nibble(bytes[i + 3]).is_some()
            {
                i += 4;
                skipped += 1;
            } else if i + 1 < bytes.len() && matches!(bytes[i + 1], b'\\' | b'{' | b'}') {
                i += 2;
                skipped += 1;
            } else {
                // Stop before a real control word so we never corrupt RTF syntax
                break;
            }
        } else if matches!(bytes[i], b'{' | b'}') {
            break;
        } else {
            i += 1;
            skipped += 1;
        }
    }
    i
}

/// Converts Vietnamese text inside a Rich Text Format (`RTF`) stream while preserving all
/// document formatting (bold, italic, fonts, colors, tables, alignment) and remapping legacy
/// `.Vn*` / `VNI-*` font declarations to standard Unicode fonts when converting to Unicode (`P1-08`).
pub fn convert_rtf_stream(
    rtf: &str,
    source: Charset,
    target: Charset,
    remove_diacritics: bool,
    case_transform: TextCaseTransform,
) -> String {
    if !rtf.trim_start().starts_with(r"{\rtf") {
        return rtf.to_string();
    }

    let bytes = rtf.as_bytes();
    let mut out = String::with_capacity(rtf.len() + rtf.len() / 4);
    let mut stack: Vec<RtfGroupState> = vec![RtfGroupState {
        uc: 1,
        skip_text: false,
        in_fonttbl: false,
    }];
    let mut pending_text = String::new();
    let mut pending_font = String::new();
    let mut pending_high_surrogate: Option<u16> = None;

    let flush_pending = |pending_text: &mut String,
                         pending_font: &mut String,
                         pending_high_surrogate: &mut Option<u16>,
                         out: &mut String,
                         top: RtfGroupState| {
        if let Some(hi) = pending_high_surrogate.take()
            && let Some(ch) = char::from_u32(u32::from(hi))
        {
            pending_text.push(ch);
        }
        if !pending_text.is_empty() {
            let converted =
                convert_text(pending_text, source, target, remove_diacritics, case_transform);
            out.push_str(&escape_text_for_rtf(&converted, target, top.uc));
            pending_text.clear();
        }
        if !pending_font.is_empty() {
            out.push_str(&remap_legacy_rtf_font_name(pending_font, source, target));
            pending_font.clear();
        }
    };

    let mut i = 0;
    while i < bytes.len() {
        let top = *stack.last().unwrap_or(&RtfGroupState {
            uc: 1,
            skip_text: false,
            in_fonttbl: false,
        });
        let b = bytes[i];

        match b {
            b'{' => {
                flush_pending(
                    &mut pending_text,
                    &mut pending_font,
                    &mut pending_high_surrogate,
                    &mut out,
                    top,
                );
                stack.push(top);
                out.push('{');
                i += 1;
            }
            b'}' => {
                flush_pending(
                    &mut pending_text,
                    &mut pending_font,
                    &mut pending_high_surrogate,
                    &mut out,
                    top,
                );
                if stack.len() > 1 {
                    stack.pop();
                }
                out.push('}');
                i += 1;
            }
            b'\r' | b'\n' => {
                // Raw CR/LF inside RTF are formatting noise; emit verbatim without breaking words
                flush_pending(
                    &mut pending_text,
                    &mut pending_font,
                    &mut pending_high_surrogate,
                    &mut out,
                    top,
                );
                out.push(b as char);
                i += 1;
            }
            b'\\' => {
                if i + 1 >= bytes.len() {
                    flush_pending(
                        &mut pending_text,
                        &mut pending_font,
                        &mut pending_high_surrogate,
                        &mut out,
                        top,
                    );
                    out.push('\\');
                    break;
                }
                let next = bytes[i + 1];

                // Ignorable destination marker `\*`
                if next == b'*' {
                    flush_pending(
                        &mut pending_text,
                        &mut pending_font,
                        &mut pending_high_surrogate,
                        &mut out,
                        top,
                    );
                    if let Some(cur) = stack.last_mut() {
                        cur.skip_text = true;
                    }
                    out.push_str(r"\*");
                    i += 2;
                    continue;
                }

                // Escaped literal `\\`, `\{`, `\}`
                if matches!(next, b'\\' | b'{' | b'}') {
                    if !top.skip_text && !top.in_fonttbl {
                        pending_text.push(next as char);
                    } else if top.in_fonttbl {
                        flush_pending(
                            &mut pending_text,
                            &mut pending_font,
                            &mut pending_high_surrogate,
                            &mut out,
                            top,
                        );
                        out.push('\\');
                        out.push(next as char);
                    } else {
                        out.push('\\');
                        out.push(next as char);
                    }
                    i += 2;
                    continue;
                }

                // Hex byte escape `\'hh`
                if next == b'\''
                    && i + 3 < bytes.len()
                    && let (Some(hi), Some(lo)) =
                        (parse_hex_nibble(bytes[i + 2]), parse_hex_nibble(bytes[i + 3]))
                {
                    let byte_val = (hi << 4) | lo;
                    if !top.skip_text && !top.in_fonttbl {
                        pending_text.push(char::from(byte_val));
                    } else {
                        flush_pending(
                            &mut pending_text,
                            &mut pending_font,
                            &mut pending_high_surrogate,
                            &mut out,
                            top,
                        );
                        out.push_str(&rtf[i..i + 4]);
                    }
                    i += 4;
                    continue;
                }

                // Control symbol (`\~`, `\-`, `\_`, `\:`, etc.)
                if !next.is_ascii_alphabetic() {
                    flush_pending(
                        &mut pending_text,
                        &mut pending_font,
                        &mut pending_high_surrogate,
                        &mut out,
                        top,
                    );
                    out.push('\\');
                    out.push(next as char);
                    i += 2;
                    continue;
                }

                // Control word `\word[signed_param][optional_space]`
                let word_start = i + 1;
                let mut j = word_start;
                while j < bytes.len() && bytes[j].is_ascii_alphabetic() {
                    j += 1;
                }
                let word = &rtf[word_start..j];

                let param_start = j;
                if j < bytes.len() && bytes[j] == b'-' {
                    j += 1;
                }
                let digits_start = j;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                let param: Option<i32> = if j > digits_start {
                    rtf[param_start..j].parse::<i32>().ok()
                } else {
                    j = param_start;
                    None
                };

                let has_delim_space = j < bytes.len() && bytes[j] == b' ';
                let ctrl_end = if has_delim_space { j + 1 } else { j };

                // Unicode character escape `\uN<uc fallback chars>`
                if word == "u"
                    && let Some(n) = param
                    && !top.skip_text
                    && !top.in_fonttbl
                {
                    let unit = (n as i16) as u16;
                    if (0xD800..=0xDBFF).contains(&unit) {
                        pending_high_surrogate = Some(unit);
                    } else if (0xDC00..=0xDFFF).contains(&unit) {
                        if let Some(hi) = pending_high_surrogate.take() {
                            let combined = 0x10000
                                + ((u32::from(hi - 0xD800) << 10) | u32::from(unit - 0xDC00));
                            if let Some(ch) = char::from_u32(combined) {
                                pending_text.push(ch);
                            }
                        }
                    } else {
                        pending_high_surrogate = None;
                        if let Some(ch) = char::from_u32(u32::from(unit)) {
                            pending_text.push(ch);
                        }
                    }
                    i = skip_rtf_fallback_units(bytes, ctrl_end, top.uc);
                    continue;
                }

                // Every other control word flushes pending text runs before emitting verbatim
                flush_pending(
                    &mut pending_text,
                    &mut pending_font,
                    &mut pending_high_surrogate,
                    &mut out,
                    top,
                );

                if word == "uc"
                    && let Some(n) = param
                    && n >= 0
                    && let Some(cur) = stack.last_mut()
                {
                    cur.uc = (n as usize).min(16);
                } else if word == "fonttbl" {
                    if let Some(cur) = stack.last_mut() {
                        cur.in_fonttbl = true;
                    }
                } else if RTF_IGNORED_DESTINATIONS.contains(&word)
                    && let Some(cur) = stack.last_mut()
                {
                    cur.skip_text = true;
                }

                out.push_str(&rtf[i..ctrl_end]);
                i = ctrl_end;
            }
            _ => {
                // Ordinary character inside stream (ASCII or UTF-8 char)
                let ch = rtf[i..].chars().next().unwrap();
                let ch_len = ch.len_utf8();
                if top.skip_text {
                    out.push(ch);
                } else if top.in_fonttbl {
                    pending_font.push(ch);
                } else {
                    pending_text.push(ch);
                }
                i += ch_len;
            }
        }
    }

    let top = *stack.last().unwrap_or(&RtfGroupState {
        uc: 1,
        skip_text: false,
        in_fonttbl: false,
    });
    flush_pending(
        &mut pending_text,
        &mut pending_font,
        &mut pending_high_surrogate,
        &mut out,
        top,
    );
    out
}

#[cfg(test)]
mod rtf_tests {
    use super::*;

    #[test]
    fn test_convert_rtf_stream_tcvn3_to_unicode_preserves_formatting_and_remaps_font() {
        let tcvn_phrase = encode_utf8_to_charset("Tiếng Việt", Charset::Tcvn3);
        let tcvn_rtf_hex: String = tcvn_phrase
            .chars()
            .map(|c| {
                if (c as u32) > 0x7F {
                    format!("\\'{:02x}", c as u8)
                } else {
                    c.to_string()
                }
            })
            .collect();
        let input = format!(
            r"{{\rtf1\ansi\deff0{{\fonttbl{{\f0 .VnTime;}}{{\f1 .VnArial;}}}}{{\colortbl;\red255\green0\blue0;}}\b\cf1 {tcvn_rtf_hex}\b0\par}}"
        );

        let converted = convert_rtf_stream(
            &input,
            Charset::Tcvn3,
            Charset::Unicode,
            false,
            TextCaseTransform::Keep,
        );

        assert!(converted.contains(r"{\f0 Times New Roman;}"));
        assert!(converted.contains(r"{\f1 Arial;}"));
        assert!(converted.contains(r"{\colortbl;\red255\green0\blue0;}"));
        assert!(converted.contains(r"\b\cf1 "));
        assert!(converted.contains(r"\b0\par"));
        // Contains Unicode escapes for `ế` (U+1EBF = 7871) and `ệ` (U+1EC7 = 7879)
        assert!(converted.contains(r"\u7871?"));
        assert!(converted.contains(r"\u7879?"));
    }

    #[test]
    fn test_convert_rtf_stream_unicode_to_vni_windows_and_back() {
        let unicode_rtf = r"{\rtf1\ansi\uc1\b Ti\u7871?ng Vi\u7879?t\b0}";
        let to_vni = convert_rtf_stream(
            unicode_rtf,
            Charset::Unicode,
            Charset::VniWindows,
            false,
            TextCaseTransform::Keep,
        );
        assert!(to_vni.starts_with(r"{\rtf1\ansi\uc1\b "));
        assert!(to_vni.ends_with(r"\b0}"));
        assert!(to_vni.contains(r"\'"));

        let roundtrip = convert_rtf_stream(
            &to_vni,
            Charset::VniWindows,
            Charset::Unicode,
            false,
            TextCaseTransform::Keep,
        );
        assert!(roundtrip.contains(r"\u7871?"));
        assert!(roundtrip.contains(r"\u7879?"));
        assert!(roundtrip.contains(r"\b "));
        assert!(roundtrip.contains(r"\b0}"));
    }

    #[test]
    fn test_convert_rtf_stream_skips_ignorable_destinations_and_uc0() {
        let rtf = r"{\rtf1\ansi{\*\generator Msftedit 5.41;}\uc0 Ti\u7871 ng}";
        let stripped = convert_rtf_stream(
            rtf,
            Charset::Unicode,
            Charset::Unicode,
            true,
            TextCaseTransform::Keep,
        );
        assert!(stripped.contains(r"{\*\generator Msftedit 5.41;}"));
        assert!(stripped.contains(r"\uc0 Tieng}"));
    }
}
