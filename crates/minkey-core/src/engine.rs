use serde::{Deserialize, Serialize};

use crate::chars::{BaseVowel, Tone, VnLetter, VowelMod};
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
    /// Raw unmodified keystrokes typed in the current word.
    pub raw_surface: String,
    /// Morphological breakdown of the active syllable (when non-empty).
    pub breakdown: Option<SyllableBreakdown>,
    /// `true` if Smart English Auto-Restore was triggered on this keystroke.
    pub restored_to_english: bool,
    /// Expanded snippet text if a macro/snippet fired on this boundary keystroke.
    pub expanded_snippet: Option<String>,
}

#[derive(Debug, Clone)]
struct BoundaryBackup {
    raw_keys: Vec<char>,
    raw_owners: Vec<Option<usize>>,
    letters: Vec<VnLetter>,
    active_tone: Tone,
    literal_locked: bool,
    double_undo_min_len: Option<usize>,
    displayed_encoded: String,
    trailing_boundary_chars: usize,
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
    /// Exact encoded string currently displayed on the target application's screen for this word.
    displayed_encoded: String,
    /// Tracks if the last inserted letter came from a bracket vowel (`[` / `]`) for double-press undo.
    last_bracket_char: Option<char>,
    /// Tracks pending VIQR backslash escape (`\` followed by `.` / `?` / `'` / `d`...).
    viqr_escape_next: bool,
    /// 1-word recall snapshot so deleting a mistyped digit/space/punctuation (`"la2"` + Backspace + `'f'`) restores `"la"`.
    boundary_backup: Option<BoundaryBackup>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new(EngineConfig::default())
    }
}

