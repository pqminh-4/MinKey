use chrono::{DateTime, Datelike, Local, Weekday};
use serde::{Deserialize, Serialize};

/// A single Dynamic Snippet / Macro entry in MinKey.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnippetEntry {
    /// Short trigger word (e.g. `"ko"`, `"vn"`, `"sig"`, `"now"`).
    pub trigger: String,
    /// Template expansion supporting `{{date}}`, `{{date:FMT}}`, `{{time}}`, `{{clipboard}}`, `{{cursor}}`.
    pub expansion: String,
    /// Optional human-friendly label or category for UI organization.
    #[serde(default)]
    pub category: String,
    /// Whether this snippet is active.
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// When `false` (default), adapts output casing to trigger casing (`ko` -> `không`, `Ko` -> `Không`, `KO` -> `KHÔNG`).
    #[serde(default)]
    pub case_sensitive: bool,
}

const fn default_true() -> bool {
    true
}

/// Runtime context supplied when expanding dynamic placeholders.
#[derive(Debug, Clone)]
pub struct SnippetContext {
    pub timestamp: DateTime<Local>,
    pub clipboard_text: String,
}

impl Default for SnippetContext {
    fn default() -> Self {
        Self {
            timestamp: Local::now(),
            clipboard_text: String::new(),
        }
    }
}

/// Evaluated snippet expansion including caret positioning offset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpandedSnippet {
    /// Final rendered UTF-8 text (with `{{cursor}}` stripped).
    pub text: String,
    /// Number of Unicode characters to move caret left from the end of `text`.
    pub cursor_move_left: usize,
}

/// Collection of Dynamic Snippets with UniKey / EVKey import & export compatibility.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SnippetStore {
    entries: Vec<SnippetEntry>,
}

impl SnippetStore {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Creates a store pre-populated with helpful starter Vietnamese & dynamic snippets.
    pub fn with_defaults() -> Self {
        Self {
            entries: vec![
                SnippetEntry {
                    trigger: "vn".to_string(),
                    expansion: "Việt Nam".to_string(),
                    category: "Địa danh".to_string(),
                    enabled: true,
                    case_sensitive: true,
                },
                SnippetEntry {
                    trigger: "ko".to_string(),
                    expansion: "không".to_string(),
                    category: "Thông dụng".to_string(),
                    enabled: true,
                    case_sensitive: false,
                },
                SnippetEntry {
                    trigger: "dc".to_string(),
                    expansion: "được".to_string(),
                    category: "Thông dụng".to_string(),
                    enabled: true,
                    case_sensitive: false,
                },
                SnippetEntry {
                    trigger: "hnay".to_string(),
                    expansion: "hôm nay ({{date:DD/MM/YYYY}})".to_string(),
                    category: "Động (Dynamic)".to_string(),
                    enabled: true,
                    case_sensitive: false,
                },
            ],
        }
    }

    pub fn entries(&self) -> &[SnippetEntry] {
        &self.entries
    }

    pub fn set_entries(&mut self, entries: Vec<SnippetEntry>) {
        self.entries = entries;
    }

    pub fn upsert(&mut self, entry: SnippetEntry) {
        let mut replaced = false;
        let mut idx = 0;
        while idx < self.entries.len() {
            let matches = {
                let e = &self.entries[idx];
                if e.case_sensitive && entry.case_sensitive {
                    e.trigger == entry.trigger
                } else {
                    e.trigger.to_lowercase() == entry.trigger.to_lowercase()
                }
            };
            if matches {
                if !replaced {
                    self.entries[idx] = entry.clone();
                    replaced = true;
                    idx += 1;
                } else {
                    self.entries.remove(idx);
                }
            } else {
                idx += 1;
            }
        }
        if !replaced {
            self.entries.push(entry);
        }
    }

    pub fn remove(&mut self, trigger: &str) -> bool {
        let before = self.entries.len();
        if self.entries.iter().any(|e| e.trigger == trigger) {
            self.entries.retain(|e| e.trigger != trigger);
        } else {
            let lower = trigger.to_lowercase();
            // Never delete a `case_sensitive: true` entry when doing a case-insensitive fallback removal!
            self.entries
                .retain(|e| e.case_sensitive || e.trigger.to_lowercase() != lower);
        }
        self.entries.len() != before
    }

