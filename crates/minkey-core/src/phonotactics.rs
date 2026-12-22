use crate::chars::{Tone, VnLetter};
use crate::syllable::analyze_spans;

/// Result of Vietnamese phonotactic validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValidationStatus {
    Valid,
    Invalid(&'static str),
}

impl ValidationStatus {
    pub const fn is_valid(self) -> bool {
        matches!(self, Self::Valid)
    }
}

/// Validates whether `letters` is a valid **in-progress** Vietnamese syllable prefix.
///
/// If this returns `Invalid`, no future keystrokes can turn `letters` into a valid single
/// Vietnamese syllable, allowing the engine to restore raw English keystrokes immediately!
pub fn validate_in_progress(
    letters: &[VnLetter],
    active_tone: Tone,
    allow_foreign_consonants: bool,
) -> ValidationStatus {
    if letters.is_empty() {
        return ValidationStatus::Valid;
    }

    let spans = analyze_spans(letters);

    // 1. Once a coda consonant starts, another vowel cannot follow inside one Vietnamese syllable
    // (e.g., `docu` in `document`, `popu` in `popular`, `modu` in `module`).
    if spans.has_trailing_vowels_after_coda {
        return ValidationStatus::Invalid("trailing_vowel_after_coda");
    }

    let initial_slice = &letters[..spans.initial_end];
    let vowel_slice = &letters[spans.vowel_start..spans.vowel_end];
    let coda_slice = &letters[spans.vowel_end..];

    // Special chat abbreviation allowance: `đ` alone (while typing) or 2-letter chat abbreviations
    // (`đc`, `đt`, `đk`, `đh`, `đv`, `đn`, `đg`) — rejects unbounded junk like `đr`, `đns`, `đxyz`!
    if vowel_slice.is_empty()
        && matches!(
            initial_slice.first(),
            Some(VnLetter::Consonant {
                base: 'd',
                d_stroke: true,
                ..
            })
        )
    {
        if letters.len() == 1
            || (letters.len() == 2
                && matches!(
                    letters[1].toneless_lower_char(),
                    'c' | 't' | 'k' | 'h' | 'v' | 'n' | 'g'
                ))
        {
            return ValidationStatus::Valid;
        }
        return ValidationStatus::Invalid("invalid_d_stroke_consonant_cluster");
    }

    // 2. Validate initial consonant or consonant cluster
    let initial_str: String = initial_slice
        .iter()
        .map(|l| l.toneless_lower_char())
        .collect();
    if !is_valid_initial(&initial_str, allow_foreign_consonants) {
        return ValidationStatus::Invalid("invalid_initial_consonant");
    }

    // Orthographic constraints once first vowel is known:
    // - `q` without `u` (e.g. `qa`, `qe`, `qi`, `qo`) is never valid in Vietnamese
    if initial_str == "q" && !vowel_slice.is_empty() {
        let first_v = vowel_slice[0].toneless_lower_char();
        if first_v != 'u' {
            return ValidationStatus::Invalid("q_without_u");
        }
    }
    // - `gh` and `ngh` only precede `e`, `ê`, `i`
    if matches!(initial_str.as_str(), "gh" | "ngh") && !vowel_slice.is_empty() {
        let first_v = vowel_slice[0].toneless_lower_char();
        if !matches!(first_v, 'e' | 'ê' | 'i') {
            return ValidationStatus::Invalid("gh_ngh_front_vowel_violation");
        }
    }
    // - `c` never precedes front vowels `e`, `ê`, `i`, `y` (Vietnamese uses `k` instead)
    if initial_str == "c" && !vowel_slice.is_empty() {
        let first_v = vowel_slice[0].toneless_lower_char();
        if matches!(first_v, 'e' | 'ê' | 'i' | 'y') {
            return ValidationStatus::Invalid("c_before_front_vowel");
        }
    }
    // - `g` never precedes `e`, `ê`, `y` (Vietnamese uses `gh` before `e/ê`; `gi` is allowed)
    if initial_str == "g" && !vowel_slice.is_empty() {
        let first_v = vowel_slice[0].toneless_lower_char();
        if matches!(first_v, 'e' | 'ê' | 'y') {
            return ValidationStatus::Invalid("g_before_e_or_y");
        }
    }
    // - `ng` never precedes `e`, `ê`, `i`, `y` (Vietnamese uses `ngh` instead)
    if initial_str == "ng" && !vowel_slice.is_empty() {
        let first_v = vowel_slice[0].toneless_lower_char();
        if matches!(first_v, 'e' | 'ê' | 'i' | 'y') {
            return ValidationStatus::Invalid("ng_before_front_vowel");
        }
    }
    // - `gi` never precedes another `i` or `y` (e.g., `giis`)
    if initial_str == "gi" && !vowel_slice.is_empty() {
        let first_v = vowel_slice[0].toneless_lower_char();
        if matches!(first_v, 'i' | 'y') {
            return ValidationStatus::Invalid("gi_before_i_y");
        }
    }
    // - `qu` never precedes another `u` or `ư` (e.g., `quus`)
    if initial_str == "qu" && !vowel_slice.is_empty() {
        let first_v = vowel_slice[0].toneless_lower_char();
        if matches!(first_v, 'u' | 'ư') {
            return ValidationStatus::Invalid("qu_before_u");
        }
    }

    // 3. Validate vowel cluster (prefix-tolerant so late modifiers like `tieng`+`e` work)
    if !vowel_slice.is_empty() {
        let vowel_str: String = vowel_slice
            .iter()
            .map(|l| l.toneless_lower_char())
            .collect();
        if !is_valid_vowel_cluster_in_progress(&initial_str, &vowel_str) {
            return ValidationStatus::Invalid("invalid_vowel_cluster");
        }

        // 4. Validate coda consonants and vowel+coda compatibility
        if !coda_slice.is_empty() {
            let coda_str: String = coda_slice.iter().map(|l| l.toneless_lower_char()).collect();
            if !is_valid_coda(&coda_str) {
                return ValidationStatus::Invalid("invalid_coda_consonant");
            }

            if !can_vowel_take_coda_in_progress(&initial_str, &vowel_str, &coda_str) {
                return ValidationStatus::Invalid("vowel_cannot_take_coda");
            }

            // Stop codas (`c, ch, p, t`) can NEVER carry Huyền, Hỏi, or Ngã tones
            // (immediately catches `text`, `next`, `left`, `soft`, `shift`, `part`, `sort`, `port`, `short`)
            if is_stop_coda(&coda_str) && matches!(active_tone, Tone::Huyen | Tone::Hoi | Tone::Nga)
            {
                return ValidationStatus::Invalid("stop_coda_invalid_tone");
            }
        }
    }

    ValidationStatus::Valid
}

