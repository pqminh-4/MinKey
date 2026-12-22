use serde::{Deserialize, Serialize};

use crate::chars::{BaseVowel, Tone, VnLetter, VowelMod, strip_diacritics};
use crate::config::{EngineConfig, InputMethod};
use crate::encodings::encode_utf8_to_charset;
use crate::input_methods::{KeyIntent, classify_key, is_word_key};
use crate::phonotactics::{validate_complete_word, validate_in_progress};
use crate::snippets::{SnippetContext, SnippetStore};
use crate::syllable::{
    SyllableBreakdown, analyze_spans, apply_tone_to_letters, breakdown_syllable,
};

/// Instruction returned to the OS keyboard hook for minimal, flicker-free text injection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum KeyAction {
    /// Let the physical keystroke pass straight through to the OS (`0` synthetic events).
    PassThrough,
    /// Swallow the physical keystroke, send `backspace_count` `VK_BACK`s, inject `insert_text`,
    /// and optionally move caret left by `cursor_move_left` characters (for `{{cursor}}` snippets).
    Replace {
        backspace_count: usize,
        insert_text: String,
        cursor_move_left: usize,
    },
}

/// Detailed result of processing a single keystroke.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessResult {
    pub action: KeyAction,
    /// Current surface string of the active word buffer (UTF-8).
    pub word_surface: String,
    /// Morphological breakdown of the active syllable (when non-empty).
    pub breakdown: Option<SyllableBreakdown>,
    /// `true` if Smart English Auto-Restore was triggered on this keystroke.
    pub restored_to_english: bool,
    /// Expanded snippet text if a macro/snippet fired on this boundary keystroke.
    pub expanded_snippet: Option<String>,
}

const MAX_WORD_LEN: usize = 64;

#[derive(Debug, Clone)]
struct BoundaryBackup {
    raw_keys: Vec<char>,
    raw_owners: Vec<Option<usize>>,
    letters: Vec<VnLetter>,
    active_tone: Tone,
    literal_locked: bool,
    double_undo_min_len: Option<usize>,
    triple_o_escape_idx: Option<usize>,
    displayed_encoded: String,
    trailing_boundary_chars: usize,
    prev_preceded_by_intra_token_sep: bool,
    prev_code_token_locked: bool,
    prev_pending_sentence_end: bool,
    prev_expect_sentence_cap: bool,
}

#[derive(Debug, Clone)]
struct SnippetUndoBackup {
    raw_keys: Vec<char>,
    expanded_with_boundary_encoded: String,
    prev_preceded_by_intra_token_sep: bool,
    prev_code_token_locked: bool,
    prev_pending_sentence_end: bool,
    prev_expect_sentence_cap: bool,
}

/// Stateful Vietnamese IME Engine (OS-agnostic, thread-safe when wrapped, zero heap bloat).
#[derive(Debug, Clone)]
pub struct Engine {
    config: EngineConfig,
    snippets: SnippetStore,
    /// Exact sequence of physical characters pressed during the current word.
    raw_keys: Vec<char>,
    /// Optional index into `letters` owned by each keystroke in `raw_keys` (`None` = syllable tone / literal).
    raw_owners: Vec<Option<usize>>,
    /// Structured Vietnamese letters for the current word.
    letters: Vec<VnLetter>,
    /// Active tone of the current syllable.
    active_tone: Tone,
    /// When `true`, further keys in the current word are appended literally without Vietnamese transforms.
    literal_locked: bool,
    /// Minimum `raw_keys.len()` where an intentional double-key undo (`ss`, `dd`, `aa`, `11`...) locked literal mode.
    double_undo_min_len: Option<usize>,
    /// Index in `raw_keys` of the 3rd `'o'` escape key when Telex `ooo` collapsed `ô` into `oo` (`xoong`/`too`/`room`).
    /// Omitted on Smart English Restore so `tooo ` -> `"too "` and `rooom ` -> `"room "`, while cleared on a 4th `'o'` (`coooo`).
    triple_o_escape_idx: Option<usize>,
    /// Set when a token exceeds `MAX_WORD_LEN` so characters 65+ pass through untouched until the next word boundary.
    overflow_literal_locked: bool,
    /// Exact encoded string currently displayed on the target application's screen for this word.
    displayed_encoded: String,
    /// Tracks if the last inserted letter came from a bracket vowel (`[` / `]`) for double-press undo.
    last_bracket_char: Option<char>,
    /// Tracks pending VIQR backslash escape (`\` followed by `.` / `?` / `'` / `d` / `0`...).
    viqr_escape_next: bool,
    /// Tracks if the active token was immediately preceded by an intra-token separator (`.`, `/`, `\`, `_`, `@`)
    /// after a non-empty word — prevents snippet expansion inside domains/emails/paths (`shopee.vn`, `my_ko`).
    preceded_by_intra_token_sep: bool,
    /// Tracks if the active token is inside a snake_case identifier or email (`_`, `@`) so Vietnamese marks stay off.
    code_token_locked: bool,
    /// Pending sentence-ending punctuation (`.`, `!`, `?`) awaiting space/tab for `auto_capitalize`.
    pending_sentence_end: bool,
    /// When `true` and `config.auto_capitalize` is enabled, the next lowercase word-starting letter is capitalized.
    expect_sentence_cap: bool,
    /// 1-word recall snapshot so deleting a mistyped digit/space/punctuation (`"la2"` + Backspace + `'f'`) restores `"la"`.
    boundary_backup: Option<BoundaryBackup>,
    /// 1-shot undo snapshot so pressing Backspace right after a snippet expansion reverts to the original trigger.
    snippet_undo: Option<SnippetUndoBackup>,
    /// Suppresses snippet re-expansion on the current word after the user explicitly undid it via Backspace.
    suppress_snippet_once: bool,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new(EngineConfig::default())
    }
}

impl Engine {
    pub fn new(config: EngineConfig) -> Self {
        Self::with_snippets(config, SnippetStore::with_defaults())
    }

    fn with_snippets(config: EngineConfig, snippets: SnippetStore) -> Self {
        Self {
            config,
            snippets,
            raw_keys: Vec::with_capacity(24),
            raw_owners: Vec::with_capacity(24),
            letters: Vec::with_capacity(24),
            active_tone: Tone::Ngang,
            literal_locked: false,
            double_undo_min_len: None,
            triple_o_escape_idx: None,
            overflow_literal_locked: false,
            displayed_encoded: String::with_capacity(32),
            last_bracket_char: None,
            viqr_escape_next: false,
            preceded_by_intra_token_sep: false,
            code_token_locked: false,
            pending_sentence_end: false,
            expect_sentence_cap: false,
            boundary_backup: None,
            snippet_undo: None,
            suppress_snippet_once: false,
        }
    }

    pub fn config(&self) -> &EngineConfig {
        &self.config
    }

    pub fn set_config(&mut self, config: EngineConfig) {
        self.config = config;
        self.reset();
    }

    pub fn snippets(&self) -> &SnippetStore {
        &self.snippets
    }

    pub fn snippets_mut(&mut self) -> &mut SnippetStore {
        &mut self.snippets
    }

    pub fn set_vietnamese_enabled(&mut self, enabled: bool) {
        if self.config.vietnamese_enabled != enabled {
            self.config.vietnamese_enabled = enabled;
            self.reset();
        }
    }

    pub fn toggle_vietnamese(&mut self) -> bool {
        let next = !self.config.vietnamese_enabled;
        self.set_vietnamese_enabled(next);
        next
    }

    /// Clears all word state including boundary recall (called on mouse clicks, focus switches, navigation keys).
    pub fn reset(&mut self) {
        self.clear_active_word();
        self.overflow_literal_locked = false;
        self.preceded_by_intra_token_sep = false;
        self.code_token_locked = false;
        self.pending_sentence_end = false;
        self.expect_sentence_cap = false;
        self.boundary_backup = None;
        self.snippet_undo = None;
    }

    /// Instantly restores the currently typed Vietnamese syllable back to its raw ASCII keystrokes
    /// and locks literal mode for the remainder of the word (typically bound to `Esc`).
    /// Returns `KeyAction::PassThrough` if no Vietnamese transformation is active, so `Esc` still
    /// closes dialogs/menus normally!
    pub fn restore_raw_word(&mut self) -> ProcessResult {
        if self.raw_keys.is_empty() || self.literal_locked {
            return ProcessResult {
                action: KeyAction::PassThrough,
                word_surface: self.current_word_utf8(),
                breakdown: None,
                restored_to_english: false,
                expanded_snippet: None,
            };
        }
        let raw_utf8 = self.restored_raw_string();
        let cur_utf8 = self.current_word_utf8();
        if cur_utf8 == raw_utf8 {
            return ProcessResult {
                action: KeyAction::PassThrough,
                word_surface: cur_utf8,
                breakdown: if self.letters.is_empty() {
                    None
                } else {
                    Some(breakdown_syllable(&self.letters, self.active_tone))
                },
                restored_to_english: false,
                expanded_snippet: None,
            };
        }

        let prev_displayed = self.displayed_encoded.clone();
        self.raw_keys = raw_utf8.chars().collect();
        self.raw_owners = vec![None; self.raw_keys.len()];
        self.literal_locked = true;
        self.active_tone = Tone::Ngang;
        self.double_undo_min_len = Some(self.raw_keys.len());
        self.triple_o_escape_idx = None;
        self.viqr_escape_next = false;
        self.last_bracket_char = None;
        let raw_encoded = encode_utf8_to_charset(&raw_utf8, self.config.charset);
        let (bs, ins) = minimal_replace(&prev_displayed, &raw_encoded);
        self.displayed_encoded = raw_encoded;

        ProcessResult {
            action: KeyAction::Replace {
                backspace_count: bs,
                insert_text: ins,
                cursor_move_left: 0,
            },
            word_surface: raw_utf8,
            breakdown: None,
            restored_to_english: true,
            expanded_snippet: None,
        }
    }

    fn clear_active_word(&mut self) {
        self.raw_keys.clear();
        self.raw_owners.clear();
        self.letters.clear();
        self.active_tone = Tone::Ngang;
        self.literal_locked = false;
        self.double_undo_min_len = None;
        self.triple_o_escape_idx = None;
        self.displayed_encoded.clear();
        self.last_bracket_char = None;
        self.viqr_escape_next = false;
        self.suppress_snippet_once = false;
    }

    /// Returns `raw_keys` formatted for English restoration, omitting the single escape `'o'`
    /// if Telex triple-`o` (`tooo`, `rooom`, `booom`) collapsed `ô` into `oo`.
    fn restored_raw_string(&self) -> String {
        if let Some(skip_idx) = self.triple_o_escape_idx {
            self.raw_keys
                .iter()
                .enumerate()
                .filter_map(|(i, &c)| (i != skip_idx).then_some(c))
                .collect()
        } else {
            self.raw_keys.iter().collect()
        }
    }

    fn is_in_progress_valid(&self, tone: Tone) -> bool {
        let cur_raw = self.restored_raw_string();
        let cur_surf: String = self.letters.iter().map(|l| l.to_unicode()).collect();
        let in_vn_wl = self.matches_user_vn_word_or_prefix(&cur_raw, &cur_surf);
        let allow_foreign = self.config.allow_foreign_consonants || in_vn_wl;
        validate_in_progress(&self.letters, tone, allow_foreign).is_valid() || in_vn_wl
    }
    fn matches_user_vn_word_or_prefix(&self, raw_candidate: &str, surface_candidate: &str) -> bool {
        if self.config.user_vietnamese_words.is_empty() {
            return false;
        }
        let raw_lower = raw_candidate.to_lowercase();
        let surf_lower = surface_candidate.to_lowercase();
        let surf_stripped = strip_diacritics(&surf_lower);
        self.config.user_vietnamese_words.iter().any(|w| {
            let wt = w.trim().to_lowercase();
            if wt.is_empty() {
                return false;
            }
            let wt_stripped = strip_diacritics(&wt);
            wt.starts_with(&raw_lower)
                || wt.starts_with(&surf_lower)
                || (!surf_stripped.is_empty() && wt_stripped.starts_with(&surf_stripped))
        })
    }

    fn push_raw(&mut self, ch: char, owner: Option<usize>) {
        self.raw_keys.push(ch);
        self.raw_owners.push(owner);
    }

    fn set_last_raw_owner(&mut self, owner: Option<usize>) {
        if let Some(last) = self.raw_owners.last_mut() {
            *last = owner;
        }
    }

