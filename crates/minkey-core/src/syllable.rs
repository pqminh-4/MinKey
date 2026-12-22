use serde::{Deserialize, Serialize};

use crate::chars::{BaseVowel, Tone, VnLetter, VowelMod};
use crate::config::ToneStyle;

/// Morphological decomposition of a Vietnamese syllable for Phonotactics & UI Live Inspector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SyllableBreakdown {
    /// Initial consonant cluster (`""`, `"b"`, `"ng"`, `"ngh"`, `"gi"`, `"qu"`, `"đ"`, ...)
    pub initial: String,
    /// Medial glide (`""`, `"o"`, `"u"`)
    pub medial: String,
    /// Main vowel or diphthong/triphthong nucleus (`"a"`, `"iê"`, `"ươ"`, `"oai"`, ...)
    pub nucleus: String,
    /// Final consonant or semi-vowel coda (`""`, `"ng"`, `"ch"`, `"t"`, ...)
    pub coda: String,
    /// Active syllable tone (`Ngang`, `Sac`, `Huyen`, `Hoi`, `Nga`, `Nang`)
    pub tone: Tone,
}

/// Identifies the structural spans (`initial_end`, `vowel_start`, `vowel_end`) inside `letters`.
///
/// Properly accounts for `qu` + vowel and `gi` + vowel digraph initials!
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyllableSpans {
    /// Exclusive end index of the initial consonant cluster (`0..initial_end`).
    pub initial_end: usize,
    /// Inclusive start index of the active vowel cluster (`vowel_start == initial_end`).
    pub vowel_start: usize,
    /// Exclusive end index of the active vowel cluster (`vowel_start..vowel_end`).
    pub vowel_end: usize,
    /// Whether any non-vowel letters appear inside or after a coda inappropriately.
    pub has_trailing_vowels_after_coda: bool,
}

pub fn analyze_spans(letters: &[VnLetter]) -> SyllableSpans {
    let len = letters.len();
    if len == 0 {
        return SyllableSpans {
            initial_end: 0,
            vowel_start: 0,
            vowel_end: 0,
            has_trailing_vowels_after_coda: false,
        };
    }

    // Find first vowel index
    let mut first_vowel = None;
    for (idx, &l) in letters.iter().enumerate() {
        if l.is_vowel() {
            first_vowel = Some(idx);
            break;
        }
    }

    let Some(mut v_start) = first_vowel else {
        return SyllableSpans {
            initial_end: len,
            vowel_start: len,
            vowel_end: len,
            has_trailing_vowels_after_coda: false,
        };
    };

    // Special digraphs `qu` and `gi`: when followed by >= 1 vowel, treat `qu` / `gi` as the initial consonant!
    let is_qu_digraph = matches!(
        (letters.first(), letters.get(1)),
        (
            Some(VnLetter::Consonant {
                base: 'q',
                d_stroke: false,
                ..
            }),
            Some(VnLetter::Vowel {
                base: BaseVowel::U,
                modifier: VowelMod::None,
                ..
            })
        )
    );
    let is_gi_digraph = matches!(
        (letters.first(), letters.get(1)),
        (
            Some(VnLetter::Consonant {
                base: 'g',
                d_stroke: false,
                ..
            }),
            Some(VnLetter::Vowel {
                base: BaseVowel::I,
                modifier: VowelMod::None,
                ..
            })
        )
    );

    if v_start == 1 && len > 2 && letters[2].is_vowel() && (is_qu_digraph || is_gi_digraph) {
        v_start = 2;
    }

    let mut v_end = v_start;
    while v_end < len && letters[v_end].is_vowel() {
        v_end += 1;
    }

    let mut has_trailing_vowels_after_coda = false;
    for &l in &letters[v_end..] {
        if l.is_vowel() {
            has_trailing_vowels_after_coda = true;
            break;
        }
    }

    SyllableSpans {
        initial_end: v_start,
        vowel_start: v_start,
        vowel_end: v_end,
        has_trailing_vowels_after_coda,
    }
}

/// Build a human-readable & machine-inspectable morphological breakdown of `letters`.
pub fn breakdown_syllable(letters: &[VnLetter], active_tone: Tone) -> SyllableBreakdown {
    let spans = analyze_spans(letters);
    let initial: String = letters[..spans.initial_end]
        .iter()
        .map(|l| l.toneless_lower_char())
        .collect();
    let coda: String = letters[spans.vowel_end..]
        .iter()
        .map(|l| l.toneless_lower_char())
        .collect();

    let vowels: Vec<char> = letters[spans.vowel_start..spans.vowel_end]
        .iter()
        .map(|l| l.toneless_lower_char())
        .collect();

    let (medial, nucleus) = split_medial_and_nucleus(&initial, &vowels);

    SyllableBreakdown {
        initial,
        medial,
        nucleus,
        coda,
        tone: active_tone,
    }
}