/// Validates whether `letters` is a **complete** valid Vietnamese syllable when a word boundary
/// (`Space`, `Enter`, punctuation) is pressed.
pub fn validate_complete_word(
    letters: &[VnLetter],
    active_tone: Tone,
    raw_ascii_lower: &str,
    allow_foreign_consonants: bool,
) -> ValidationStatus {
    if letters.is_empty() {
        return ValidationStatus::Valid;
    }

    let in_prog = validate_in_progress(letters, active_tone, allow_foreign_consonants);
    if !in_prog.is_valid() {
        return in_prog;
    }

    // Check if any Vietnamese transformation (diacritic, tone, `đ`, standalone `w`, or shorthand expansion) was applied
    let letters_lower: String = letters.iter().map(|l| l.toneless_lower_char()).collect();
    let has_any_vn_transform = active_tone != Tone::Ngang
        || letters_lower != raw_ascii_lower
        || letters.iter().any(|l| match *l {
            VnLetter::Vowel {
                from_standalone_w, ..
            } => l.has_diacritic_modifier() || from_standalone_w,
            VnLetter::Consonant { d_stroke, .. } => d_stroke,
        });

    if !has_any_vn_transform {
        return ValidationStatus::Valid;
    }

    let spans = analyze_spans(letters);
    let initial_slice = &letters[..spans.initial_end];
    let vowel_slice = &letters[spans.vowel_start..spans.vowel_end];
    let coda_slice = &letters[spans.vowel_end..];

    // Allow common Vietnamese chat abbreviations starting with `đ` (`đc`, `đt`, `đk`, `đh`, `đv`)
    if vowel_slice.is_empty() {
        if matches!(
            initial_slice.first(),
            Some(VnLetter::Consonant {
                base: 'd',
                d_stroke: true,
                ..
            })
        ) {
            return ValidationStatus::Valid;
        }
        return ValidationStatus::Invalid("consonant_only_with_tone");
    }

    // Protect common English words starting with bare `w` (as opposed to explicit `uw`)
    if let Some(VnLetter::Vowel {
        from_standalone_w: true,
        ..
    }) = letters.first()
        && is_common_bare_w_english_word(raw_ascii_lower)
    {
        return ValidationStatus::Invalid("bare_w_english_word");
    }

    let initial_str: String = initial_slice
        .iter()
        .map(|l| l.toneless_lower_char())
        .collect();
    // Bare `q` + `u` without a following vowel (e.g., `qus` -> `qú`) is not a valid Vietnamese syllable.
    if initial_str == "q" {
        return ValidationStatus::Invalid("incomplete_qu_digraph");
    }

    let vowel_str: String = vowel_slice
        .iter()
        .map(|l| l.toneless_lower_char())
        .collect();
    let coda_str: String = coda_slice.iter().map(|l| l.toneless_lower_char()).collect();

    // Complete coda check (`c` and `n` are valid, `ch`, `ng`, `nh`, `m`, `p`, `t` are valid)
    if !coda_str.is_empty() {
        if !is_valid_coda(&coda_str) {
            return ValidationStatus::Invalid("incomplete_coda");
        }
        if !can_vowel_take_coda_complete(&initial_str, &vowel_str, &coda_str) {
            return ValidationStatus::Invalid("invalid_vowel_coda_combination");
        }
    }

    // Complete vowel nucleus check (rejects unfinished transient pairs like bare `ie`, `ue`, `eu`, `uo`)
    if !is_valid_complete_vowel_cluster(&initial_str, &vowel_str, !coda_str.is_empty()) {
        return ValidationStatus::Invalid("incomplete_or_invalid_vowel_nucleus");
    }

    // Short vowels `ă` / `oă` cannot end an open syllable (except bare toneless `"ă"`):
    // restores English `raw`, `law`, `saw`, `draw`, `AWS`, `laws`.
    // Short vowels `â` / `uâ` cannot end a toned or 3+ letter open syllable (`SaaS`, `PaaS`, `BaaS`).
    if coda_str.is_empty()
        && ((matches!(vowel_str.as_str(), "ă" | "oă")
            && (letters.len() > 1 || active_tone != Tone::Ngang))
            || (matches!(vowel_str.as_str(), "â" | "uâ")
                && (active_tone != Tone::Ngang || letters.len() > 2)))
    {
        return ValidationStatus::Invalid("open_short_vowel");
    }

    // Stop codas (`c, ch, p, t`) in Vietnamese MUST carry Sắc or Nặng tone!
    // If a vowel modifier (`ô, ê, ă, â, ơ, ư`) or `đ` was triggered on a stop-coda word with Ngang tone,
    // it's an English double-vowel / `w` word like `root`, `boot`, `loop`, `hoop`, `meet`, `keep`, `deep`!
    if is_stop_coda(&coda_str) && active_tone == Tone::Ngang {
        return ValidationStatus::Invalid("stop_coda_missing_sac_or_nang_tone");
    }

    ValidationStatus::Valid
}