impl Engine {
    pub fn new(config: EngineConfig) -> Self {
        Self {
            config,
            snippets: SnippetStore::with_defaults(),
            raw_keys: Vec::with_capacity(24),
            raw_owners: Vec::with_capacity(24),
            letters: Vec::with_capacity(24),
            active_tone: Tone::Ngang,
            literal_locked: false,
            double_undo_min_len: None,
            displayed_encoded: String::with_capacity(32),
            last_bracket_char: None,
            viqr_escape_next: false,
            boundary_backup: None,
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
        self.boundary_backup = None;
    }

    fn clear_active_word(&mut self) {
        self.raw_keys.clear();
        self.raw_owners.clear();
        self.letters.clear();
        self.active_tone = Tone::Ngang;
        self.literal_locked = false;
        self.double_undo_min_len = None;
        self.displayed_encoded.clear();
        self.last_bracket_char = None;
        self.viqr_escape_next = false;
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

    /// Process a `Backspace` keystroke, including unlocking typos and recalling words across deleted digits/spaces.
    pub fn process_backspace(&mut self) -> ProcessResult {
        if self.raw_keys.is_empty() {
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
                    self.displayed_encoded = backup.displayed_encoded;
                    let word_surface = self.current_word_utf8();
                    let breakdown = if self.literal_locked || self.letters.is_empty() {
                        None
                    } else {
                        Some(breakdown_syllable(&self.letters, self.active_tone))
                    };
                    return ProcessResult {
                        action: KeyAction::PassThrough,
                        word_surface,
                        raw_surface: self.current_raw_string(),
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
                raw_surface: String::new(),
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
                    raw_surface: String::new(),
                    breakdown: None,
                    restored_to_english: false,
                    expanded_snippet: None,
                };
            }
            let s = self.current_raw_string();
            self.displayed_encoded = s.clone();
            return ProcessResult {
                action: KeyAction::PassThrough,
                word_surface: s.clone(),
                raw_surface: s,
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
                    raw_surface: String::new(),
                    breakdown: None,
                    restored_to_english: false,
                    expanded_snippet: None,
                };
            }

            // Stay literal only if still at or beyond an intentional double-key escape (`t-a-s-s` -> `"tas"`).
            // Otherwise (e.g. VNI `"laf"` -> Backspace -> `"la"`, or typo `"tieenk"` -> Backspace -> `"tiên"`),
            // replay remaining `raw_keys` to cleanly unlock Vietnamese state!
            let keep_double_escape = match self.double_undo_min_len {
                Some(min_len) if self.raw_keys.len() >= min_len => true,
                _ => {
                    self.double_undo_min_len = None;
                    false
                }
            };

            if !keep_double_escape {
                let remaining = self.raw_keys.clone();
                let mut replay_cfg = self.config.clone();
                replay_cfg.snippets_enabled = false;
                let mut replayed = Self::new(replay_cfg);
                for c in remaining {
                    let _ = replayed.process_char(c);
                }
                self.raw_keys = replayed.raw_keys;
                self.raw_owners = replayed.raw_owners;
                self.letters = replayed.letters;
                self.active_tone = replayed.active_tone;
                self.literal_locked = replayed.literal_locked;
                self.double_undo_min_len = replayed.double_undo_min_len;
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
                raw_surface: self.current_raw_string(),
                breakdown,
                restored_to_english: false,
                expanded_snippet: None,
            };
        }

        // Pop the last visual letter from `letters` and drop only the raw keystrokes owned by it
        // so original ASCII keystrokes for remaining letters stay intact for Smart English Restore!
        let removed_idx = self.letters.len().saturating_sub(1);
        if self.letters.pop().is_some() {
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
                let prev_idx_missing_owner = removed_idx > 0
                    && !self.raw_owners.contains(&Some(removed_idx - 1));
                let mut replaced_shorthand = false;
                for (&k, &owner) in self.raw_keys.iter().zip(self.raw_owners.iter()) {
                    if owner == Some(removed_idx) {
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
            }
        }

        let new_utf8: String = self.letters.iter().map(|l| l.to_unicode()).collect();
        if self.letters.is_empty() {
            self.clear_active_word();
            let action = diff_for_backspace(&prev_displayed, "");
            return ProcessResult {
                action,
                word_surface: String::new(),
                raw_surface: String::new(),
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
            raw_surface: self.current_raw_string(),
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
        // English mode (`EN`): bypass Vietnamese transforms, optionally track raw word for snippets
        if !self.config.vietnamese_enabled {
            return self.process_english_mode_char(ch, snippet_ctx);
        }

        // VIQR `\` escape prefix (`ddi\.` -> `đi.`, `kho^ng\?` -> `không?`, `C:\Users` -> `C:\Users`)
        if self.config.input_method == InputMethod::Viqr {
            if self.viqr_escape_next {
                self.viqr_escape_next = false;
                if matches!(
                    ch,
                    '\'' | '`' | '?' | '~' | '.' | '^' | '+' | '*' | '(' | '\\'
                ) {
                    return self.handle_word_boundary(ch, snippet_ctx);
                }
                if matches!(ch, 'd' | 'D') {
                    self.boundary_backup = None;
                    let prev_displayed = self.displayed_encoded.clone();
                    self.push_raw(ch, None);
                    if !self.literal_locked {
                        let _ = self.try_append_shorthand_or_letter(ch);
                    }
                    let new_utf8 = self.current_word_utf8();
                    let new_encoded = encode_utf8_to_charset(&new_utf8, self.config.charset);
                    let action = diff_for_char_press(&prev_displayed, &new_encoded, ch);
                    self.displayed_encoded = new_encoded;
                    let breakdown = if self.literal_locked || self.letters.is_empty() {
                        None
                    } else {
                        Some(breakdown_syllable(&self.letters, self.active_tone))
                    };
                    return ProcessResult {
                        action,
                        word_surface: new_utf8,
                        raw_surface: self.current_raw_string(),
                        breakdown,
                        restored_to_english: false,
                        expanded_snippet: None,
                    };
                }
                // Non-VIQR character after `\`: keep `\` as boundary and start fresh word
                self.clear_active_word();
            } else if ch == '\\' {
                self.viqr_escape_next = true;
                self.displayed_encoded.push('\\');
                return ProcessResult {
                    action: KeyAction::PassThrough,
                    word_surface: self.current_word_utf8(),
                    raw_surface: self.current_raw_string(),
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

        // Check if `ch` is a word-continuing key or a boundary separator (Space, Enter, punctuation, etc.)
        let is_word = is_word_key(
            ch,
            self.config.input_method,
            self.config.telex_bracket_vowels,
            &self.config.custom_keymap,
        );

        if !is_word {
            return self.handle_word_boundary(ch, snippet_ctx);
        }

        // Starting or continuing a word clears any previous word's boundary recall snapshot
        self.boundary_backup = None;

        // If literal_locked is already active for this word, VIQR sentence punctuation (`.` / `?`)
        // should still end the word so `hello.to^i ` produces `hello.tôi `!
        if self.literal_locked
            && self.config.input_method == InputMethod::Viqr
            && matches!(ch, '.' | '?')
        {
            return self.handle_word_boundary(ch, snippet_ctx);
        }

        let prev_displayed = self.displayed_encoded.clone();
        self.push_raw(ch, None);

        // If literal_locked is already active for this word, append `ch` literally
        if self.literal_locked {
            let new_utf8 = self.current_raw_string();
            let new_encoded = encode_utf8_to_charset(&new_utf8, self.config.charset);
            let action = diff_for_char_press(&prev_displayed, &new_encoded, ch);
            self.displayed_encoded = new_encoded;
            return ProcessResult {
                action,
                word_surface: new_utf8.clone(),
                raw_surface: new_utf8,
                breakdown: None,
                restored_to_english: false,
                expanded_snippet: None,
            };
        }

        // Foreign initial consonant fast-lock (`f`, `j`, `z` at start of word when spellcheck/restore is active)
        if self.letters.is_empty()
            && !self.config.allow_foreign_consonants
            && (self.config.spellcheck_enabled || self.config.smart_english_restore)
            && matches!(ch.to_ascii_lowercase(), 'f' | 'j' | 'z')
        {
            self.literal_locked = true;
            let new_utf8 = self.current_raw_string();
            let new_encoded = encode_utf8_to_charset(&new_utf8, self.config.charset);
            let action = diff_for_char_press(&prev_displayed, &new_encoded, ch);
            self.displayed_encoded = new_encoded;
            return ProcessResult {
                action,
                word_surface: new_utf8.clone(),
                raw_surface: new_utf8,
                breakdown: None,
                restored_to_english: false,
                expanded_snippet: None,
            };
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
            // Append as ordinary letter; if `ch` is a non-letter (e.g. unapplied VNI digit `'9'` in `"la9"`
            // or `"tháng9"`), treat it cleanly as a boundary char so `"tháng"` stays `"tháng9"` and
            // Backspace recalls `"la"` / `"tháng"`!
            if !self.try_append_shorthand_or_letter(ch) {
                self.pop_raw();
                return self.handle_word_boundary(ch, snippet_ctx);
            }
        }

        // Re-apply active tone placement after any structural change to vowels/codas
        if !self.literal_locked && self.active_tone != Tone::Ngang {
            let _ = apply_tone_to_letters(
                &mut self.letters,
                self.active_tone,
                self.config.tone_style,
            );
        }

        // Validate in-progress Vietnamese phonotactics
        if !self.literal_locked && self.config.spellcheck_enabled {
            let status = validate_in_progress(
                &self.letters,
                self.active_tone,
                self.config.allow_foreign_consonants,
            );
            if !status.is_valid() && self.config.smart_english_restore {
                let had_vn_diff = self.current_word_utf8() != self.current_raw_string();
                self.literal_locked = true;
                self.active_tone = Tone::Ngang;
                restored_to_english = had_vn_diff;
            }
        }

        let new_utf8 = self.current_word_utf8();
        let new_encoded = encode_utf8_to_charset(&new_utf8, self.config.charset);
        let action = diff_for_char_press(&prev_displayed, &new_encoded, ch);
        self.displayed_encoded = new_encoded;

        let breakdown = if self.literal_locked || self.letters.is_empty() {
            None
        } else {
            Some(breakdown_syllable(&self.letters, self.active_tone))
        };

        ProcessResult {
            action,
            word_surface: new_utf8,
            raw_surface: self.current_raw_string(),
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
                    cursor_pos = cursor_pos.saturating_sub(cursor_move_left);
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
        if !self.config.snippets_enabled || !self.config.snippets_in_english_mode {
            return ProcessResult {
                action: KeyAction::PassThrough,
                word_surface: String::new(),
                raw_surface: String::new(),
                breakdown: None,
                restored_to_english: false,
                expanded_snippet: None,
            };
        }

        if ch.is_ascii_alphanumeric() || ch == '_' {
            self.boundary_backup = None;
            self.push_raw(ch, None);
            let s = self.current_raw_string();
            self.displayed_encoded = s.clone();
            ProcessResult {
                action: KeyAction::PassThrough,
                word_surface: s.clone(),
                raw_surface: s,
                breakdown: None,
                restored_to_english: false,
                expanded_snippet: None,
            }
        } else {
            self.literal_locked = true;
            self.handle_word_boundary(ch, snippet_ctx)
        }
    }

    fn handle_word_boundary(
        &mut self,
        boundary_ch: char,
        snippet_ctx: &SnippetContext,
    ) -> ProcessResult {
        let is_inline_recoverable_sep = !matches!(boundary_ch, '\n' | '\r' | '\t');

        if self.raw_keys.is_empty() {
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
                raw_surface: String::new(),
                breakdown: None,
                restored_to_english: false,
                expanded_snippet: None,
            };
        }

        let prev_displayed = self.displayed_encoded.clone();
        let mut final_word_utf8 = self.current_word_utf8();
        let raw_string = self.current_raw_string();
        let mut restored_to_english = false;

        // 1. End-of-word complete Vietnamese syllable check
        if !self.literal_locked
            && self.config.spellcheck_enabled
            && self.config.smart_english_restore
        {
            let raw_lower = raw_string.to_ascii_lowercase();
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

        // 2. Dynamic Snippet / Macro check on boundary (`Space`, `Enter`, `Tab`, punctuation)
        let mut expanded_snippet = None;
        let mut snippet_after_cursor_utf8: Option<String> = None;

        if self.config.snippets_enabled
            && matches!(boundary_ch, ' ' | '\n' | '\r' | '\t' | ',' | '.' | ';' | ':' | '!' | '?')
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

        // Save 1-word recall snapshot if no snippet expanded and separator is inline (`'2'`, `' '`, `','`...)
        if is_inline_recoverable_sep && expanded_snippet.is_none() {
            let saved_encoded = encode_utf8_to_charset(&final_word_utf8, self.config.charset);
            let saved_locked = self.literal_locked || restored_to_english;
            self.boundary_backup = Some(BoundaryBackup {
                raw_keys: self.raw_keys.clone(),
                raw_owners: self.raw_owners.clone(),
                letters: self.letters.clone(),
                active_tone: if saved_locked {
                    Tone::Ngang
                } else {
                    self.active_tone
                },
                literal_locked: saved_locked,
                double_undo_min_len: self.double_undo_min_len,
                displayed_encoded: saved_encoded,
                trailing_boundary_chars: 1,
            });
        } else {
            self.boundary_backup = None;
        }

        let mut target_utf8 = final_word_utf8;
        target_utf8.push(boundary_ch);
        let target_encoded = encode_utf8_to_charset(&target_utf8, self.config.charset);

        // Compute `cursor_move_left` in the target `Charset` encoding (excluding `\r` stripped by injector)
        // so `{{cursor}}` lands accurately even in VNI-Windows, CP1258, and Unicode NFD!
        let cursor_move_left = if let Some(mut after_utf8) = snippet_after_cursor_utf8 {
            after_utf8.push(boundary_ch);
            let after_encoded = encode_utf8_to_charset(&after_utf8, self.config.charset);
            after_encoded.chars().filter(|&c| c != '\r').count()
        } else {
            0
        };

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

        self.clear_active_word();

        ProcessResult {
            action,
            word_surface: String::new(),
            raw_surface: raw_string,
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
                // In VIQR, sentence-ending `.` or `?` after an already-toned syllable (different tone)
                // is punctuation, not a tone overwrite (`tie^'ng.` -> `tiếng.`, `xin cha\`o.` -> `xin chào.`).
                if self.config.input_method == InputMethod::Viqr
                    && matches!(raw_ch, '.' | '?')
                    && self.active_tone != Tone::Ngang
                    && self.active_tone != tone
                {
                    return false;
                }
                // Double-press same tone (`ss`, `ff`, `rr`, `xx`, `jj`, `11`...) -> undo tone & lock literal!
                if self.active_tone == tone {
                    self.active_tone = Tone::Ngang;
                    for l in &mut self.letters {
                        l.set_tone(Tone::Ngang);
                    }
                    let raw_lower: String =
                        self.raw_keys.iter().map(|c| c.to_ascii_lowercase()).collect();
                    let has_standalone_w = matches!(
                        self.letters.first(),
                        Some(VnLetter::Vowel {
                            from_standalone_w: true,
                            ..
                        })
                    );
                    if self.config.smart_english_restore
                        && (has_standalone_w || is_common_double_tone_key_english_word(&raw_lower))
                    {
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
                    && !self.config.smart_english_restore
                    && !validate_in_progress(
                        &self.letters,
                        tone,
                        self.config.allow_foreign_consonants,
                    )
                    .is_valid()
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
                        // Already `đ`: pressing `d` adjacently (`ddd`), pressing `d` twice consecutively
                        // after delayed stroke (`dinhdd` -> `dinhd`), or pressing a dedicated non-letter
                        // stroke key like VNI `9` (`d99` / `da99`) undoes `đ` -> `d` + literal key
                        let is_consecutive_delayed_d = self.raw_keys.len() >= 2
                            && self.raw_keys[self.raw_keys.len() - 2].eq_ignore_ascii_case(&'d');
                        if is_adjacent_dd
                            || is_consecutive_delayed_d
                            || !raw_ch.eq_ignore_ascii_case(&'d')
                        {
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

                    // Non-adjacent `d` (`d...d`): protect common English `d...d` words when smart restore is active
                    if !is_adjacent_dd && self.config.smart_english_restore {
                        let raw_lower: String =
                            self.raw_keys.iter().map(|c| c.to_ascii_lowercase()).collect();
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
                        // Special case for Telex `ooo` (`xoong`, `boong`): append second `o` into `letters` WITHOUT locking Vietnamese!
                        if allow_o
                            && !allow_a
                            && !allow_e
                            && raw_ch.eq_ignore_ascii_case(&'o')
                            && idx + 1 == self.letters.len()
                        {
                            // Collapse the consumed circumflex `'o'` from `raw_keys` so Backspace (`xooo\b`)
                            // leaves `raw_keys = "xo"` synchronized with `letters = [x, o]`!
                            if let Some(pos) = self
                                .raw_owners
                                .iter()
                                .rposition(|&owner| owner == Some(idx))
                                && self.raw_owners.iter().filter(|&&o| o == Some(idx)).count() > 1
                            {
                                self.raw_keys.remove(pos);
                                self.raw_owners.remove(pos);
                            }
                            self.letters.push(VnLetter::Vowel {
                                base: BaseVowel::O,
                                modifier: VowelMod::None,
                                tone: Tone::Ngang,
                                uppercase: raw_ch.is_ascii_uppercase(),
                                from_standalone_w: false,
                            });
                            self.set_last_raw_owner(Some(self.letters.len() - 1));
                            return true;
                        }
                        self.lock_after_double_undo(raw_ch);
                        return true;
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
                        && !validate_in_progress(
                            &self.letters,
                            self.active_tone,
                            self.config.allow_foreign_consonants,
                        )
                        .is_valid()
                    {
                        self.letters[idx] = VnLetter::Vowel {
                            base,
                            modifier,
                            tone,
                            uppercase,
                            from_standalone_w,
                        };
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
                            && !self.config.smart_english_restore
                            && !validate_in_progress(
                                &self.letters,
                                self.active_tone,
                                self.config.allow_foreign_consonants,
                            )
                            .is_valid()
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
                let prefer_u_unmodified =
                    !has_after && matches!(init.as_str(), "h" | "th" | "kh");

                if (m0 == VowelMod::Horn && m1 == VowelMod::Horn)
                    || (prefer_u_unmodified && m0 == VowelMod::None && m1 == VowelMod::Horn)
                {
                    // Undo horn back to `uo` + literal key
                    if let VnLetter::Vowel { modifier, .. } = &mut self.letters[i0] {
                        *modifier = VowelMod::None;
                    }
                    if let VnLetter::Vowel { modifier, .. } = &mut self.letters[i1] {
                        *modifier = VowelMod::None;
                    }
                    self.lock_after_double_undo(raw_ch);
                    return true;
                }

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
                self.set_last_raw_owner(Some(i1));
                return true;
            }

            // Check `uu` -> `ưu` (`lưu`, `cứu`, `hữu`, `mưu`, `bưu`, `sưu`, `tựu`)
            if let (
                VnLetter::Vowel {
                    base: BaseVowel::U,
                    modifier: m0,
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
                    if let VnLetter::Vowel { modifier, .. } = &mut self.letters[i0] {
                        *modifier = VowelMod::None;
                    }
                    self.lock_after_double_undo(raw_ch);
                    return true;
                }
                if let VnLetter::Vowel { modifier, .. } = &mut self.letters[i0] {
                    *modifier = VowelMod::Horn;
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
                    && !self.config.smart_english_restore
                    && !validate_in_progress(
                        &self.letters,
                        self.active_tone,
                        self.config.allow_foreign_consonants,
                    )
                    .is_valid()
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
                if let VnLetter::Vowel { modifier: m, .. } = &mut self.letters[i1] {
                    *m = VowelMod::Breve;
                }
                self.set_last_raw_owner(Some(i1));
                return true;
            }

            // Check `uu` -> `ưu` (`lưu`, `cứu`, `hữu`, `mưu`, `bưu`, `sưu`, `tựu`)
            if let (
                VnLetter::Vowel {
                    base: BaseVowel::U,
                    modifier: m0,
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
                    if let VnLetter::Vowel { modifier, .. } = &mut self.letters[i0] {
                        *modifier = VowelMod::None;
                    }
                    self.lock_after_double_undo(raw_ch);
                    return true;
                }
                if let VnLetter::Vowel { modifier, .. } = &mut self.letters[i0] {
                    *modifier = VowelMod::Horn;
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
                if let VnLetter::Vowel { modifier: m, .. } = &mut self.letters[i0] {
                    *m = VowelMod::Horn;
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
                            && !self.config.smart_english_restore
                            && !validate_in_progress(
                                &self.letters,
                                self.active_tone,
                                self.config.allow_foreign_consonants,
                            )
                            .is_valid()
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
                                    // `w` + `w` (`ww`, `Ww`, `tww`, `giww`) -> single literal `w`/`W` preserving first char's case!
                                    self.letters.pop();
                                    let literal_w = if uppercase {
                                        raw_ch.to_ascii_uppercase()
                                    } else {
                                        raw_ch
                                    };
                                    self.lock_after_double_undo(literal_w);
                                    return true;
                                }
                                // Non-adjacent standalone `w` undo (`wiw`, `twnw`): restore `ư` to `'w'`/`'W'` + trailing `raw_ch`
                                self.lock_standalone_w_undo(idx, uppercase, raw_ch);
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
                            && !self.config.smart_english_restore
                            && !validate_in_progress(
                                &self.letters,
                                self.active_tone,
                                self.config.allow_foreign_consonants,
                            )
                            .is_valid()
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
            | "iss"
            | "sess"
            | "dess"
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
            | "class"
            | "glass"
            | "grass"
            | "brass"
            | "dress"
            | "press"
            | "cross"
            | "bless"
            | "stress"
            | "off"
            | "coff"
            | "buff"
            | "cuff"
            | "puff"
            | "diff"
            | "tiff"
            | "muff"
            | "ruff"
            | "huff"
            | "staff"
            | "stuff"
            | "cliff"
            | "stiff"
            | "sniff"
            | "bluff"
            | "fluff"
            | "scuff"
            | "gruff"
            | "err"
            | "arr"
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
            | "buzz"
            | "fuzz"
            | "jazz"
            | "fizz"
            | "dizz"
            | "pizz"
    )
}

fn is_common_english_d_word(raw_lower: &str) -> bool {
    matches!(
        raw_lower,
        "dad"
            | "did"
            | "dud"
            | "dod"
            | "dand"
            | "dond"
            | "dead"
            | "deed"
            | "died"
            | "dyed"
            | "david"
            | "donald"
            | "divided"
            | "decided"
            | "download"
            | "discord"
            | "depend"
            | "demand"
            | "defend"
            | "diamond"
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