    fn pop_raw(&mut self) {
        self.raw_keys.pop();
        self.raw_owners.pop();
    }

    pub fn current_word_utf8(&self) -> String {
        if self.literal_locked {
            self.raw_keys.iter().collect()
        } else {
            self.letters.iter().map(|l| l.to_unicode()).collect()
        }
    }

    pub fn current_raw_string(&self) -> String {
        self.raw_keys.iter().collect()
    }

    /// Returns `true` if the engine currently holds an active word, boundary recall snapshot,
    /// snippet undo snapshot, or pending VIQR escape that should be cleared on focus transitions.
    pub fn has_pending_buffer(&self) -> bool {
        !self.raw_keys.is_empty()
            || self.overflow_literal_locked
            || self.boundary_backup.is_some()
            || self.snippet_undo.is_some()
            || self.viqr_escape_next
    }

    /// Process a `Backspace` keystroke, including unlocking typos, undoing snippet expansions,
    /// and recalling words across deleted digits/spaces.
    pub fn process_backspace(&mut self) -> ProcessResult {
        if self.overflow_literal_locked {
            return ProcessResult {
                action: KeyAction::PassThrough,
                word_surface: String::new(),
                breakdown: None,
                restored_to_english: false,
                expanded_snippet: None,
            };
        }

        // VIQR: Backspace immediately after pending `\` deletes ONLY the `\` without touching the preceding letter!
        if self.viqr_escape_next {
            self.viqr_escape_next = false;
            if self.displayed_encoded.ends_with('\\') {
                self.displayed_encoded.pop();
            }
            let word_surface = self.current_word_utf8();
            let breakdown = if self.literal_locked || self.letters.is_empty() {
                None
            } else {
                Some(breakdown_syllable(&self.letters, self.active_tone))
            };
            return ProcessResult {
                action: KeyAction::PassThrough,
                word_surface,
                breakdown,
                restored_to_english: false,
                expanded_snippet: None,
            };
        }

        if self.raw_keys.is_empty() {
            // Undo a just-expanded snippet back to its original trigger word (`"ko "` -> `"không "` + Backspace -> `"ko"`)
            if let Some(undo) = self.snippet_undo.take() {
                let raw_utf8: String = undo.raw_keys.iter().collect();
                let raw_encoded = encode_utf8_to_charset(&raw_utf8, self.config.charset);
                let (bs, ins) = minimal_replace(&undo.expanded_with_boundary_encoded, &raw_encoded);
                self.raw_keys = undo.raw_keys;
                self.raw_owners = vec![None; self.raw_keys.len()];
                self.letters.clear();
                self.active_tone = Tone::Ngang;
                self.literal_locked = true;
                self.double_undo_min_len = Some(self.raw_keys.len());
                self.suppress_snippet_once = true;
                self.displayed_encoded = raw_encoded;
                self.preceded_by_intra_token_sep = undo.prev_preceded_by_intra_token_sep;
                self.code_token_locked = undo.prev_code_token_locked;
                self.pending_sentence_end = undo.prev_pending_sentence_end;
                self.expect_sentence_cap = undo.prev_expect_sentence_cap;
                return ProcessResult {
                    action: KeyAction::Replace {
                        backspace_count: bs,
                        insert_text: ins,
                        cursor_move_left: 0,
                    },
                    word_surface: raw_utf8,
                    breakdown: None,
                    restored_to_english: false,
                    expanded_snippet: None,
                };
            }

            // Check if the user is deleting trailing boundary char(s) (e.g. `'2'` in `"la2"` or `' '` in `"la "`)
            if let Some(mut backup) = self.boundary_backup.take() {
                backup.trailing_boundary_chars = backup.trailing_boundary_chars.saturating_sub(1);
                if backup.trailing_boundary_chars == 0 {
                    self.raw_keys = backup.raw_keys;
                    self.raw_owners = backup.raw_owners;
                    self.letters = backup.letters;
                    self.active_tone = backup.active_tone;
                    self.literal_locked = backup.literal_locked;
                    self.double_undo_min_len = backup.double_undo_min_len;
                    self.triple_o_escape_idx = backup.triple_o_escape_idx;
                    self.displayed_encoded = backup.displayed_encoded;
                    self.preceded_by_intra_token_sep = backup.prev_preceded_by_intra_token_sep;
                    self.code_token_locked = backup.prev_code_token_locked;
                    self.pending_sentence_end = backup.prev_pending_sentence_end;
                    self.expect_sentence_cap = backup.prev_expect_sentence_cap;
                    let word_surface = self.current_word_utf8();
                    let breakdown = if self.literal_locked || self.letters.is_empty() {
                        None
                    } else {
                        Some(breakdown_syllable(&self.letters, self.active_tone))
                    };
                    return ProcessResult {
                        action: KeyAction::PassThrough,
                        word_surface,
                        breakdown,
                        restored_to_english: false,
                        expanded_snippet: None,
                    };
                }
                self.boundary_backup = Some(backup);
            }

            return ProcessResult {
                action: KeyAction::PassThrough,
                word_surface: String::new(),
                breakdown: None,
                restored_to_english: false,
                expanded_snippet: None,
            };
        }

        let prev_displayed = self.displayed_encoded.clone();
        self.last_bracket_char = None;
        self.viqr_escape_next = false;

        // English mode (`EN`): pop raw snippet buffer directly without replaying Vietnamese rules
        if !self.config.vietnamese_enabled {
            self.pop_raw();
            if self.raw_keys.is_empty() {
                self.clear_active_word();
                return ProcessResult {
                    action: KeyAction::PassThrough,
                    word_surface: String::new(),
                    breakdown: None,
                    restored_to_english: false,
                    expanded_snippet: None,
                };
            }
            let s = self.current_raw_string();
            self.displayed_encoded = s.clone();
            return ProcessResult {
                action: KeyAction::PassThrough,
                word_surface: s,
                breakdown: None,
                restored_to_english: false,
                expanded_snippet: None,
            };
        }

        if self.literal_locked {
            self.pop_raw();
            if self.raw_keys.is_empty() {
                self.clear_active_word();
                let action = diff_for_backspace(&prev_displayed, "");
                return ProcessResult {
                    action,
                    word_surface: String::new(),
                    breakdown: None,
                    restored_to_english: false,
                    expanded_snippet: None,
                };
            }

            // Stay literal if inside a code/email token (`my_tieenk\b`) OR still at/beyond an intentional
            // double-key escape (`t-a-s-s` -> `"tas"`). Otherwise replay remaining `raw_keys` to unlock Vietnamese!
            let keep_double_escape = if self.code_token_locked {
                true
            } else {
                match self.double_undo_min_len {
                    Some(min_len) if self.raw_keys.len() >= min_len => true,
                    _ => {
                        self.double_undo_min_len = None;
                        false
                    }
                }
            };

            if !keep_double_escape {
                let remaining = self.raw_keys.clone();
                let mut replay_cfg = self.config.clone();
                replay_cfg.snippets_enabled = false;
                let mut replayed = Self::with_snippets(replay_cfg, SnippetStore::new());
                for c in remaining {
                    let _ = replayed.process_char(c);
                }
                self.raw_keys = replayed.raw_keys;
                self.raw_owners = replayed.raw_owners;
                self.letters = replayed.letters;
                self.active_tone = replayed.active_tone;
                self.literal_locked = replayed.literal_locked;
                self.double_undo_min_len = replayed.double_undo_min_len;
                self.triple_o_escape_idx = replayed.triple_o_escape_idx;
            }

            let new_utf8 = self.current_word_utf8();
            let new_encoded = encode_utf8_to_charset(&new_utf8, self.config.charset);
            self.displayed_encoded = new_encoded.clone();
            let action = diff_for_backspace(&prev_displayed, &new_encoded);
            let breakdown = if self.literal_locked || self.letters.is_empty() {
                None
            } else {
                Some(breakdown_syllable(&self.letters, self.active_tone))
            };
            return ProcessResult {
                action,
                word_surface: new_utf8,
                breakdown,
                restored_to_english: false,
                expanded_snippet: None,
            };
        }

        // Pop the last visual letter from `letters` and drop only the raw keystrokes owned by it
        // so original ASCII keystrokes for remaining letters stay intact for Smart English Restore!
        let removed_idx = self.letters.len().saturating_sub(1);
        let removed_letter = self.letters.pop();
        if removed_letter.is_some() {
            // Un-harmonize `ươ` -> `uơ` when backspacing back to an open 2-vowel syllable after `h`/`th`/`kh`
            // (so `"thuowngr\b\b "` produces `"thuở "` instead of failing complete-syllable check on `"thưở"`!).
            self.unharmonize_uo_horn_if_open();

            let clear_tone = !self.letters.iter().any(|l| l.is_vowel());
            if clear_tone {
                self.active_tone = Tone::Ngang;
            } else {
                let _ = apply_tone_to_letters(
                    &mut self.letters,
                    self.active_tone,
                    self.config.tone_style,
                );
            }

            if self.raw_owners.len() == self.raw_keys.len() {
                let mut kept_keys = Vec::with_capacity(self.raw_keys.len());
                let mut kept_owners = Vec::with_capacity(self.raw_owners.len());
                let prev_idx_missing_owner =
                    removed_idx > 0 && !self.raw_owners.contains(&Some(removed_idx - 1));
                // If we just popped `ơ` (`removed_idx`) from `ươ` while `letters[removed_idx - 1]`
                // is still `ư` (horn), transfer the horn trigger (`'w'`/`'7'`/`'+'`) to `removed_idx - 1`
                // so `raw_keys` keeps `'w'` for `"dduow\b"` -> `"đư"` (`raw = "dduw"`).
                let preserve_uo_horn_key = removed_idx > 0
                    && matches!(
                        removed_letter,
                        Some(VnLetter::Vowel {
                            base: BaseVowel::O,
                            modifier: VowelMod::Horn,
                            ..
                        })
                    )
                    && matches!(
                        self.letters.get(removed_idx - 1),
                        Some(VnLetter::Vowel {
                            base: BaseVowel::U,
                            modifier: VowelMod::Horn,
                            ..
                        })
                    );
                let mut replaced_shorthand = false;
                for (&k, &owner) in self.raw_keys.iter().zip(self.raw_owners.iter()) {
                    if owner == Some(removed_idx) {
                        if preserve_uo_horn_key && !k.eq_ignore_ascii_case(&'o') {
                            kept_keys.push(k);
                            kept_owners.push(Some(removed_idx - 1));
                            continue;
                        }
                        // When popping the 2nd letter of a `quick_end_consonants` pair (`g` -> `ng`),
                        // keep the remaining 1st consonant (`n`) in `raw_keys` so Smart English Restore
                        // and snippet matching stay synchronized with the visible text (`ban`).
                        if prev_idx_missing_owner
                            && !replaced_shorthand
                            && let Some(prev_letter) = self.letters.get(removed_idx - 1)
                        {
                            kept_keys.push(prev_letter.to_unicode());
                            kept_owners.push(Some(removed_idx - 1));
                            replaced_shorthand = true;
                        }
                        continue;
                    }
                    if clear_tone && owner.is_none() {
                        continue;
                    }
                    kept_keys.push(k);
                    kept_owners.push(owner);
                }
                self.raw_keys = kept_keys;
                self.raw_owners = kept_owners;
                if let Some(esc_idx) = self.triple_o_escape_idx
                    && esc_idx >= self.raw_keys.len()
                {
                    self.triple_o_escape_idx = None;
                }
            }
        }

        let new_utf8: String = self.letters.iter().map(|l| l.to_unicode()).collect();
        if self.letters.is_empty() {
            self.clear_active_word();
            let action = diff_for_backspace(&prev_displayed, "");
            return ProcessResult {
                action,
                word_surface: String::new(),
                breakdown: None,
                restored_to_english: false,
                expanded_snippet: None,
            };
        }

        if self.raw_keys.is_empty() {
            self.raw_keys = new_utf8.chars().collect();
            self.raw_owners = vec![None; self.raw_keys.len()];
        }
        let new_encoded = encode_utf8_to_charset(&new_utf8, self.config.charset);
        self.displayed_encoded = new_encoded.clone();
        let action = diff_for_backspace(&prev_displayed, &new_encoded);
        let breakdown = Some(breakdown_syllable(&self.letters, self.active_tone));

        ProcessResult {
            action,
            word_surface: new_utf8,
            breakdown,
            restored_to_english: false,
            expanded_snippet: None,
        }
    }