fn is_valid_initial(initial: &str, allow_foreign: bool) -> bool {
    match initial {
        "" | "b" | "c" | "d" | "đ" | "g" | "h" | "k" | "l" | "m" | "n" | "p" | "q" | "r" | "s"
        | "t" | "v" | "x" | "ch" | "gh" | "gi" | "kh" | "ng" | "ngh" | "nh" | "ph" | "qu"
        | "th" | "tr" => true,
        "f" | "j" | "w" | "z" => allow_foreign,
        _ => false,
    }
}

fn is_valid_vowel_cluster_in_progress(initial_str: &str, v: &str) -> bool {
    if initial_str == "qu" && v == "yu" {
        return true; // `quỵu` (`qu` + `yu` -> `quyu`)
    }
    matches!(
        v,
        // Single vowels
        "a" | "ă" | "â" | "e" | "ê" | "i" | "o" | "ô" | "ơ" | "u" | "ư" | "y"
        // 2-vowel diphthongs + transient pre-modifier states (`ie`, `ye`, `eu`, `ue`, `uo`, `ưo`, `uă`)
        | "ai" | "ao" | "au" | "ay"
        | "âu" | "ây"
        | "eo" | "eu" | "êu"
        | "ia" | "ie" | "iê" | "iu"
        | "oa" | "oă" | "oe" | "oi" | "oo"
        | "ôi"
        | "ơi"
        | "ua" | "uă" | "uâ" | "ue" | "uê" | "ui" | "uo" | "uô" | "uơ" | "uu" | "uy"
        | "ưa" | "ưi" | "ưo" | "ươ" | "ưu"
        | "ye" | "yê"
        // 3-vowel triphthongs + transient pre-modifier states
        | "ieu" | "iêu"
        | "yeu" | "yêu"
        | "oai" | "oay" | "oao" | "oeo"
        | "uay" | "uây"
        | "uoi" | "uôi" | "uơi" | "ươi" | "uou" | "ưou" | "ươu"
        | "uya" | "uye" | "uyê" | "uyu"
    )
}