    /// Returns `true` if any enabled snippet trigger starts with `prefix` (respecting `case_sensitive`).
    /// Used by `Engine` to support triggers containing digits, `_`, `#`, `/`, `;`, `@` without disrupting
    /// ordinary word boundaries when no such snippet exists.
    pub fn has_enabled_trigger_prefix(&self, prefix: &str) -> bool {
        if prefix.is_empty() {
            return false;
        }
        let prefix_lower = prefix.to_lowercase();
        self.entries.iter().any(|entry| {
            if !entry.enabled {
                return false;
            }
            if entry.case_sensitive {
                entry.trigger.starts_with(prefix)
            } else {
                entry.trigger.to_lowercase().starts_with(&prefix_lower)
            }
        })
    }

    /// Attempts to expand `typed_word` if it matches an enabled snippet trigger.
    pub fn expand(&self, typed_word: &str, ctx: &SnippetContext) -> Option<ExpandedSnippet> {
        let (before, after_opt) = self.expand_parts(typed_word, ctx)?;
        if let Some(after) = after_opt {
            let cursor_move_left = after
                .chars()
                .filter(|&c| c != '\r' && !('\u{0300}'..='\u{036F}').contains(&c))
                .count();
            let mut text = String::with_capacity(before.len() + after.len());
            text.push_str(&before);
            text.push_str(&after);
            Some(ExpandedSnippet {
                text,
                cursor_move_left,
            })
        } else {
            Some(ExpandedSnippet {
                text: before,
                cursor_move_left: 0,
            })
        }
    }

    /// Expands `typed_word` into `(before_cursor, Option<after_cursor>)` so callers targeting
    /// multi-codepoint charsets (`VniWindows`, `Cp1258`, `UnicodeComposite`) can measure
    /// `cursor_move_left` in the target charset's exact character count!
    pub fn expand_parts(
        &self,
        typed_word: &str,
        ctx: &SnippetContext,
    ) -> Option<(String, Option<String>)> {
        if typed_word.is_empty() {
            return None;
        }

        let matched = self.entries.iter().find(|entry| {
            if !entry.enabled {
                return false;
            }
            if entry.case_sensitive {
                entry.trigger == typed_word
            } else {
                entry.trigger.to_lowercase() == typed_word.to_lowercase()
            }
        })?;

        let rendered_template = render_template_variables(&matched.expansion, ctx, true);
        let adapted = if matched.case_sensitive {
            rendered_template
        } else {
            adapt_casing(typed_word, &rendered_template)
        };

        // Extract `{{cursor}}` BEFORE substituting `{{clipboard}}` so clipboard text containing
        // literal `{{cursor}}` can never hijack caret placement!
        if let Some(byte_pos) = adapted.find("{{cursor}}") {
            let before = adapted[..byte_pos].replace(CLIPBOARD_SENTINEL, &ctx.clipboard_text);
            let after = adapted[byte_pos + "{{cursor}}".len()..]
                .replace("{{cursor}}", "")
                .replace(CLIPBOARD_SENTINEL, &ctx.clipboard_text);
            Some((before, Some(after)))
        } else {
            let text = adapted.replace(CLIPBOARD_SENTINEL, &ctx.clipboard_text);
            Some((text, None))
        }
    }

    /// Imports macro definitions from UniKey (`ukmacro.txt`) or EVKey text format (`trigger:expansion`).
    /// Returns the number of snippets imported.
    pub fn import_unikey_format(&mut self, content: &str) -> usize {
        let mut count = 0usize;
        let clean_content = content.strip_prefix('\u{FEFF}').unwrap_or(content);
        for raw_line in clean_content.lines() {
            let line = raw_line
                .trim_start_matches('\u{FEFF}')
                .trim_end_matches('\r');
            let trimmed = line.trim();
            if trimmed.is_empty()
                || trimmed.starts_with(";DO NOT DELETE")
                || (trimmed.starts_with(';') && !trimmed.contains(':'))
                || (trimmed.starts_with('#') && !trimmed.contains(':'))
            {
                continue;
            }
            if let Some((left, right)) = line.split_once(':') {
                let trigger = left.trim();
                // Skip comment lines containing `:` such as `; Author: Minh` or `# Date: 2026-01-01`
                // while preserving valid single-token macro triggers like `;sig` and `#sig`.
                if trigger.is_empty()
                    || trigger.chars().any(char::is_whitespace)
                    || ((trigger.starts_with(';') || trigger.starts_with('#'))
                        && trigger.len() == 1)
                {
                    continue;
                }
                // Preserve intentional leading/trailing spaces in the expansion (only unescape `\n`/`\\`)
                let expansion = unescape_unikey_expansion(right);
                if !expansion.is_empty() {
                    self.upsert(SnippetEntry {
                        trigger: trigger.to_string(),
                        expansion,
                        category: "Nhập từ UniKey/EVKey".to_string(),
                        enabled: true,
                        case_sensitive: false,
                    });
                    count += 1;
                }
            }
        }
        count
    }