    /// Convenience wrapper using the default snippet context (current local time, empty clipboard).
    pub fn process_char(&mut self, ch: char) -> ProcessResult {
        self.process_char_with_context(ch, &SnippetContext::default())
    }

    /// Processes a printable character keystroke (including Space, Enter, Tab, Punctuation, Letters, Digits).
    pub fn process_char_with_context(
        &mut self,
        ch: char,
        snippet_ctx: &SnippetContext,
    ) -> ProcessResult {
        // Any printable key cancels 1-shot snippet Backspace undo
        self.snippet_undo = None;

        // English mode (`EN`): bypass Vietnamese transforms, optionally track raw word for snippets & auto-cap
        if !self.config.vietnamese_enabled {
            return self.process_english_mode_char(ch, snippet_ctx);
        }

        let is_word = is_word_key(
            ch,
            self.config.input_method,
            self.config.telex_bracket_vowels,
            &self.config.custom_keymap,
        );

        // Stay literal pass-through on overflowed 64+ char tokens (URLs/hashes/IDs) until a word separator!
        if self.overflow_literal_locked {
            if !is_word && !matches!(ch, '.' | '/' | '\\' | '_' | '@' | '-' | ':') {
                self.overflow_literal_locked = false;
                self.update_delimiter_flags_on_boundary(ch);
                self.update_sentence_cap_on_boundary(ch);
            }
            return ProcessResult {
                action: KeyAction::PassThrough,
                word_surface: String::new(),
                breakdown: None,
                restored_to_english: false,
                expanded_snippet: None,
            };
        }

        // Prevent quadratic Backspace replay cost on extremely long literal/URL tokens
        // while keeping characters 65+ untouched until the next word boundary!
        if self.raw_keys.len() >= MAX_WORD_LEN {
            self.clear_active_word();
            self.boundary_backup = None;
            if is_word || matches!(ch, '.' | '/' | '\\' | '_' | '@' | '-' | ':') {
                self.overflow_literal_locked = true;
            } else {
                self.update_delimiter_flags_on_boundary(ch);
                self.update_sentence_cap_on_boundary(ch);
            }
            return ProcessResult {
                action: KeyAction::PassThrough,
                word_surface: String::new(),
                breakdown: None,
                restored_to_english: false,
                expanded_snippet: None,
            };
        }

        // VIQR `\` escape prefix (`ddi\.` -> `đi.`, `kho^ng\?` -> `không?`, `Vie^.t\0` -> `Viêt`, `C:\doc` -> `C:\doc`)
        if self.config.input_method == InputMethod::Viqr {
            if self.viqr_escape_next {
                self.viqr_escape_next = false;
                // VIQR explicit RemoveTone (`\0`): strip tone mark & backslash on active toned syllable
                if ch == '0'
                    && !self.raw_keys.is_empty()
                    && !self.literal_locked
                    && self.active_tone != Tone::Ngang
                {
                    let prev_displayed = self.displayed_encoded.clone();
                    self.active_tone = Tone::Ngang;
                    for l in &mut self.letters {
                        l.set_tone(Tone::Ngang);
                    }
                    let new_utf8 = self.current_word_utf8();
                    let new_encoded = encode_utf8_to_charset(&new_utf8, self.config.charset);
                    let (bs, ins) = minimal_replace(&prev_displayed, &new_encoded);
                    self.displayed_encoded = new_encoded;
                    let breakdown = if self.letters.is_empty() {
                        None
                    } else {
                        Some(breakdown_syllable(&self.letters, self.active_tone))
                    };
                    return ProcessResult {
                        action: KeyAction::Replace {
                            backspace_count: bs,
                            insert_text: ins,
                            cursor_move_left: 0,
                        },
                        word_surface: new_utf8,
                        breakdown,
                        restored_to_english: false,
                        expanded_snippet: None,
                    };
                }
                if matches!(
                    ch,
                    '\'' | '`' | '?' | '~' | '.' | '^' | '+' | '*' | '(' | '\\'
                ) {
                    if self.raw_keys.is_empty() {
                        // Standalone `\.` / `\?` / `\\` on empty buffer: strip the leading `\` cleanly!
                        let had_backslash = self.displayed_encoded == "\\";
                        self.clear_active_word();
                        self.update_sentence_cap_on_boundary(ch);
                        return ProcessResult {
                            action: if had_backslash {
                                KeyAction::Replace {
                                    backspace_count: 1,
                                    insert_text: ch.to_string(),
                                    cursor_move_left: 0,
                                }
                            } else {
                                KeyAction::PassThrough
                            },
                            word_surface: String::new(),
                            breakdown: None,
                            restored_to_english: false,
                            expanded_snippet: None,
                        };
                    }
                    return self.handle_word_boundary(ch, snippet_ctx);
                }
                if matches!(ch, 'd' | 'D') {
                    // On an empty buffer (`C:\doc`, `D:\data`), keep `\` as a literal path separator
                    // and start a fresh word with `d`/`D` instead of deleting the backslash!
                    if self.raw_keys.is_empty() {
                        self.clear_active_word();
                        self.preceded_by_intra_token_sep = true;
                        // Fall through to normal processing of `d`/`D`
                    } else {
                        self.boundary_backup = None;
                        let prev_displayed = self.displayed_encoded.clone();
                        // Mid-word `\d` (`ddi\d` -> `đid`, `ta'\d` -> `tád`, `d\d` -> `dd`):
                        // synchronize `raw_keys` from rendered `letters` before locking literal so prior
                        // diacritics are preserved AND Backspace never replays `dd` into `đ`!
                        if !self.literal_locked {
                            self.lock_after_double_undo(ch);
                        } else {
                            self.push_raw(ch, None);
                        }
                        let new_utf8 = self.current_word_utf8();
                        let new_encoded = encode_utf8_to_charset(&new_utf8, self.config.charset);
                        let action = diff_for_char_press(&prev_displayed, &new_encoded, ch);
                        self.displayed_encoded = new_encoded;
                        return ProcessResult {
                            action,
                            word_surface: new_utf8,
                            breakdown: None,
                            restored_to_english: false,
                            expanded_snippet: None,
                        };
                    }
                } else {
                    // Non-VIQR character after `\`: finalize any pending word (keeping the literal `\`),
                    // then handle `ch` cleanly!
                    if !self.raw_keys.is_empty() && !is_word {
                        let prev_displayed = self.displayed_encoded.clone();
                        let mut final_word_utf8 = self.current_word_utf8();
                        let raw_string = self.restored_raw_string();
                        let raw_lower = raw_string.to_ascii_lowercase();
                        let mut restored = false;
                        if !self.literal_locked
                            && self.config.spellcheck_enabled
                            && self.config.smart_english_restore
                            && !self.matches_user_vn_word_or_prefix(&raw_lower, &final_word_utf8)
                            && !validate_complete_word(
                                &self.letters,
                                self.active_tone,
                                &raw_lower,
                                self.config.allow_foreign_consonants,
                            )
                            .is_valid()
                        {
                            if final_word_utf8 != raw_string {
                                restored = true;
                            }
                            final_word_utf8 = raw_string;
                        }
                        let mut target_utf8 = final_word_utf8;
                        target_utf8.push('\\');
                        target_utf8.push(ch);
                        let target_encoded =
                            encode_utf8_to_charset(&target_utf8, self.config.charset);
                        let action = diff_for_char_press(&prev_displayed, &target_encoded, ch);
                        self.update_delimiter_flags_on_boundary(ch);
                        self.update_sentence_cap_on_boundary(ch);
                        self.clear_active_word();
                        return ProcessResult {
                            action,
                            word_surface: String::new(),
                            breakdown: None,
                            restored_to_english: restored,
                            expanded_snippet: None,
                        };
                    }
                    self.clear_active_word();
                    self.preceded_by_intra_token_sep = true;
                }
            } else if ch == '\\' {
                self.viqr_escape_next = true;
                self.displayed_encoded.push('\\');
                return ProcessResult {
                    action: KeyAction::PassThrough,
                    word_surface: self.current_word_utf8(),
                    breakdown: if self.literal_locked || self.letters.is_empty() {
                        None
                    } else {
                        Some(breakdown_syllable(&self.letters, self.active_tone))
                    },
                    restored_to_english: false,
                    expanded_snippet: None,
                };
            }
        }

        // Allow snippet triggers containing digits, `_`, `#`, `/`, `;`, `@` (`t2`, `q1`, `#sig`, `my_sig`, `/date`, `á_1`)
        // to stay in the literal snippet buffer ONLY when they match a real enabled trigger prefix!
        if !is_word && self.config.snippets_enabled {
            let mut raw_candidate = self.current_raw_string();
            raw_candidate.push(ch);
            let mut surf_candidate = self.current_word_utf8();
            surf_candidate.push(ch);
            let raw_matches = !self.preceded_by_intra_token_sep
                && !ch.is_whitespace()
                && self.snippets.has_enabled_trigger_prefix(&raw_candidate);
            let surf_matches = !raw_matches
                && !self.preceded_by_intra_token_sep
                && !ch.is_whitespace()
                && self.snippets.has_enabled_trigger_prefix(&surf_candidate);
            if raw_matches || surf_matches {
                self.boundary_backup = None;
                self.pending_sentence_end = false;
                self.expect_sentence_cap = false;
                let prev_displayed = self.displayed_encoded.clone();
                if surf_matches {
                    self.raw_keys = surf_candidate.chars().collect();
                    self.raw_owners = vec![None; self.raw_keys.len()];
                } else {
                    self.push_raw(ch, None);
                }
                self.literal_locked = true;
                self.double_undo_min_len = Some(self.raw_keys.len());
                let new_utf8 = self.current_raw_string();
                let new_encoded = encode_utf8_to_charset(&new_utf8, self.config.charset);
                let action = diff_for_char_press(&prev_displayed, &new_encoded, ch);
                self.displayed_encoded = new_encoded;
                return ProcessResult {
                    action,
                    word_surface: new_utf8,
                    breakdown: None,
                    restored_to_english: false,
                    expanded_snippet: None,
                };
            }
        }

        if !is_word {
            return self.handle_word_boundary(ch, snippet_ctx);
        }

        // Starting or continuing a word clears any previous word's boundary recall snapshot
        self.boundary_backup = None;
        self.pending_sentence_end = false;

        // Auto-capitalize first lowercase letter after sentence punctuation + Space or Enter
        let pressed_ch = ch;
        let ch = if self.config.auto_capitalize
            && self.expect_sentence_cap
            && self.raw_keys.is_empty()
            && !self.preceded_by_intra_token_sep
            && ch.is_ascii_lowercase()
        {
            self.expect_sentence_cap = false;
            ch.to_ascii_uppercase()
        } else {
            if self.raw_keys.is_empty() {
                self.expect_sentence_cap = false;
            }
            ch
        };

        // If inside a snake_case identifier or email (`my_var_name`, `user@host`), stay literal ASCII!
        if self.raw_keys.is_empty() && self.code_token_locked {
            self.literal_locked = true;
        }

        // If literal_locked is already active for this word, VIQR / Custom sentence punctuation (`.` / `?`)
        // should still end the word so `hello.to^i ` produces `hello.tôi `!
        if self.literal_locked
            && matches!(
                self.config.input_method,
                InputMethod::Viqr | InputMethod::Custom
            )
            && matches!(ch, '.' | '?')
        {
            // Keep punctuation inside literal snippet triggers (e.g. `v1.0`, `.sig`, `?help`)
            let mut cand = self.current_raw_string();
            cand.push(ch);
            if !(self.config.snippets_enabled
                && !self.preceded_by_intra_token_sep
                && self.snippets.has_enabled_trigger_prefix(&cand))
            {
                return self.handle_word_boundary(ch, snippet_ctx);
            }
        }

        let prev_displayed = self.displayed_encoded.clone();
        self.push_raw(ch, None);

        // If literal_locked is already active for this word, append `ch` literally
        if self.literal_locked {
            let new_utf8 = self.current_raw_string();
            let new_encoded = encode_utf8_to_charset(&new_utf8, self.config.charset);
            let action = diff_for_char_press(&prev_displayed, &new_encoded, pressed_ch);
            self.displayed_encoded = new_encoded;
            return ProcessResult {
                action,
                word_surface: new_utf8,
                breakdown: None,
                restored_to_english: false,
                expanded_snippet: None,
            };
        }

        // Foreign initial consonant fast-lock (`f`, `j`, `z` at start of word ONLY when spellcheck is active
        // and not exempted by `user_vietnamese_words`)
        if self.letters.is_empty()
            && !self.config.allow_foreign_consonants
            && self.config.spellcheck_enabled
            && matches!(ch.to_ascii_lowercase(), 'f' | 'j' | 'z')
        {
            let first_s = ch.to_string();
            if !self.matches_user_vn_word_or_prefix(&first_s, &first_s) {
                self.literal_locked = true;
                let new_utf8 = self.current_raw_string();
                let new_encoded = encode_utf8_to_charset(&new_utf8, self.config.charset);
                let action = diff_for_char_press(&prev_displayed, &new_encoded, pressed_ch);
                self.displayed_encoded = new_encoded;
                return ProcessResult {
                    action,
                    word_surface: new_utf8,
                    breakdown: None,
                    restored_to_english: false,
                    expanded_snippet: None,
                };
            }
        }

        let mut restored_to_english = false;
        let intent = classify_key(
            ch,
            self.config.input_method,
            self.config.telex_bracket_vowels,
            &self.config.custom_keymap,
        );

        let applied = self.apply_intent(ch, intent);

        if !applied && !self.literal_locked {
            // Append as ordinary letter; if `ch` is a non-letter (e.g. unapplied VNI digit `'2'` in `"t2"`,
            // VIQR `.` in `".sig"`, or unapplied VNI digit `'9'` in `"la9"`):
            // 1. Check if raw/surface + `ch` matches an enabled snippet trigger prefix (fixes `t2`, `q1`, `.sig`, `?help` in VNI/VIQR/Custom!)
            // 2. Otherwise treat cleanly as a boundary char so `"tháng9"` stays `"tháng9"` and Backspace recalls `"tháng"`!
            if !self.try_append_shorthand_or_letter(ch) {
                let raw_candidate = self.current_raw_string();
                let mut surf_candidate: String =
                    self.letters.iter().map(|l| l.to_unicode()).collect();
                surf_candidate.push(ch);
                let raw_snip = self.config.snippets_enabled
                    && !self.preceded_by_intra_token_sep
                    && !ch.is_whitespace()
                    && self.snippets.has_enabled_trigger_prefix(&raw_candidate);
                let surf_snip = !raw_snip
                    && self.config.snippets_enabled
                    && !self.preceded_by_intra_token_sep
                    && !ch.is_whitespace()
                    && self.snippets.has_enabled_trigger_prefix(&surf_candidate);
                if raw_snip || surf_snip {
                    if surf_snip {
                        self.raw_keys = surf_candidate.chars().collect();
                        self.raw_owners = vec![None; self.raw_keys.len()];
                    }
                    self.literal_locked = true;
                    self.double_undo_min_len = Some(self.raw_keys.len());
                    let new_utf8 = self.current_raw_string();
                    let new_encoded = encode_utf8_to_charset(&new_utf8, self.config.charset);
                    let action = diff_for_char_press(&prev_displayed, &new_encoded, pressed_ch);
                    self.displayed_encoded = new_encoded;
                    return ProcessResult {
                        action,
                        word_surface: new_utf8,
                        breakdown: None,
                        restored_to_english: false,
                        expanded_snippet: None,
                    };
                }
                self.pop_raw();
                return self.handle_word_boundary(ch, snippet_ctx);
            }
        }

        // Re-apply active tone placement after any structural change to vowels/codas
        if !self.literal_locked && self.active_tone != Tone::Ngang {
            let _ =
                apply_tone_to_letters(&mut self.letters, self.active_tone, self.config.tone_style);
        }

        // Validate in-progress Vietnamese phonotactics (respecting `user_vietnamese_words` whitelist!)
        if !self.literal_locked && self.config.spellcheck_enabled {
            let cur_raw = self.restored_raw_string();
            let cur_surf = self.current_word_utf8();
            let allow_foreign_here = self.config.allow_foreign_consonants
                || self.matches_user_vn_word_or_prefix(&cur_raw, &cur_surf);
            let status = validate_in_progress(&self.letters, self.active_tone, allow_foreign_here);
            if !status.is_valid()
                && self.config.smart_english_restore
                && !self.matches_user_vn_word_or_prefix(&cur_raw, &cur_surf)
            {
                let had_vn_diff = cur_surf != cur_raw;
                if let Some(skip_idx) = self.triple_o_escape_idx.take()
                    && skip_idx < self.raw_keys.len()
                {
                    self.raw_keys.remove(skip_idx);
                    self.raw_owners.remove(skip_idx);
                }
                self.literal_locked = true;
                self.active_tone = Tone::Ngang;
                restored_to_english = had_vn_diff;
            }
        }

        let new_utf8 = self.current_word_utf8();
        let new_encoded = encode_utf8_to_charset(&new_utf8, self.config.charset);
        let action = diff_for_char_press(&prev_displayed, &new_encoded, pressed_ch);
        self.displayed_encoded = new_encoded;

        let breakdown = if self.literal_locked || self.letters.is_empty() {
            None
        } else {
            Some(breakdown_syllable(&self.letters, self.active_tone))
        };

        ProcessResult {
            action,
            word_surface: new_utf8,
            breakdown,
            restored_to_english,
            expanded_snippet: None,
        }
    }