fn is_valid_complete_vowel_cluster(initial_str: &str, v: &str, has_coda: bool) -> bool {
    if has_coda {
        // Closed syllables: only vowels capable of taking a final consonant
        matches!(
            v,
            "a" | "ă"
                | "â"
                | "e"
                | "ê"
                | "i"
                | "o"
                | "ô"
                | "ơ"
                | "u"
                | "ư"
                | "y"
                | "iê"
                | "yê"
                | "oa"
                | "oă"
                | "oe"
                | "oo"
                | "uâ"
                | "uê"
                | "uô"
                | "uy"
                | "ươ"
                | "uyê"
        )
    } else {
        if initial_str == "qu" && v == "yu" {
            return true; // `quỵu`
        }
        // Open syllables (including semi-vowel codas inside vowel_str)
        matches!(
            v,
            "a" | "ă"
                | "â"
                | "e"
                | "ê"
                | "i"
                | "o"
                | "ô"
                | "ơ"
                | "u"
                | "ư"
                | "y"
                | "ai"
                | "ao"
                | "au"
                | "ay"
                | "âu"
                | "ây"
                | "eo"
                | "êu"
                | "ia"
                | "iu"
                | "oa"
                | "oe"
                | "oi"
                | "ôi"
                | "ơi"
                | "ua"
                | "uê"
                | "ui"
                | "uơ"
                | "uy"
                | "ưa"
                | "ưi"
                | "ưu"
                | "iêu"
                | "yêu"
                | "oai"
                | "oay"
                | "oao"
                | "oeo"
                | "uây"
                | "uôi"
                | "ươi"
                | "ươu"
                | "uya"
                | "uyu"
        )
    }
}

fn is_valid_coda(coda: &str) -> bool {
    matches!(coda, "c" | "ch" | "m" | "n" | "ng" | "nh" | "p" | "t")
}

fn is_stop_coda(coda: &str) -> bool {
    matches!(coda, "c" | "ch" | "p" | "t")
}