    /// Exports all active snippets into standard UniKey / EVKey compatible text format.
    pub fn export_unikey_format(&self) -> String {
        let mut out = String::from(";DO NOT DELETE THIS LINE*** version=1 ***\n");
        for entry in &self.entries {
            if !entry.enabled {
                continue;
            }
            // UniKey line format (`trigger:expansion`) cannot contain `:` or newlines in `trigger`
            let clean_trigger = entry.trigger.trim();
            if clean_trigger.is_empty()
                || clean_trigger.contains(':')
                || clean_trigger.contains('\n')
                || clean_trigger.contains('\r')
            {
                continue;
            }
            out.push_str(clean_trigger);
            out.push(':');
            out.push_str(&escape_unikey_expansion(&entry.expansion));
            out.push('\n');
        }
        out
    }
}

const CLIPBOARD_SENTINEL: &str = "\u{E000}MINKEY_CLIPBOARD_SLOT\u{E001}";

fn format_timestamp_safe(ts: &DateTime<Local>, fmt: &str) -> Option<String> {
    use chrono::format::{Item, StrftimeItems};
    use std::fmt::Write;

    let items: Vec<Item<'_>> = StrftimeItems::new(fmt).collect();
    if items.iter().any(|item| matches!(item, Item::Error)) {
        return None;
    }
    let mut formatted = String::new();
    write!(formatted, "{}", ts.format_with_items(items.into_iter())).ok()?;
    Some(formatted)
}

fn render_template_variables(
    template: &str,
    ctx: &SnippetContext,
    defer_clipboard: bool,
) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;

    while let Some(open_idx) = rest.find("{{") {
        out.push_str(&rest[..open_idx]);
        let after_open = &rest[open_idx + 2..];
        // Handle adjacent leading braces such as `{{{date}}}` -> `{05/12/2026}`
        if after_open.starts_with('{') {
            out.push('{');
            rest = &rest[open_idx + 1..];
            continue;
        }
        if let Some(close_idx) = after_open.find("}}") {
            let token = after_open[..close_idx].trim();
            match token {
                "date" => {
                    out.push_str(&ctx.timestamp.format("%d/%m/%Y").to_string());
                }
                "time" => {
                    out.push_str(&ctx.timestamp.format("%H:%M").to_string());
                }
                "datetime" => {
                    out.push_str(&ctx.timestamp.format("%d/%m/%Y %H:%M").to_string());
                }
                "weekday" => {
                    out.push_str(vietnamese_weekday(ctx.timestamp.weekday()));
                }
                "clipboard" => {
                    if defer_clipboard {
                        // Defer clipboard substitution until after `adapt_casing` so URLs/tokens are never uppercased!
                        out.push_str(CLIPBOARD_SENTINEL);
                    } else {
                        out.push_str(&ctx.clipboard_text);
                    }
                }
                "cursor" => {
                    // Keep `{{cursor}}` intact until casing adaptation completes, then strip & measure!
                    out.push_str("{{cursor}}");
                }
                other if other.starts_with("date:") => {
                    let custom_fmt = human_date_fmt_to_chrono(&other["date:".len()..]);
                    if let Some(formatted) = format_timestamp_safe(&ctx.timestamp, &custom_fmt) {
                        out.push_str(&formatted);
                    } else {
                        out.push_str("{{");
                        out.push_str(token);
                        out.push_str("}}");
                    }
                }
                _ => {
                    // Unrecognized placeholder: preserve literally
                    out.push_str("{{");
                    out.push_str(token);
                    out.push_str("}}");
                }
            }
            rest = &after_open[close_idx + 2..];
        } else {
            out.push_str(&rest[open_idx..]);
            rest = "";
        }
    }

    out.push_str(rest);
    out
}

fn vietnamese_weekday(wd: Weekday) -> &'static str {
    match wd {
        Weekday::Mon => "Thứ Hai",
        Weekday::Tue => "Thứ Ba",
        Weekday::Wed => "Thứ Tư",
        Weekday::Thu => "Thứ Năm",
        Weekday::Fri => "Thứ Sáu",
        Weekday::Sat => "Thứ Bảy",
        Weekday::Sun => "Chủ Nhật",
    }
}