    /// Simulates typing an entire text sequence and returns the resulting string (ideal for tests & Sandbox).
    pub fn feed_str(&mut self, input: &str) -> String {
        let mut screen = String::with_capacity(input.len() * 2);
        let mut cursor_pos = 0usize; // char index in `screen`

        for ch in input.chars() {
            let res = if ch == '\u{0008}' {
                self.process_backspace()
            } else {
                self.process_char(ch)
            };

            match res.action {
                KeyAction::PassThrough => {
                    if ch == '\u{0008}' {
                        if cursor_pos > 0 {
                            let byte_idx = char_to_byte_idx(&screen, cursor_pos - 1);
                            let end_byte = char_to_byte_idx(&screen, cursor_pos);
                            screen.replace_range(byte_idx..end_byte, "");
                            cursor_pos -= 1;
                        }
                    } else {
                        let byte_idx = char_to_byte_idx(&screen, cursor_pos);
                        screen.insert(byte_idx, ch);
                        cursor_pos += 1;
                    }
                }
                KeyAction::Replace {
                    backspace_count,
                    insert_text,
                    cursor_move_left,
                } => {
                    let delete_from = cursor_pos.saturating_sub(backspace_count);
                    let start_byte = char_to_byte_idx(&screen, delete_from);
                    let end_byte = char_to_byte_idx(&screen, cursor_pos);
                    screen.replace_range(start_byte..end_byte, &insert_text);
                    let inserted_chars = insert_text.chars().count();
                    cursor_pos = delete_from + inserted_chars;
                    if cursor_move_left > 0 {
                        // Move left by `cursor_move_left` visual grapheme steps (skipping NFD combining marks
                        // `U+0300..=U+036F`, matching Windows `VK_LEFT` caret movement).
                        let chars: Vec<char> = screen.chars().collect();
                        let mut remaining_steps = cursor_move_left;
                        while remaining_steps > 0 && cursor_pos > 0 {
                            cursor_pos -= 1;
                            while cursor_pos > 0
                                && ('\u{0300}'..='\u{036F}').contains(&chars[cursor_pos])
                            {
                                cursor_pos -= 1;
                            }
                            remaining_steps -= 1;
                        }
                    }
                }
            }
        }

        screen
    }

    fn process_english_mode_char(
        &mut self,
        ch: char,
        snippet_ctx: &SnippetContext,
    ) -> ProcessResult {
        let track_snippets = self.config.snippets_enabled && self.config.snippets_in_english_mode;
        if !track_snippets {
            if self.config.auto_capitalize {
                if ch.is_ascii_alphabetic() {
                    let should_cap = self.expect_sentence_cap
                        && !self.preceded_by_intra_token_sep
                        && ch.is_ascii_lowercase();
                    self.pending_sentence_end = false;
                    self.expect_sentence_cap = false;
                    self.preceded_by_intra_token_sep = false;
                    if should_cap {
                        let upper = ch.to_ascii_uppercase();
                        return ProcessResult {
                            action: KeyAction::Replace {
                                backspace_count: 0,
                                insert_text: upper.to_string(),
                                cursor_move_left: 0,
                            },
                            word_surface: String::new(),
                            breakdown: None,
                            restored_to_english: false,
                            expanded_snippet: None,
                        };
                    }
                } else {
                    self.update_delimiter_flags_on_boundary(ch);
                    self.update_sentence_cap_on_boundary(ch);
                }
            }
            return ProcessResult {
                action: KeyAction::PassThrough,
                word_surface: String::new(),
                breakdown: None,
                restored_to_english: false,
                expanded_snippet: None,
            };
        }

        if self.raw_keys.len() >= MAX_WORD_LEN {
            self.clear_active_word();
            self.boundary_backup = None;
            if !ch.is_ascii_alphanumeric() {
                self.update_delimiter_flags_on_boundary(ch);
                self.update_sentence_cap_on_boundary(ch);
            }
            return ProcessResult {
                action: KeyAction::PassThrough,
                word_surface: String::new(),
                breakdown: None,
                restored_to_english: false,
                expanded_snippet: None,
            };
        }

        let mut candidate = self.current_raw_string();
        candidate.push(ch);
        let is_snippet_prefix = !self.preceded_by_intra_token_sep
            && !ch.is_whitespace()
            && self.snippets.has_enabled_trigger_prefix(&candidate);

        if ch.is_ascii_alphanumeric() || is_snippet_prefix {
            self.boundary_backup = None;
            self.pending_sentence_end = false;
            let pressed_ch = ch;
            let ch = if self.config.auto_capitalize
                && self.expect_sentence_cap
                && self.raw_keys.is_empty()
                && !self.preceded_by_intra_token_sep
                && ch.is_ascii_lowercase()
            {
                self.expect_sentence_cap = false;
                ch.to_ascii_uppercase()
            } else {
                if self.raw_keys.is_empty() {
                    self.expect_sentence_cap = false;
                }
                ch
            };
            let prev_displayed = self.displayed_encoded.clone();
            self.push_raw(ch, None);
            let s = self.current_raw_string();
            let action = diff_for_char_press(&prev_displayed, &s, pressed_ch);
            self.displayed_encoded = s.clone();
            ProcessResult {
                action,
                word_surface: s,
                breakdown: None,
                restored_to_english: false,
                expanded_snippet: None,
            }
        } else {
            self.literal_locked = true;
            self.handle_word_boundary(ch, snippet_ctx)
        }
    }

    fn update_sentence_cap_on_boundary(&mut self, boundary_ch: char) {
        if matches!(boundary_ch, '\n' | '\r') {
            self.pending_sentence_end = false;
            self.expect_sentence_cap = true;
        } else if matches!(boundary_ch, '.' | '!' | '?') {
            self.pending_sentence_end = true;
            self.expect_sentence_cap = false;
        } else if matches!(boundary_ch, ' ' | '\t') {
            if self.pending_sentence_end {
                self.expect_sentence_cap = true;
                self.pending_sentence_end = false;
            }
        } else if matches!(boundary_ch, '"' | '\'' | '(' | '[' | '{' | '“' | '‘' | '«') {
            // Opening quotes/parentheses at the start of a sentence preserve `expect_sentence_cap`
            // (e.g. `Hello. "world"` -> `Hello. "World"`).
            self.pending_sentence_end = false;
        } else {
            self.pending_sentence_end = false;
            self.expect_sentence_cap = false;
        }
    }

    fn update_delimiter_flags_on_boundary(&mut self, boundary_ch: char) {
        if matches!(boundary_ch, '.' | '/' | '\\' | '_' | '@') {
            self.preceded_by_intra_token_sep = true;
            if matches!(boundary_ch, '_' | '@') {
                self.code_token_locked = true;
            }
        } else if boundary_ch.is_whitespace()
            || matches!(
                boundary_ch,
                '(' | ')'
                    | '['
                    | ']'
                    | '{'
                    | '}'
                    | '"'
                    | '\''
                    | ','
                    | ';'
                    | ':'
                    | '!'
                    | '?'
                    | '='
                    | '-'
                    | '+'
                    | '<'
                    | '>'
                    | '*'
                    | '|'
            )
        {
            self.preceded_by_intra_token_sep = false;
            self.code_token_locked = false;
        }
    }

