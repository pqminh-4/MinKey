use chrono::{DateTime, Local};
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
        if let Some(existing) = self.entries.iter_mut().find(|e| {
            if e.case_sensitive && entry.case_sensitive {
                e.trigger == entry.trigger
            } else {
                e.trigger.to_lowercase() == entry.trigger.to_lowercase()
            }
        }) {
            *existing = entry;
        } else {
            self.entries.push(entry);
        }
    }

    pub fn remove(&mut self, trigger: &str) -> bool {
        let before = self.entries.len();
        if self.entries.iter().any(|e| e.trigger == trigger) {
            self.entries.retain(|e| e.trigger != trigger);
        } else {
            let lower = trigger.to_lowercase();
            self.entries.retain(|e| e.trigger.to_lowercase() != lower);
        }
        self.entries.len() != before
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Attempts to expand `typed_word` if it matches an enabled snippet trigger.
    pub fn expand(&self, typed_word: &str, ctx: &SnippetContext) -> Option<ExpandedSnippet> {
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
        let with_clipboard = adapted.replace(CLIPBOARD_SENTINEL, &ctx.clipboard_text);

        Some(extract_cursor_marker(&with_clipboard))
    }

    /// Imports macro definitions from UniKey (`ukmacro.txt`) or EVKey text format (`trigger:expansion`).
    /// Returns the number of snippets imported.
    pub fn import_unikey_format(&mut self, content: &str) -> usize {
        let mut count = 0usize;
        for raw_line in content.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                continue;
            }
            if let Some((left, right)) = line.split_once(':') {
                let trigger = left.trim();
                let expansion = right.trim();
                if !trigger.is_empty() && !expansion.is_empty() {
                    self.upsert(SnippetEntry {
                        trigger: trigger.to_string(),
                        expansion: expansion.to_string(),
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
            if entry.enabled {
                out.push_str(&entry.trigger);
                out.push(':');
                out.push_str(&entry.expansion);
                out.push('\n');
            }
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

fn human_date_fmt_to_chrono(fmt: &str) -> String {
    fmt.replace("YYYY", "%Y")
        .replace("YY", "%y")
        .replace("MM", "%m")
        .replace("DD", "%d")
        .replace("HH", "%H")
        .replace("mm", "%M")
        .replace("ss", "%S")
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

fn extract_cursor_marker(rendered: &str) -> ExpandedSnippet {
    if let Some(byte_pos) = rendered.find("{{cursor}}") {
        let before = &rendered[..byte_pos];
        let after_cleaned = rendered[byte_pos + "{{cursor}}".len()..].replace("{{cursor}}", "");
        let cursor_move_left = after_cleaned.chars().count();
        let mut text = String::with_capacity(before.len() + after_cleaned.len());
        text.push_str(before);
        text.push_str(&after_cleaned);
        ExpandedSnippet {
            text,
            cursor_move_left,
        }
    } else {
        ExpandedSnippet {
            text: rendered.to_string(),
            cursor_move_left: 0,
        }
    }
}