fn can_vowel_take_coda_in_progress(initial_str: &str, vowel_str: &str, coda_str: &str) -> bool {
    // Any diphthong/triphthong already ending in semi-vowel `i, y, u, o` (except `uy` and `oo`)
    // or open `ia`, `ưa`, `yu` (`quỵu`) can NEVER take a consonant coda!
    match vowel_str {
        "ai" | "ao" | "au" | "ay" | "âu" | "ây" | "eo" | "eu" | "êu" | "ia" | "iu" | "oi"
        | "ôi" | "ơi" | "ui" | "ưi" | "ưa" | "ưu" | "yu" | "ieu" | "iêu" | "yeu" | "yêu"
        | "oai" | "oay" | "oao" | "oeo" | "uay" | "uây" | "uoi" | "uôi" | "uơi" | "ươi" | "uou"
        | "ưou" | "ươu" | "uya" | "uyu" => return false,
        "oo" => return matches!(coda_str, "c" | "n" | "ng"),
        _ => {}
    }

    // `gi` + `ê` represents the diphthong `iê` (`giếng`, `giềng`, `giếc`), so `ng` / `c` ARE valid!
    let is_gi_ie = initial_str == "gi" && vowel_str == "ê";

    // Velar `ng` cannot follow front/palatal vowels `i, y, ê, uy, ơ, uê` (catches `things`, `rings`, `kings`;
    // `e`/`oe` allowed for `xèng`, `kẻng`, `loẻng xoẻng`, `khoẻng`)
    if !is_gi_ie && coda_str == "ng" && matches!(vowel_str, "i" | "y" | "ê" | "uy" | "ơ" | "uê")
    {
        return false;
    }

    // Palatal `ch` / `nh` can only follow `a, ê, i, y, oa, uê, uy` (plus transient `e`/`oe` in-progress
    // so free-tone typing like `benhej` -> `bệnh` and `cheches` -> `chếch` still succeeds!)
    if matches!(coda_str, "ch" | "nh")
        && !matches!(
            vowel_str,
            "a" | "e" | "ê" | "i" | "y" | "oa" | "oe" | "uê" | "uy"
        )
    {
        return false;
    }

    true
}

fn can_vowel_take_coda_complete(initial_str: &str, vowel_str: &str, coda_str: &str) -> bool {
    if !can_vowel_take_coda_in_progress(initial_str, vowel_str, coda_str) {
        return false;
    }
    let is_gi_ie = initial_str == "gi" && vowel_str == "ê";
    // Complete syllable restrictions:
    // - `c` cannot close front vowels `i, y, ê, uy, uê` (Vietnamese uses `ch`: catches `pics`, `mics`, `tics`;
    //   `e`/`oe` allowed for `éc`, `séc`, `oéc`, `toéc`, `choéc`)
    if !is_gi_ie && coda_str == "c" && matches!(vowel_str, "i" | "y" | "ê" | "uy" | "uê") {
        return false;
    }
    // - `ch` / `nh` cannot close plain `e` / `oe` once complete (Vietnamese uses `êch`/`ênh`: catches `techs`)
    if matches!(coda_str, "ch" | "nh") && matches!(vowel_str, "e" | "oe") {
        return false;
    }
    true
}

fn is_common_bare_w_english_word(raw: &str) -> bool {
    matches!(
        raw,
        "w" | "was"
            | "war"
            | "wars"
            | "way"
            | "ways"
            | "wax"
            | "wan"
            | "wad"
            | "wads"
            | "wag"
            | "wags"
            | "win"
            | "wins"
            | "wit"
            | "wits"
            | "wig"
            | "wigs"
            | "wet"
            | "wets"
            | "wed"
            | "weds"
            | "who"
            | "why"
            | "wow"
            | "wows"
            | "won"
            | "wons"
            | "wom"
            | "worm"
            | "worms"
            | "worn"
            | "wong"
            | "wongs"
    )
}