    fn handle_word_boundary(
        &mut self,
        boundary_ch: char,
        snippet_ctx: &SnippetContext,
    ) -> ProcessResult {
        let is_inline_recoverable_sep = !matches!(boundary_ch, '\n' | '\r' | '\t');

        if self.raw_keys.is_empty() {
            if boundary_ch.is_whitespace()
                || matches!(
                    boundary_ch,
                    '(' | ')'
                        | '['
                        | ']'
                        | '{'
                        | '}'
                        | '"'
                        | '\''
                        | ','
                        | ';'
                        | ':'
                        | '!'
                        | '?'
                        | '='
                        | '-'
                        | '+'
                        | '<'
                        | '>'
                        | '*'
                        | '|'
                )
            {
                self.preceded_by_intra_token_sep = false;
                self.code_token_locked = false;
            }
            self.update_sentence_cap_on_boundary(boundary_ch);
            if is_inline_recoverable_sep {
                if let Some(ref mut backup) = self.boundary_backup {
                    backup.trailing_boundary_chars += 1;
                }
            } else {
                self.boundary_backup = None;
            }
            return ProcessResult {
                action: KeyAction::PassThrough,
                word_surface: String::new(),
                breakdown: None,
                restored_to_english: false,
                expanded_snippet: None,
            };
        }

        let prev_displayed = self.displayed_encoded.clone();
        let mut final_word_utf8 = self.current_word_utf8();
        let raw_string = self.restored_raw_string();
        let raw_lower = raw_string.to_ascii_lowercase();
        let mut restored_to_english = false;
        let was_intra_token = self.preceded_by_intra_token_sep;
        let pre_boundary_code_locked = self.code_token_locked;
        let pre_boundary_pending_cap = self.pending_sentence_end;
        let pre_boundary_expect_cap = self.expect_sentence_cap;

        // 0. User-defined English exclusion whitelist (`rust`, `test`, `docs`, `SaaS`, ...)
        let in_user_en_whitelist = !self.config.user_english_whitelist.is_empty()
            && self
                .config
                .user_english_whitelist
                .iter()
                .any(|w| w.trim().eq_ignore_ascii_case(&raw_lower));
        let in_user_vn_whitelist = !self.config.user_vietnamese_words.is_empty()
            && self.config.user_vietnamese_words.iter().any(|w| {
                let wt = w.trim();
                wt.eq_ignore_ascii_case(&raw_lower)
                    || wt.to_lowercase() == final_word_utf8.to_lowercase()
            });

        if in_user_en_whitelist && final_word_utf8 != raw_string {
            final_word_utf8 = raw_string.clone();
            restored_to_english = true;
        } else if !self.literal_locked
            && !in_user_vn_whitelist
            && self.config.spellcheck_enabled
            && self.config.smart_english_restore
        {
            // 1. End-of-word complete Vietnamese syllable check
            let status = validate_complete_word(
                &self.letters,
                self.active_tone,
                &raw_lower,
                self.config.allow_foreign_consonants,
            );
            if !status.is_valid() {
                if final_word_utf8 != raw_string {
                    restored_to_english = true;
                }
                final_word_utf8 = raw_string.clone();
            }
        }

        // 2. Dynamic Snippet / Macro check on boundary (`Space`, `Enter`, `Tab`, punctuation, closing brackets/quotes)
        // Skip snippet expansion after intra-token separators (`.`, `/`, `\`, `_`, `@`) so domains/emails/identifiers
        // such as `shopee.vn`, `google.com.vn`, `info@company.vn`, `my_ko`, `a/vn` are NEVER corrupted!
        let mut expanded_snippet = None;
        let mut snippet_after_cursor_utf8: Option<String> = None;

        if self.config.snippets_enabled
            && !was_intra_token
            && !self.suppress_snippet_once
            && matches!(
                boundary_ch,
                ' ' | '\n'
                    | '\r'
                    | '\t'
                    | ','
                    | '.'
                    | ';'
                    | ':'
                    | '!'
                    | '?'
                    | ')'
                    | ']'
                    | '}'
                    | '"'
                    | '\''
            )
            && let Some((before, after_opt)) = self
                .snippets
                .expand_parts(&final_word_utf8, snippet_ctx)
                .or_else(|| {
                    if final_word_utf8 != raw_string {
                        self.snippets.expand_parts(&raw_string, snippet_ctx)
                    } else {
                        None
                    }
                })
        {
            if let Some(after) = after_opt {
                let mut full = String::with_capacity(before.len() + after.len());
                full.push_str(&before);
                full.push_str(&after);
                expanded_snippet = Some(full.clone());
                final_word_utf8 = full;
                snippet_after_cursor_utf8 = Some(after);
            } else {
                expanded_snippet = Some(before.clone());
                final_word_utf8 = before;
            }
        }

        let mut target_utf8 = final_word_utf8.clone();
        target_utf8.push(boundary_ch);
        let target_encoded = encode_utf8_to_charset(&target_utf8, self.config.charset);

        // Compute `cursor_move_left` in visual grapheme-cluster units (excluding `\r` only in `\r\n` pairs
        // and skipping NFD combining marks `U+0300..U+036F` so `Left Arrow` lands cleanly on `{{cursor}}`!).
        let cursor_move_left = if let Some(mut after_utf8) = snippet_after_cursor_utf8 {
            after_utf8.push(boundary_ch);
            let normalized = after_utf8.replace("\r\n", "\n");
            let after_encoded = encode_utf8_to_charset(&normalized, self.config.charset);
            after_encoded
                .chars()
                .filter(|&c| !('\u{0300}'..='\u{036F}').contains(&c))
                .count()
        } else {
            0
        };

        // Save 1-word recall snapshot OR 1-shot snippet Backspace undo snapshot
        if is_inline_recoverable_sep && expanded_snippet.is_none() {
            let saved_encoded = encode_utf8_to_charset(&final_word_utf8, self.config.charset);
            let saved_locked = self.literal_locked || restored_to_english;
            let saved_raw_keys: Vec<char> = if saved_locked && restored_to_english {
                raw_string.chars().collect()
            } else {
                self.raw_keys.clone()
            };
            let saved_raw_owners = if saved_raw_keys.len() == self.raw_owners.len() {
                self.raw_owners.clone()
            } else {
                vec![None; saved_raw_keys.len()]
            };
            self.boundary_backup = Some(BoundaryBackup {
                raw_keys: saved_raw_keys,
                raw_owners: saved_raw_owners,
                letters: self.letters.clone(),
                active_tone: if saved_locked {
                    Tone::Ngang
                } else {
                    self.active_tone
                },
                literal_locked: saved_locked,
                double_undo_min_len: self.double_undo_min_len,
                triple_o_escape_idx: if saved_locked {
                    None
                } else {
                    self.triple_o_escape_idx
                },
                displayed_encoded: saved_encoded,
                trailing_boundary_chars: 1,
                prev_preceded_by_intra_token_sep: was_intra_token,
                prev_code_token_locked: pre_boundary_code_locked,
                prev_pending_sentence_end: pre_boundary_pending_cap,
                prev_expect_sentence_cap: pre_boundary_expect_cap,
            });
            self.snippet_undo = None;
        } else if is_inline_recoverable_sep && expanded_snippet.is_some() && cursor_move_left == 0 {
            self.boundary_backup = None;
            self.snippet_undo = Some(SnippetUndoBackup {
                raw_keys: self.raw_keys.clone(),
                expanded_with_boundary_encoded: target_encoded.clone(),
                prev_preceded_by_intra_token_sep: was_intra_token,
                prev_code_token_locked: pre_boundary_code_locked,
                prev_pending_sentence_end: pre_boundary_pending_cap,
                prev_expect_sentence_cap: pre_boundary_expect_cap,
            });
        } else {
            self.boundary_backup = None;
            self.snippet_undo = None;
        }

        let action = if cursor_move_left > 0 {
            let (bs, ins) = minimal_replace(&prev_displayed, &target_encoded);
            KeyAction::Replace {
                backspace_count: bs,
                insert_text: ins,
                cursor_move_left,
            }
        } else {
            diff_for_char_press(&prev_displayed, &target_encoded, boundary_ch)
        };

        // Update intra-token separator & sentence-capitalization tracking for the next word
        self.update_delimiter_flags_on_boundary(boundary_ch);
        self.update_sentence_cap_on_boundary(boundary_ch);

        self.clear_active_word();

        ProcessResult {
            action,
            word_surface: String::new(),
            breakdown: None,
            restored_to_english,
            expanded_snippet,
        }
    }

    /// Attempts to apply a Vietnamese mark/tone intent to `self.letters`.
    fn lock_after_double_undo(&mut self, raw_ch: char) {
        let mut surface: String = self.letters.iter().map(|l| l.to_unicode()).collect();
        surface.push(raw_ch);
        self.raw_keys = surface.chars().collect();
        self.raw_owners = vec![None; self.raw_keys.len()];
        self.literal_locked = true;
        self.double_undo_min_len = Some(self.raw_keys.len());
    }