fn split_medial_and_nucleus(initial: &str, vowels: &[char]) -> (String, String) {
    if vowels.len() >= 2 {
        let first = vowels[0];
        let second = vowels[1];
        // `o` acts as medial before `a`, `ă`, `e`
        if first == 'o' && matches!(second, 'a' | 'ă' | 'e') {
            let rest: String = vowels[1..].iter().collect();
            return ("o".to_string(), rest);
        }
        // `u` acts as medial before `y`, `ê`, `â`, `ơ` (when initial != "qu", already stripped)
        // Note: in `ua`/`uô`, `uô` is a diphthong nucleus, whereas in `uy, uê, uâ, uơ`, `u` is medial.
        if initial != "qu" && first == 'u' && matches!(second, 'y' | 'ê' | 'â' | 'ơ') {
            let rest: String = vowels[1..].iter().collect();
            return ("u".to_string(), rest);
        }
    }
    (String::new(), vowels.iter().collect())
}

/// Computes the exact index in `letters` where the tone mark belongs,
/// and applies `tone` exclusively to that vowel (clearing tones on all other vowels).
pub fn apply_tone_to_letters(
    letters: &mut [VnLetter],
    tone: Tone,
    style: ToneStyle,
) -> Option<usize> {
    let target_idx = find_tone_target_index(letters, style)?;
    for (idx, letter) in letters.iter_mut().enumerate() {
        if letter.is_vowel() {
            letter.set_tone(if idx == target_idx { tone } else { Tone::Ngang });
        }
    }
    Some(target_idx)
}

/// Determines which vowel index inside `letters` should carry the syllable's tone mark.
pub fn find_tone_target_index(letters: &[VnLetter], style: ToneStyle) -> Option<usize> {
    let spans = analyze_spans(letters);
    let v_slice = &letters[spans.vowel_start..spans.vowel_end];
    if v_slice.is_empty() {
        return None;
    }

    let has_coda = spans.vowel_end < letters.len();

    let rel_idx = match v_slice.len() {
        1 => 0,
        2 => {
            let m0 = v_slice[0].has_diacritic_modifier();
            let m1 = v_slice[1].has_diacritic_modifier();
            if m0 && m1 {
                // Compound `ươ` (`trường`, `nước`, `mượn`) -> tone on second vowel (`ơ`)
                1
            } else if m0 {
                // First vowel modified (`cửa`, `cây`, `đôi`, `tối`, `gửi`, `cứu`)
                0
            } else if m1 {
                // Second vowel modified (`tiến`, `tuần`, `huệ`, `cuốn`, `ngoằn`, `thuở`)
                1
            } else {
                // Neither vowel has a diacritic modifier
                let c0 = v_slice[0].toneless_lower_char();
                let c1 = v_slice[1].toneless_lower_char();
                let is_medial_open_pair = matches!((c0, c1), ('o', 'a') | ('o', 'e') | ('u', 'y'));

                if has_coda {
                    // Closed syllable (`toán`, `hoàng`, `xoẹt`, `huỳnh`, `tuýt`) -> always 2nd vowel
                    1
                } else if is_medial_open_pair {
                    // Open syllable with medial glide (`hoa`, `hoe`, `uy`):
                    // Modern (`hoà, khoẻ, thuỷ`) -> 1, Traditional (`hòa, khỏe, thủy`) -> 0
                    match style {
                        ToneStyle::Modern => 1,
                        ToneStyle::Traditional => 0,
                    }
                } else {
                    // Falling diphthongs (`ai, ao, au, ay, eo, ia, iu, oi, ua, ui`) -> always 1st vowel
                    0
                }
            }
        }
        3 => {
            let m1 = v_slice[1].has_diacritic_modifier();
            let m2 = v_slice[2].has_diacritic_modifier();
            if m2 {
                // `uyên`, `chuyện`, `nguyễn`, `khuyết` (`[u, y, ê]`) -> tone on `ê` (index 2)
                2
            } else if m1 {
                // `iêu`, `yêu`, `uôi`, `ươi`, `ươu`, `uây` -> tone on middle modified vowel (index 1)
                1
            } else {
                // `oai`, `oay`, `oao`, `oeo`, `uya`, `uyu` (`khuỷu`) -> middle vowel (index 1)
                1
            }
        }
        _ => {
            // 4+ vowels are invalid in Vietnamese, pick first modified or middle as fallback
            v_slice
                .iter()
                .position(|v| v.has_diacritic_modifier())
                .unwrap_or(1)
        }
    };

    Some(spans.vowel_start + rel_idx)
}