/// Single-pass tokenizer converting human date patterns (`YYYY`/`yyyy`, `YY`/`yy`, `MM`/`M`,
/// `DD`/`dd`/`D`, `HH`/`H`, `mm`, `ss`) into `chrono` strftime items without corrupting literal
/// English words such as `Summer`, `Pass`, `May`, or `Day`.
fn human_date_fmt_to_chrono(fmt: &str) -> String {
    let bytes = fmt.as_bytes();
    let mut out = String::with_capacity(fmt.len() + 8);
    let mut i = 0usize;
    let mut prev_was_token = false;

    while i < bytes.len() {
        let rest = &fmt[i..];
        let prev_is_lower = i > 0 && !prev_was_token && bytes[i - 1].is_ascii_lowercase();
        let prev_is_alpha = i > 0 && !prev_was_token && bytes[i - 1].is_ascii_alphabetic();

        if rest.starts_with("YYYY")
            || (rest.starts_with("yyyy")
                && !prev_is_alpha
                && bytes.get(i + 4).is_none_or(|b| !b.is_ascii_alphabetic()))
        {
            out.push_str("%Y");
            i += 4;
            prev_was_token = true;
        } else if rest.starts_with("YY")
            || (rest.starts_with("yy")
                && !prev_is_alpha
                && bytes.get(i + 2).is_none_or(|b| !b.is_ascii_alphabetic()))
        {
            out.push_str("%y");
            i += 2;
            prev_was_token = true;
        } else if rest.starts_with("MM") {
            out.push_str("%m");
            i += 2;
            prev_was_token = true;
        } else if rest.starts_with("DD")
            || (rest.starts_with("dd")
                && !prev_is_alpha
                && bytes.get(i + 2).is_none_or(|b| !b.is_ascii_alphabetic()))
        {
            out.push_str("%d");
            i += 2;
            prev_was_token = true;
        } else if rest.starts_with("HH") {
            out.push_str("%H");
            i += 2;
            prev_was_token = true;
        } else if rest.starts_with('M')
            && !prev_is_alpha
            && bytes.get(i + 1).is_none_or(|b| !b.is_ascii_alphabetic())
        {
            out.push_str("%-m");
            i += 1;
            prev_was_token = true;
        } else if rest.starts_with('D')
            && !prev_is_alpha
            && bytes.get(i + 1).is_none_or(|b| !b.is_ascii_alphabetic())
        {
            out.push_str("%-d");
            i += 1;
            prev_was_token = true;
        } else if rest.starts_with('H')
            && !prev_is_alpha
            && bytes.get(i + 1).is_none_or(|b| !b.is_ascii_alphabetic())
        {
            out.push_str("%-H");
            i += 1;
            prev_was_token = true;
        } else if rest.starts_with("mm")
            && !prev_is_lower
            && (bytes.get(i + 2).is_none_or(|b| !b.is_ascii_lowercase())
                || rest[2..].starts_with("ss"))
        {
            out.push_str("%M");
            i += 2;
            prev_was_token = true;
        } else if rest.starts_with("ss")
            && !prev_is_lower
            && bytes.get(i + 2).is_none_or(|b| !b.is_ascii_lowercase())
        {
            out.push_str("%S");
            i += 2;
            prev_was_token = true;
        } else {
            let ch = rest.chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
            prev_was_token = false;
        }
    }
    out
}

fn adapt_casing(typed: &str, expansion: &str) -> String {
    let alpha_chars: Vec<char> = typed.chars().filter(|c| c.is_alphabetic()).collect();
    if alpha_chars.is_empty() {
        return expansion.to_string();
    }

    let all_upper = alpha_chars.len() > 1 && alpha_chars.iter().all(|c| c.is_uppercase());
    if all_upper {
        // Uppercase everything EXCEPT `{{cursor}}` and deferred `{{clipboard}}` markers
        return expansion
            .split("{{cursor}}")
            .map(|seg| {
                seg.split(CLIPBOARD_SENTINEL)
                    .map(str::to_uppercase)
                    .collect::<Vec<_>>()
                    .join(CLIPBOARD_SENTINEL)
            })
            .collect::<Vec<_>>()
            .join("{{cursor}}");
    }

    let first_upper = alpha_chars[0].is_uppercase();
    if first_upper {
        // Never touch leading sentinel if expansion begins with `{{clipboard}}` or `{{cursor}}`
        if expansion.starts_with(CLIPBOARD_SENTINEL) || expansion.starts_with("{{cursor}}") {
            return expansion.to_string();
        }
        let mut chars = expansion.chars();
        if let Some(first) = chars.next() {
            let mut res: String = first.to_uppercase().collect();
            res.push_str(chars.as_str());
            return res;
        }
    }

    expansion.to_string()
}

fn escape_unikey_expansion(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push_str("\\n");
            }
            '\n' => out.push_str("\\n"),
            _ => out.push(ch),
        }
    }
    out
}

fn unescape_unikey_expansion(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}