    /// Returns `true` if handled (including double-press undo!).
    fn apply_intent(&mut self, raw_ch: char, intent: KeyIntent) -> bool {
        // Clear bracket tracking unless this intent is also a bracket vowel
        if !matches!(intent, KeyIntent::BracketVowel { .. }) {
            self.last_bracket_char = None;
        }

        match intent {
            KeyIntent::Literal => false,

            KeyIntent::BracketVowel { base, uppercase } => {
                if self.last_bracket_char == Some(raw_ch) && !self.letters.is_empty() {
                    // Double `[[` or `]]` -> undo `ơ`/`ư` into single literal `[`/`]`
                    self.letters.pop();
                    self.lock_after_double_undo(raw_ch);
                    self.last_bracket_char = None;
                    return true;
                }
                let bv = if base == 'o' {
                    BaseVowel::O
                } else {
                    BaseVowel::U
                };
                self.letters.push(VnLetter::Vowel {
                    base: bv,
                    modifier: VowelMod::Horn,
                    tone: Tone::Ngang,
                    uppercase,
                    from_standalone_w: false,
                });
                self.set_last_raw_owner(Some(self.letters.len() - 1));
                self.harmonize_uo_horn_if_needed();
                self.last_bracket_char = Some(raw_ch);
                true
            }

            KeyIntent::Tone(tone) => {
                let spans = analyze_spans(&self.letters);
                if spans.vowel_start >= spans.vowel_end {
                    return false;
                }
                if !self.config.free_tone_marking && spans.vowel_end < self.letters.len() {
                    return false;
                }
                // In VIQR / Custom, sentence-ending `.` or `?` after an already-toned syllable is punctuation
                // UNLESS pressed consecutively right after the same tone key (`ba..` / `ba??` undo).
                // Prevents stripping Nặng/Hỏi on `"Vie^.t. "` -> `"Việt. "` and `"ho?i? "` -> `"hỏi? "`!
                if matches!(
                    self.config.input_method,
                    InputMethod::Viqr | InputMethod::Custom
                ) && matches!(raw_ch, '.' | '?')
                    && self.active_tone != Tone::Ngang
                {
                    let is_consecutive_same = self.raw_keys.len() >= 2
                        && self.raw_keys[self.raw_keys.len() - 2] == raw_ch;
                    if self.active_tone != tone || !is_consecutive_same {
                        return false;
                    }
                }
                // Double-press same tone (`ss`, `ff`, `rr`, `xx`, `jj`, `11`...) -> undo tone & lock literal!
                if self.active_tone == tone {
                    let has_prior_non_tone_transforms = self.letters.iter().any(|l| match *l {
                        VnLetter::Vowel {
                            from_standalone_w, ..
                        } => l.has_diacritic_modifier() || from_standalone_w,
                        VnLetter::Consonant { d_stroke, .. } => d_stroke,
                    }) || self.raw_keys.len()
                        > self.letters.len() + 2;

                    self.active_tone = Tone::Ngang;
                    for l in &mut self.letters {
                        l.set_tone(Tone::Ngang);
                    }
                    let raw_lower: String = self
                        .raw_keys
                        .iter()
                        .map(|c| c.to_ascii_lowercase())
                        .collect();
                    if self.config.spellcheck_enabled
                        && self.config.smart_english_restore
                        && (has_prior_non_tone_transforms
                            || is_common_double_tone_key_english_word(&raw_lower))
                    {
                        // Preserve original ASCII `raw_keys` untouched! Fixes `referred`, `harass`,
                        // `giraffe`, `tariff`, `morass`, `effect`, `effort`, `mirror`, `borrow`, `surround`, etc.!
                        self.literal_locked = true;
                        // Keep `min_len = len - 1` so `pass\b` stays literal `"pas"` (not `"pá"`),
                        // while `pass\b\b` unlocks Vietnamese at `"pa"`!
                        self.double_undo_min_len = Some(self.raw_keys.len().saturating_sub(1));
                    } else {
                        // Standard Telex escape (`t-a-s-s` -> `"tas"`): collapse doubled tone key into 1 literal char
                        self.lock_after_double_undo(raw_ch);
                    }
                    return true;
                }
                if self.config.spellcheck_enabled
                    && (!self.config.smart_english_restore || !raw_ch.is_ascii_alphabetic())
                    && !self.is_in_progress_valid(tone)
                {
                    return false;
                }
                self.active_tone = tone;
                true
            }

            KeyIntent::RemoveTone => {
                if self.active_tone == Tone::Ngang {
                    return false;
                }
                let spans = analyze_spans(&self.letters);
                if !self.config.free_tone_marking && spans.vowel_end < self.letters.len() {
                    return false;
                }
                self.active_tone = Tone::Ngang;
                for l in &mut self.letters {
                    l.set_tone(Tone::Ngang);
                }
                true
            }

            KeyIntent::StrokeD => {
                if self.letters.is_empty() {
                    return false;
                }
                let is_adjacent_dd = self.letters.len() == 1;
                if !is_adjacent_dd && !self.config.free_tone_marking {
                    return false;
                }

                if let VnLetter::Consonant {
                    base: 'd',
                    d_stroke,
                    uppercase,
                } = self.letters[0]
                {
                    if d_stroke {
                        // Already `đ`: undo `đ` -> `d` + literal key ONLY when adjacent (`ddd` / `d99`)
                        // or pressed twice consecutively (`dinhdd` -> `dinhd`, `da99` -> `da9`).
                        // Non-adjacent trailing `9` in VNI (`d9e629 ` -> `đề9 `) stays a boundary digit!
                        let is_consecutive_same_stroke = self.raw_keys.len() >= 2
                            && self.raw_keys[self.raw_keys.len() - 2].eq_ignore_ascii_case(&raw_ch);
                        if is_adjacent_dd || is_consecutive_same_stroke {
                            self.letters[0] = VnLetter::Consonant {
                                base: 'd',
                                d_stroke: false,
                                uppercase,
                            };
                            self.lock_after_double_undo(raw_ch);
                            return true;
                        }
                        return false;
                    }

                    // Non-adjacent `d` (`d...d`): protect common English `d...d` words when spellcheck + smart restore active
                    if !is_adjacent_dd
                        && self.config.spellcheck_enabled
                        && self.config.smart_english_restore
                    {
                        let raw_lower: String = self
                            .raw_keys
                            .iter()
                            .map(|c| c.to_ascii_lowercase())
                            .collect();
                        if is_common_english_d_word(&raw_lower) {
                            return false;
                        }
                        // Also require at least one vowel for delayed `d`
                        if !self.letters.iter().any(|l| l.is_vowel()) {
                            return false;
                        }
                    }

                    self.letters[0] = VnLetter::Consonant {
                        base: 'd',
                        d_stroke: true,
                        uppercase,
                    };
                    self.set_last_raw_owner(Some(0));
                    return true;
                }
                false
            }

            KeyIntent::Circumflex {
                a: allow_a,
                e: allow_e,
                o: allow_o,
            } => {
                let spans = analyze_spans(&self.letters);
                if spans.vowel_start >= spans.vowel_end {
                    return false;
                }
                // Check if non-adjacent when free_tone_marking is disabled
                if !self.config.free_tone_marking {
                    let Some(last) = self.letters.last() else {
                        return false;
                    };
                    if !last.is_vowel() {
                        return false;
                    }
                }

                // Find matching vowel in active vowel cluster (search right-to-left so `u-o-o` hits `o` and `i-e-e` hits `e`)
                let mut target_idx = None;
                for idx in (spans.vowel_start..spans.vowel_end).rev() {
                    if let VnLetter::Vowel { base, .. } = self.letters[idx] {
                        let matches_base = match base {
                            BaseVowel::A => allow_a,
                            BaseVowel::E => allow_e,
                            BaseVowel::O => allow_o,
                            _ => false,
                        };
                        if matches_base {
                            target_idx = Some(idx);
                            break;
                        }
                    }
                }

                let Some(idx) = target_idx else {
                    return false;
                };

                if let VnLetter::Vowel {
                    base,
                    modifier,
                    tone,
                    uppercase,
                    from_standalone_w,
                } = self.letters[idx]
                {
                    if modifier == VowelMod::Circumflex {
                        // Double circumflex (`aaa` -> `aa`, `ooo` -> `oo` as in `xoong`, `eee` -> `ee`)
                        self.letters[idx] = VnLetter::Vowel {
                            base,
                            modifier: VowelMod::None,
                            tone,
                            uppercase,
                            from_standalone_w,
                        };
                        // Special case for Telex `ooo` (`xoong`, `boong`, `too`, `room`): append second `o` into
                        // `letters` WITHOUT locking Vietnamese, ONLY when toneless (`active_tone == Ngang`) so
                        // `b-o-s-o-o` falls through to prior-transform restore!
                        if allow_o
                            && !allow_a
                            && !allow_e
                            && self.active_tone == Tone::Ngang
                            && raw_ch.eq_ignore_ascii_case(&'o')
                            && idx + 1 == self.letters.len()
                        {
                            let new_o_idx = self.letters.len();
                            // Reassign the 2nd `'o'`'s owner to `new_o_idx` (instead of dropping it from `raw_keys`)
                            // so BOTH `xooo\b` -> `xo` (`xok`) AND `coooo` -> `coooo` work accurately!
                            let last_pos = self.raw_owners.len().saturating_sub(1);
                            if let Some(prev_o_pos) = self.raw_owners[..last_pos]
                                .iter()
                                .rposition(|&owner| owner == Some(idx))
                                && self.raw_owners[..last_pos]
                                    .iter()
                                    .filter(|&&o| o == Some(idx))
                                    .count()
                                    > 1
                            {
                                self.raw_owners[prev_o_pos] = Some(new_o_idx);
                            }
                            self.letters.push(VnLetter::Vowel {
                                base: BaseVowel::O,
                                modifier: VowelMod::None,
                                tone: Tone::Ngang,
                                uppercase: raw_ch.is_ascii_uppercase(),
                                from_standalone_w: false,
                            });
                            self.set_last_raw_owner(Some(new_o_idx));
                            self.triple_o_escape_idx = Some(last_pos);
                            return true;
                        }
                        // If another prior transform (e.g. tone `'s'` in `reseed` / `beseech`) was already applied,
                        // restore original ASCII `raw_keys` instead of baking `é` and losing `'s'`!
                        if self.config.spellcheck_enabled
                            && self.config.smart_english_restore
                            && raw_ch.is_ascii_alphabetic()
                            && (self.active_tone != Tone::Ngang
                                || self.raw_keys.len() > self.letters.len() + 2)
                        {
                            self.active_tone = Tone::Ngang;
                            for l in &mut self.letters {
                                l.set_tone(Tone::Ngang);
                            }
                            self.literal_locked = true;
                            self.double_undo_min_len = Some(self.raw_keys.len().saturating_sub(1));
                            return true;
                        }
                        self.lock_after_double_undo(raw_ch);
                        return true;
                    }

                    // If a 4th `'o'` arrives right after triple-`o` (`coooo`), preserve all 4 `'o'`s!
                    if base == BaseVowel::O && self.triple_o_escape_idx.is_some() {
                        self.triple_o_escape_idx = None;
                    }

                    // Support switching `ươ` -> `uô` when applying circumflex to `ơ` (`c-u-o-w-o-n` -> `cuôn`)!
                    let prev_u_horn = if base == BaseVowel::O
                        && idx > spans.vowel_start
                        && matches!(
                            self.letters[idx - 1],
                            VnLetter::Vowel {
                                base: BaseVowel::U,
                                modifier: VowelMod::Horn,
                                ..
                            }
                        ) {
                        Some(self.letters[idx - 1])
                    } else {
                        None
                    };
                    if let Some(_) = prev_u_horn
                        && let VnLetter::Vowel { modifier: m, .. } = &mut self.letters[idx - 1]
                    {
                        *m = VowelMod::None;
                    }

                    // Ensure circumflex produces a valid vowel combination (prevents invalid circumflexes like `oâ`)
                    self.letters[idx] = VnLetter::Vowel {
                        base,
                        modifier: VowelMod::Circumflex,
                        tone,
                        uppercase,
                        from_standalone_w,
                    };
                    if self.config.spellcheck_enabled
                        && !self.is_in_progress_valid(self.active_tone)
                    {
                        self.letters[idx] = VnLetter::Vowel {
                            base,
                            modifier,
                            tone,
                            uppercase,
                            from_standalone_w,
                        };
                        if let Some(prev_u) = prev_u_horn {
                            self.letters[idx - 1] = prev_u;
                        }
                        return false;
                    }
                    self.set_last_raw_owner(Some(idx));
                    return true;
                }
                false
            }

            KeyIntent::BreveA => {
                let spans = analyze_spans(&self.letters);
                if !self.config.free_tone_marking && spans.vowel_end < self.letters.len() {
                    return false;
                }
                for idx in (spans.vowel_start..spans.vowel_end).rev() {
                    if let VnLetter::Vowel {
                        base: BaseVowel::A,
                        modifier,
                        ..
                    } = self.letters[idx]
                    {
                        if modifier == VowelMod::Breve {
                            if let VnLetter::Vowel { modifier: m, .. } = &mut self.letters[idx] {
                                *m = VowelMod::None;
                            }
                            self.lock_after_double_undo(raw_ch);
                            return true;
                        }
                        let prev_letter = self.letters[idx];
                        if let VnLetter::Vowel { modifier: m, .. } = &mut self.letters[idx] {
                            *m = VowelMod::Breve;
                        }
                        if self.config.spellcheck_enabled
                            && (!self.config.smart_english_restore || !raw_ch.is_ascii_alphabetic())
                            && !self.is_in_progress_valid(self.active_tone)
                        {
                            self.letters[idx] = prev_letter;
                            return false;
                        }
                        self.set_last_raw_owner(Some(idx));
                        return true;
                    }
                }
                false
            }

            KeyIntent::HornOU => self.apply_horn_ou(raw_ch),

            KeyIntent::TelexW {
                allow_standalone_u_horn,
            } => self.apply_telex_w(raw_ch, allow_standalone_u_horn),
        }
    }

    fn apply_horn_ou(&mut self, raw_ch: char) -> bool {
        let spans = analyze_spans(&self.letters);
        let v_len = spans.vowel_end.saturating_sub(spans.vowel_start);
        if v_len == 0 {
            return false;
        }
        if !self.config.free_tone_marking && spans.vowel_end < self.letters.len() {
            return false;
        }

        // Check `uo` / `ưo` / `uơ` / `ươ` pair first
        if v_len >= 2 {
            let i0 = spans.vowel_start;
            let i1 = spans.vowel_start + 1;
            if let (
                VnLetter::Vowel {
                    base: BaseVowel::U,
                    modifier: m0,
                    uppercase: u0,
                    from_standalone_w: w0,
                    ..
                },
                VnLetter::Vowel {
                    base: BaseVowel::O,
                    modifier: m1,
                    ..
                },
            ) = (self.letters[i0], self.letters[i1])
            {
                let has_after = spans.vowel_end > i1 + 1 || spans.vowel_end < self.letters.len();
                let init: String = self.letters[..spans.initial_end]
                    .iter()
                    .map(|l| l.toneless_lower_char())
                    .collect();
                let prefer_u_unmodified = !has_after && matches!(init.as_str(), "h" | "th" | "kh");

                if (m0 == VowelMod::Horn && m1 == VowelMod::Horn)
                    || (prefer_u_unmodified && m0 == VowelMod::None && m1 == VowelMod::Horn)
                {
                    if let VnLetter::Vowel { modifier, .. } = &mut self.letters[i1] {
                        *modifier = VowelMod::None;
                    }
                    if w0 {
                        // Standalone `w` (`woww` -> `wow`, `giwoww` -> `giwow`): restore `ư` back to `w`/`W`!
                        self.lock_standalone_w_undo(i0, u0, raw_ch);
                        return true;
                    }
                    // Undo horn back to `uo` + literal key
                    if let VnLetter::Vowel { modifier, .. } = &mut self.letters[i0] {
                        *modifier = VowelMod::None;
                    }
                    self.lock_after_double_undo(raw_ch);
                    return true;
                }

                let prev0 = self.letters[i0];
                let prev1 = self.letters[i1];
                if prefer_u_unmodified && m0 == VowelMod::None {
                    if let VnLetter::Vowel { modifier, .. } = &mut self.letters[i1] {
                        *modifier = VowelMod::Horn;
                    }
                } else {
                    if let VnLetter::Vowel { modifier, .. } = &mut self.letters[i0] {
                        *modifier = VowelMod::Horn;
                    }
                    if let VnLetter::Vowel { modifier, .. } = &mut self.letters[i1] {
                        *modifier = VowelMod::Horn;
                    }
                }
                if self.config.spellcheck_enabled
                    && (!self.config.smart_english_restore || !raw_ch.is_ascii_alphabetic())
                    && !self.is_in_progress_valid(self.active_tone)
                {
                    self.letters[i0] = prev0;
                    self.letters[i1] = prev1;
                    return false;
                }
                self.set_last_raw_owner(Some(i1));
                return true;
            }

            // Check `uu` -> `ưu` (`lưu`, `cứu`, `hữu`, `mưu`, `bưu`, `sưu`, `tựu`)
            if let (
                VnLetter::Vowel {
                    base: BaseVowel::U,
                    modifier: m0,
                    uppercase: u0,
                    from_standalone_w: w0,
                    ..
                },
                VnLetter::Vowel {
                    base: BaseVowel::U,
                    modifier: VowelMod::None,
                    ..
                },
            ) = (self.letters[i0], self.letters[i1])
            {
                if m0 == VowelMod::Horn {
                    if w0 {
                        self.lock_standalone_w_undo(i0, u0, raw_ch);
                        return true;
                    }
                    if let VnLetter::Vowel { modifier, .. } = &mut self.letters[i0] {
                        *modifier = VowelMod::None;
                    }
                    self.lock_after_double_undo(raw_ch);
                    return true;
                }
                let prev0 = self.letters[i0];
                if let VnLetter::Vowel { modifier, .. } = &mut self.letters[i0] {
                    *modifier = VowelMod::Horn;
                }
                if self.config.spellcheck_enabled
                    && (!self.config.smart_english_restore || !raw_ch.is_ascii_alphabetic())
                    && !self.is_in_progress_valid(self.active_tone)
                {
                    self.letters[i0] = prev0;
                    return false;
                }
                self.set_last_raw_owner(Some(i0));
                return true;
            }
        }

        // Single `o` or `u` target (right-to-left, except in `ua` -> `ưa` where `u` is index 0)
        for idx in (spans.vowel_start..spans.vowel_end).rev() {
            if let VnLetter::Vowel { base, modifier, .. } = self.letters[idx]
                && matches!(base, BaseVowel::O | BaseVowel::U)
            {
                if modifier == VowelMod::Horn {
                    if let VnLetter::Vowel { modifier: m, .. } = &mut self.letters[idx] {
                        *m = VowelMod::None;
                    }
                    self.lock_after_double_undo(raw_ch);
                    return true;
                }
                let prev_letter = self.letters[idx];
                if let VnLetter::Vowel { modifier: m, .. } = &mut self.letters[idx] {
                    *m = VowelMod::Horn;
                }
                if self.config.spellcheck_enabled
                    && (!self.config.smart_english_restore || !raw_ch.is_ascii_alphabetic())
                    && !self.is_in_progress_valid(self.active_tone)
                {
                    self.letters[idx] = prev_letter;
                    return false;
                }
                self.set_last_raw_owner(Some(idx));
                return true;
            }
        }

        false
    }

    fn apply_telex_w(&mut self, raw_ch: char, allow_standalone_u_horn: bool) -> bool {
        let spans = analyze_spans(&self.letters);
        let v_len = spans.vowel_end.saturating_sub(spans.vowel_start);

        // 1. No active vowels yet: produce standalone `ư` when enabled in Telex
        if v_len == 0 {
            if !allow_standalone_u_horn {
                return false;
            }
            self.letters.push(VnLetter::Vowel {
                base: BaseVowel::U,
                modifier: VowelMod::Horn,
                tone: Tone::Ngang,
                uppercase: raw_ch.is_ascii_uppercase(),
                from_standalone_w: true,
            });
            self.set_last_raw_owner(Some(self.letters.len() - 1));
            return true;
        }

        // Special case: `gi` + `w` -> `letters` is `[g, i]`, `v_start = 1` (`i`).
        // In Telex, typing `g-i-w-x` = `giữ`, `g-i-w-a-x` = `giữa`, `g-i-w-w` = `giw`!
        if self.letters.len() == 2
            && allow_standalone_u_horn
            && matches!(
                self.letters[0],
                VnLetter::Consonant {
                    base: 'g',
                    d_stroke: false,
                    ..
                }
            )
            && matches!(
                self.letters[1],
                VnLetter::Vowel {
                    base: BaseVowel::I,
                    modifier: VowelMod::None,
                    ..
                }
            )
        {
            self.letters.push(VnLetter::Vowel {
                base: BaseVowel::U,
                modifier: VowelMod::Horn,
                tone: Tone::Ngang,
                uppercase: raw_ch.is_ascii_uppercase(),
                from_standalone_w: true,
            });
            self.set_last_raw_owner(Some(self.letters.len() - 1));
            return true;
        }

        if !self.config.free_tone_marking && spans.vowel_end < self.letters.len() {
            return false;
        }

        // 2. Check `uo` / `ưo` / `uơ` / `ươ` first
        if v_len >= 2 {
            let i0 = spans.vowel_start;
            let i1 = spans.vowel_start + 1;
            if matches!(
                (self.letters[i0], self.letters[i1]),
                (
                    VnLetter::Vowel {
                        base: BaseVowel::U,
                        ..
                    },
                    VnLetter::Vowel {
                        base: BaseVowel::O,
                        ..
                    }
                )
            ) {
                return self.apply_horn_ou(raw_ch);
            }

            // Check `oa` -> `oă` (`hoặc`, `ngoằn`, `xoắn`)
            if let (
                VnLetter::Vowel {
                    base: BaseVowel::O,
                    modifier: VowelMod::None,
                    ..
                },
                VnLetter::Vowel {
                    base: BaseVowel::A,
                    modifier,
                    ..
                },
            ) = (self.letters[i0], self.letters[i1])
            {
                if modifier == VowelMod::Breve {
                    if let VnLetter::Vowel { modifier: m, .. } = &mut self.letters[i1] {
                        *m = VowelMod::None;
                    }
                    self.lock_after_double_undo(raw_ch);
                    return true;
                }
                let prev1 = self.letters[i1];
                if let VnLetter::Vowel { modifier: m, .. } = &mut self.letters[i1] {
                    *m = VowelMod::Breve;
                }
                if self.config.spellcheck_enabled
                    && !self.config.smart_english_restore
                    && !self.is_in_progress_valid(self.active_tone)
                {
                    self.letters[i1] = prev1;
                    return false;
                }
                self.set_last_raw_owner(Some(i1));
                return true;
            }

            // Check `uu` -> `ưu` (`lưu`, `cứu`, `hữu`, `mưu`, `bưu`, `sưu`, `tựu`)
            if let (
                VnLetter::Vowel {
                    base: BaseVowel::U,
                    modifier: m0,
                    uppercase: u0,
                    from_standalone_w: w0,
                    ..
                },
                VnLetter::Vowel {
                    base: BaseVowel::U,
                    modifier: VowelMod::None,
                    ..
                },
            ) = (self.letters[i0], self.letters[i1])
            {
                if m0 == VowelMod::Horn {
                    if w0 {
                        // Standalone `w` (`wuw` -> `wuw`, `cwuw` -> `cwuw`): restore `ư` to `w`/`W`!
                        self.lock_standalone_w_undo(i0, u0, raw_ch);
                        return true;
                    }
                    if let VnLetter::Vowel { modifier, .. } = &mut self.letters[i0] {
                        *modifier = VowelMod::None;
                    }
                    self.lock_after_double_undo(raw_ch);
                    return true;
                }
                let prev0 = self.letters[i0];
                if let VnLetter::Vowel { modifier, .. } = &mut self.letters[i0] {
                    *modifier = VowelMod::Horn;
                }
                if self.config.spellcheck_enabled
                    && !self.config.smart_english_restore
                    && !self.is_in_progress_valid(self.active_tone)
                {
                    self.letters[i0] = prev0;
                    return false;
                }
                self.set_last_raw_owner(Some(i0));
                return true;
            }

            // Check `ua` (initial != `qu`) -> `ưa` (`m-u-a-w` -> `mưa`, `c-u-a-w-r` -> `cửa`),
            // and `ưa` + `w` -> undo back to `uaw` (or `waw` / `giwaw` if `ư` came from standalone `w`)
            if let (
                VnLetter::Vowel {
                    base: BaseVowel::U,
                    modifier: m0,
                    uppercase: u0,
                    from_standalone_w: w0,
                    ..
                },
                VnLetter::Vowel {
                    base: BaseVowel::A,
                    modifier: VowelMod::None,
                    ..
                },
            ) = (self.letters[i0], self.letters[i1])
            {
                if m0 == VowelMod::Horn {
                    if w0 {
                        self.lock_standalone_w_undo(i0, u0, raw_ch);
                        return true;
                    }
                    if let VnLetter::Vowel { modifier: m, .. } = &mut self.letters[i0] {
                        *m = VowelMod::None;
                    }
                    self.lock_after_double_undo(raw_ch);
                    return true;
                }
                let prev0 = self.letters[i0];
                if let VnLetter::Vowel { modifier: m, .. } = &mut self.letters[i0] {
                    *m = VowelMod::Horn;
                }
                if self.config.spellcheck_enabled
                    && !self.config.smart_english_restore
                    && !self.is_in_progress_valid(self.active_tone)
                {
                    self.letters[i0] = prev0;
                    return false;
                }
                self.set_last_raw_owner(Some(i0));
                return true;
            }
        }

        // 3. Single vowel target (`a -> ă`, `o -> ơ`, `u -> ư`)
        for idx in (spans.vowel_start..spans.vowel_end).rev() {
            if let VnLetter::Vowel {
                base,
                modifier,
                tone,
                uppercase,
                from_standalone_w,
            } = self.letters[idx]
            {
                match base {
                    BaseVowel::A => {
                        if modifier == VowelMod::Breve {
                            self.letters[idx] = VnLetter::Vowel {
                                base,
                                modifier: VowelMod::None,
                                tone,
                                uppercase,
                                from_standalone_w,
                            };
                            self.lock_after_double_undo(raw_ch);
                            return true;
                        }
                        let prev_letter = self.letters[idx];
                        self.letters[idx] = VnLetter::Vowel {
                            base,
                            modifier: VowelMod::Breve,
                            tone,
                            uppercase,
                            from_standalone_w,
                        };
                        if self.config.spellcheck_enabled
                            && (!self.config.smart_english_restore || !raw_ch.is_ascii_alphabetic())
                            && !self.is_in_progress_valid(self.active_tone)
                        {
                            self.letters[idx] = prev_letter;
                            return false;
                        }
                        self.set_last_raw_owner(Some(idx));
                        return true;
                    }
                    BaseVowel::O | BaseVowel::U => {
                        if modifier == VowelMod::Horn {
                            if from_standalone_w {
                                if idx + 1 == self.letters.len() {
                                    // `w` + `w` (`ww`, `Ww`, `wW`, `tww`, `giww`) -> single literal `w`/`W` preserving first char's case!
                                    self.letters.pop();
                                    let literal_w = if uppercase {
                                        raw_ch.to_ascii_uppercase()
                                    } else {
                                        raw_ch.to_ascii_lowercase()
                                    };
                                    self.lock_after_double_undo(literal_w);
                                    return true;
                                }
                                // Non-adjacent standalone `w` undo (`wiw`, `twnw`): restore `ư` to `'w'`/`'W'` + trailing `raw_ch`
                                self.lock_standalone_w_undo(idx, uppercase, raw_ch);
                                return true;
                            }
                            // If this `ơ`/`ư` came from a Telex bracket (`[`/`]`/`{`/`}`), pressing `w` should
                            // restore the literal bracket + `w` (`[w` -> `[w`, not `ow`)!
                            if let Some(bracket_raw) =
                                self.raw_keys.iter().zip(self.raw_owners.iter()).find_map(
                                    |(&k, &o)| {
                                        (o == Some(idx) && matches!(k, '[' | ']' | '{' | '}'))
                                            .then_some(k)
                                    },
                                )
                            {
                                let mut surface = String::with_capacity(self.letters.len() + 2);
                                for (i, letter) in self.letters.iter().enumerate() {
                                    if i == idx {
                                        surface.push(bracket_raw);
                                    } else {
                                        surface.push(letter.to_unicode());
                                    }
                                }
                                surface.push(raw_ch);
                                self.raw_keys = surface.chars().collect();
                                self.raw_owners = vec![None; self.raw_keys.len()];
                                self.literal_locked = true;
                                self.double_undo_min_len = Some(self.raw_keys.len());
                                return true;
                            }
                            self.letters[idx] = VnLetter::Vowel {
                                base,
                                modifier: VowelMod::None,
                                tone,
                                uppercase,
                                from_standalone_w,
                            };
                            self.lock_after_double_undo(raw_ch);
                            return true;
                        }
                        let prev_letter = self.letters[idx];
                        self.letters[idx] = VnLetter::Vowel {
                            base,
                            modifier: VowelMod::Horn,
                            tone,
                            uppercase,
                            from_standalone_w,
                        };
                        if self.config.spellcheck_enabled
                            && (!self.config.smart_english_restore || !raw_ch.is_ascii_alphabetic())
                            && !self.is_in_progress_valid(self.active_tone)
                        {
                            self.letters[idx] = prev_letter;
                            return false;
                        }
                        self.set_last_raw_owner(Some(idx));
                        return true;
                    }
                    _ => {}
                }
            }
        }

        false
    }

    fn try_append_shorthand_or_letter(&mut self, ch: char) -> bool {
        let Some(mut letter) = VnLetter::from_unicode(ch) else {
            return false;
        };
        if letter.tone() != Tone::Ngang {
            self.active_tone = letter.tone();
            letter.set_tone(Tone::Ngang);
        }

        let lower = ch.to_ascii_lowercase();
        let upper = ch.is_ascii_uppercase();

        // 1. Quick Start Consonants (`cc=ch, gg=gi, kk=kh, nn=ng, qq=qu, pp=ph, tt=th`)
        if self.config.quick_start_consonants
            && self.letters.len() == 1
            && let VnLetter::Consonant {
                base: first_base,
                d_stroke: false,
                ..
            } = self.letters[0]
            && first_base == lower
        {
            let second = match lower {
                'c' | 'k' | 'p' | 't' => Some(VnLetter::Consonant {
                    base: 'h',
                    d_stroke: false,
                    uppercase: upper,
                }),
                'n' => Some(VnLetter::Consonant {
                    base: 'g',
                    d_stroke: false,
                    uppercase: upper,
                }),
                'g' => Some(VnLetter::Vowel {
                    base: BaseVowel::I,
                    modifier: VowelMod::None,
                    tone: Tone::Ngang,
                    uppercase: upper,
                    from_standalone_w: false,
                }),
                'q' => Some(VnLetter::Vowel {
                    base: BaseVowel::U,
                    modifier: VowelMod::None,
                    tone: Tone::Ngang,
                    uppercase: upper,
                    from_standalone_w: false,
                }),
                _ => None,
            };
            if let Some(sec) = second {
                self.letters.push(sec);
                self.set_last_raw_owner(Some(self.letters.len() - 1));
                return true;
            }
        }

        // 2. Quick End Consonants (`g=ng, h=nh, k=ch`) when after a vowel
        if self.config.quick_end_consonants
            && let Some(&last) = self.letters.last()
            && last.is_vowel()
            && matches!(lower, 'g' | 'h' | 'k')
        {
            let pair = match lower {
                'g' => ('n', 'g'),
                'h' => ('n', 'h'),
                'k' => ('c', 'h'),
                _ => unreachable!(),
            };
            self.letters.push(VnLetter::Consonant {
                base: pair.0,
                d_stroke: false,
                uppercase: upper,
            });
            self.letters.push(VnLetter::Consonant {
                base: pair.1,
                d_stroke: false,
                uppercase: upper,
            });
            self.set_last_raw_owner(Some(self.letters.len() - 1));
            self.harmonize_uo_horn_if_needed();
            return true;
        }

        self.letters.push(letter);
        self.set_last_raw_owner(Some(self.letters.len() - 1));
        self.harmonize_uo_horn_if_needed();
        true
    }

    /// Harmonizes `[ư, o]` or `[u, ơ]` into `[ư, ơ]` (`ươ`) as soon as a coda consonant or closing
    /// semi-vowel (`i`, `u`) follows! (Preserves open `huơ`, `thuở`, `quơ` while making `duwocj -> được`,
    /// `huowng -> hương`, `huowu -> hươu`, `thuowng -> thương` automatic!).
    fn harmonize_uo_horn_if_needed(&mut self) {
        let spans = analyze_spans(&self.letters);
        let v_len = spans.vowel_end.saturating_sub(spans.vowel_start);
        if v_len < 2 {
            return;
        }

        let i0 = spans.vowel_start;
        let i1 = spans.vowel_start + 1;
        let has_follower = v_len > 2 || spans.vowel_end < self.letters.len();
        if !has_follower {
            return;
        }

        if let (
            VnLetter::Vowel {
                base: BaseVowel::U,
                modifier: m0,
                ..
            },
            VnLetter::Vowel {
                base: BaseVowel::O,
                modifier: m1,
                ..
            },
        ) = (self.letters[i0], self.letters[i1])
            && ((m0 == VowelMod::Horn && m1 == VowelMod::None)
                || (m0 == VowelMod::None && m1 == VowelMod::Horn))
        {
            if let VnLetter::Vowel { modifier, .. } = &mut self.letters[i0] {
                *modifier = VowelMod::Horn;
            }
            if let VnLetter::Vowel { modifier, .. } = &mut self.letters[i1] {
                *modifier = VowelMod::Horn;
            }
        }
    }
    /// Inverse of `harmonize_uo_horn_if_needed`: when Backspace strips the coda off `thưởng`/`hương`/`khuởng`
    /// leaving an open 2-vowel `ươ` after `h`/`th`/`kh`, revert `ư` back to `u` (`uơ` -> `thuở`, `huơ`)
    /// so Space keeps the valid open syllable!
    fn unharmonize_uo_horn_if_open(&mut self) {
        let spans = analyze_spans(&self.letters);
        let v_len = spans.vowel_end.saturating_sub(spans.vowel_start);
        if v_len != 2 || spans.vowel_end != self.letters.len() {
            return;
        }
        let init: String = self.letters[..spans.initial_end]
            .iter()
            .map(|l| l.toneless_lower_char())
            .collect();
        if !matches!(init.as_str(), "h" | "th" | "kh") {
            return;
        }
        let i0 = spans.vowel_start;
        let i1 = spans.vowel_start + 1;
        if let (
            VnLetter::Vowel {
                base: BaseVowel::U,
                modifier: VowelMod::Horn,
                from_standalone_w: false,
                ..
            },
            VnLetter::Vowel {
                base: BaseVowel::O,
                modifier: VowelMod::Horn,
                ..
            },
        ) = (self.letters[i0], self.letters[i1])
            && let VnLetter::Vowel { modifier, .. } = &mut self.letters[i0]
        {
            *modifier = VowelMod::None;
        }
    }

    /// Restores a standalone-`w` `ư` at `w_idx` back to literal `'w'`/`'W'`, appends `raw_ch`,
    /// and locks literal mode (`waw` -> `"waw"`, `giwaw` -> `"giwaw"`, `wiw` -> `"wiw"`).
    fn lock_standalone_w_undo(&mut self, w_idx: usize, w_upper: bool, raw_ch: char) {
        let mut surface = String::with_capacity(self.letters.len() + 2);
        for (i, letter) in self.letters.iter().enumerate() {
            if i == w_idx {
                surface.push(if w_upper { 'W' } else { 'w' });
            } else {
                surface.push(letter.to_unicode());
            }
        }
        surface.push(raw_ch);
        self.raw_keys = surface.chars().collect();
        self.raw_owners = vec![None; self.raw_keys.len()];
        self.literal_locked = true;
        self.double_undo_min_len = Some(self.raw_keys.len());
    }
}

fn is_common_double_tone_key_english_word(raw_lower: &str) -> bool {
    matches!(
        raw_lower,
        // `-ss` stems (note: `"tass"` / `"gass"` intentionally omitted so Telex double-key escape `tass -> tas` works)
        "pass"
            | "mass"
            | "bass"
            | "lass"
            | "boss"
            | "loss"
            | "toss"
            | "moss"
            | "less"
            | "mess"
            | "miss"
            | "kiss"
            | "hiss"
            | "ass"
            | "ess"
            | "iss"
            | "sess"
            | "vess"
            | "dess"
            | "hass"
            | "cass"
            | "chass"
            | "guess"
            | "poss"
            | "doss"
            | "foss"
            | "goss"
            | "ross"
            | "fess"
            | "buss"
            | "cuss"
            | "fuss"
            | "muss"
            | "puss"
            | "russ"
            | "tuss"
            | "wuss"
            | "chess"
            | "pess"
            | "tess"
            | "ness"
            | "ress"
            | "yess"
            | "truss"
            // `-ff` stems
            | "off"
            | "eff"
            | "aff"
            | "suff"
            | "traff"
            | "coff"
            | "buff"
            | "cuff"
            | "puff"
            | "diff"
            | "tiff"
            | "muff"
            | "ruff"
            | "huff"
            | "baff"
            | "raff"
            | "daff"
            | "gaff"
            | "chaff"
            | "riff"
            // `-rr` stems
            | "err"
            | "arr"
            | "irr"
            | "curr"
            | "purr"
            | "sorr"
            | "worr"
            | "warr"
            | "carr"
            | "marr"
            | "barr"
            | "harr"
            | "narr"
            | "terr"
            | "ferr"
            | "merr"
            | "berr"
            | "herr"
            | "perr"
            | "verr"
            | "horr"
            | "torr"
            | "corr"
            | "porr"
            | "burr"
            | "furr"
            | "hurr"
            | "mirr"
            | "borr"
            | "surr"
            | "quarr"
            | "cherr"
            | "parr"
            | "larr"
            | "morr"
            | "lorr"
            | "turr"
            | "sierr"
            | "garr"
            | "guerr"
    )
}

fn is_common_english_d_word(raw_lower: &str) -> bool {
    matches!(
        raw_lower,
        "dad" | "did" | "dud" | "dod" | "dead" | "deed" | "died" | "dyed"
    )
}

/// Computes `(backspace_count, insert_text)` using Longest Common Prefix (in Unicode scalar values).
fn minimal_replace(old_displayed: &str, new_displayed: &str) -> (usize, String) {
    let old_chars: Vec<char> = old_displayed.chars().collect();
    let new_chars: Vec<char> = new_displayed.chars().collect();
    let mut lcp = 0usize;
    let min_len = old_chars.len().min(new_chars.len());
    while lcp < min_len && old_chars[lcp] == new_chars[lcp] {
        lcp += 1;
    }
    let backspace_count = old_chars.len() - lcp;
    let insert_text: String = new_chars[lcp..].iter().collect();
    (backspace_count, insert_text)
}

fn diff_for_char_press(old_displayed: &str, new_displayed: &str, pressed_ch: char) -> KeyAction {
    let (bs, ins) = minimal_replace(old_displayed, new_displayed);
    if bs == 0 && ins.len() == pressed_ch.len_utf8() && ins.starts_with(pressed_ch) {
        KeyAction::PassThrough
    } else {
        KeyAction::Replace {
            backspace_count: bs,
            insert_text: ins,
            cursor_move_left: 0,
        }
    }
}

fn diff_for_backspace(old_displayed: &str, new_displayed: &str) -> KeyAction {
    let old_chars: Vec<char> = old_displayed.chars().collect();
    let new_chars: Vec<char> = new_displayed.chars().collect();
    if old_chars.len() == new_chars.len() + 1 && old_chars[..new_chars.len()] == new_chars[..] {
        KeyAction::PassThrough
    } else {
        let (bs, ins) = minimal_replace(old_displayed, new_displayed);
        KeyAction::Replace {
            backspace_count: bs,
            insert_text: ins,
            cursor_move_left: 0,
        }
    }
}

fn char_to_byte_idx(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(s.len())
}
