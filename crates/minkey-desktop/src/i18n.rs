use minkey_ai::AiQuickAction;
use minkey_core::{Charset, InputMethod, TextCaseTransform, Tone};
use minkey_platform_win::{AppInputRule, BackdropStatus, CustomHotkey};

use crate::app::{NavTab, SystemSubTab};

/// Zero-allocation bilingual UI copy helper (`true` = Vietnamese, `false` = English).
#[inline]
pub const fn tr(is_vi: bool, vi: &'static str, en: &'static str) -> &'static str {
    if is_vi { vi } else { en }
}

pub const fn nav_tab_label(tab: NavTab, is_vi: bool) -> &'static str {
    match tab {
        NavTab::Control => tr(is_vi, "Điều khiển", "Control"),
        NavTab::Engine => tr(is_vi, "Bộ gõ", "Engine"),
        NavTab::Apps => tr(is_vi, "Ứng dụng", "Apps"),
        NavTab::Snippets => tr(is_vi, "Gõ tắt", "Snippets"),
        NavTab::Ai => "AI",
        NavTab::System => tr(is_vi, "Hệ thống", "System"),
    }
}

pub const fn system_sub_tab_label(sub: SystemSubTab, is_vi: bool) -> &'static str {
    match sub {
        SystemSubTab::PerformanceTheme => {
            tr(is_vi, "Hiệu năng & Giao diện", "Performance & Appearance")
        }
        SystemSubTab::ConvertProfiles => tr(is_vi, "Chuyển mã & Hồ sơ", "Convert & Profiles"),
        SystemSubTab::WindowsUpdates => tr(is_vi, "Windows & Cập nhật", "Windows & Updates"),
    }
}

pub const fn input_method_name(m: InputMethod, is_vi: bool) -> &'static str {
    match m {
        InputMethod::Telex => "Telex",
        InputMethod::SimpleTelex => "Simple Telex",
        InputMethod::Vni => "VNI",
        InputMethod::Viqr => "VIQR",
        InputMethod::Custom => tr(is_vi, "Tuỳ chỉnh", "Custom"),
    }
}

pub const fn charset_label(cs: Charset, is_vi: bool) -> &'static str {
    match cs {
        Charset::Unicode => tr(is_vi, "Unicode (Chuẩn)", "Unicode (Standard)"),
        Charset::UnicodeComposite => tr(is_vi, "Unicode tổ hợp", "Unicode NFD (Decomposed)"),
        Charset::VniWindows => "VNI Windows",
        Charset::Tcvn3 => "TCVN3 (ABC)",
        Charset::Cp1258 => "Windows-1258",
    }
}

pub const fn charset_short(cs: Charset) -> &'static str {
    match cs {
        Charset::Unicode => "Unicode",
        Charset::UnicodeComposite => "Unicode NFD",
        Charset::VniWindows => "VNI Win",
        Charset::Tcvn3 => "TCVN3",
        Charset::Cp1258 => "CP1258",
    }
}

pub const fn case_transform_label(c: TextCaseTransform, is_vi: bool) -> &'static str {
    match c {
        TextCaseTransform::Keep => tr(is_vi, "Giữ nguyên chữ hoa/thường", "Keep original case"),
        TextCaseTransform::UpperCase => tr(is_vi, "CHỮ IN HOA", "UPPERCASE"),
        TextCaseTransform::LowerCase => tr(is_vi, "chữ thường", "lowercase"),
        TextCaseTransform::TitleCase => tr(is_vi, "Viết Hoa Mỗi Từ", "Title Case"),
        TextCaseTransform::SentenceCase => tr(is_vi, "Viết hoa đầu câu", "Sentence case"),
    }
}

pub const fn app_rule_label(rule: AppInputRule, is_vi: bool) -> &'static str {
    match rule {
        AppInputRule::RememberLast => tr(is_vi, "Nhớ VI/EN gần nhất", "Remember last VI/EN"),
        AppInputRule::ForceVietnamese => tr(is_vi, "Luôn Tiếng Việt (VI)", "Always Vietnamese (VI)"),
        AppInputRule::ForceEnglish => tr(is_vi, "Luôn Tiếng Anh (EN)", "Always English (EN)"),
        AppInputRule::BypassHook => tr(is_vi, "Bỏ qua Hook (Game)", "Bypass Hook (Game)"),
    }
}

pub const fn tone_label(tone: Tone, is_vi: bool) -> &'static str {
    match tone {
        Tone::Ngang => tr(is_vi, "Ngang", "Level"),
        Tone::Sac => tr(is_vi, "Sắc", "Acute"),
        Tone::Huyen => tr(is_vi, "Huyền", "Grave"),
        Tone::Hoi => tr(is_vi, "Hỏi", "Hook"),
        Tone::Nga => tr(is_vi, "Ngã", "Tilde"),
        Tone::Nang => tr(is_vi, "Nặng", "Dot"),
    }
}

pub const fn backdrop_status_label(status: BackdropStatus, is_vi: bool) -> &'static str {
    match status {
        BackdropStatus::Disabled => tr(is_vi, "Nền đặc (Lite)", "Opaque (Lite)"),
        BackdropStatus::AcrylicActive => "Win11 Glass (Acrylic)",
        BackdropStatus::MicaFallback => "Win11 Glass (Mica)",
        BackdropStatus::OpaqueFallback => tr(is_vi, "Nền đặc (Dự phòng)", "Opaque Fallback"),
    }
}

pub fn provider_display_name(provider: &str, is_vi: bool) -> &'static str {
    match provider {
        "gemini_web" => "Gemini Web",
        "chatgpt_web" => "ChatGPT Web",
        "gemini_cli" => "Gemini / Agy CLI",
        "codex_cli" => "Codex CLI",
        "gemini" => "Gemini API",
        "openai" => "OpenAI API",
        "ollama" => tr(is_vi, "Local Ollama", "Local Ollama"),
        _ => "Gemini Web",
    }
}

pub fn hotkey_slot_name(slot: &str, is_vi: bool) -> &'static str {
    match slot {
        "alt_z" => "Alt+Z",
        "vi_custom" => tr(is_vi, "Phím VI/EN phụ", "Custom VI/EN"),
        "ai" => "AI Command Bar",
        "quick_convert" => tr(is_vi, "Chuyển mã Clipboard", "Quick-Convert"),
        _ => "Hotkey",
    }
}

pub fn format_hotkey_conflicts(conflicts: &[(&str, &str)], is_vi: bool) -> String {
    conflicts
        .iter()
        .map(|(a, b)| {
            format!(
                "{} ↔ {}",
                hotkey_slot_name(a, is_vi),
                hotkey_slot_name(b, is_vi)
            )
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

pub fn hotkey_display_localized(hk: &CustomHotkey, is_vi: bool) -> String {
    hk.display_label_localized(is_vi)
}

pub fn action_short_label(action: &AiQuickAction, is_vi: bool) -> String {
    match action {
        AiQuickAction::RestoreAccentsAndFix => tr(is_vi, "Sửa dấu", "Fix accents").to_string(),
        AiQuickAction::TranslateBilingual => tr(is_vi, "Dịch song ngữ", "Translate").to_string(),
        AiQuickAction::RewriteProfessional => {
            tr(is_vi, "Chuyên nghiệp", "Professional").to_string()
        }
        AiQuickAction::RewriteConcise => tr(is_vi, "Viết gọn", "Concise").to_string(),
        AiQuickAction::Custom { instruction } => {
            let short: String = instruction.chars().take(18).collect();
            if instruction.chars().count() > 18 {
                format!("{short}…")
            } else {
                short
            }
        }
    }
}

/// Unicode case-insensitive & Vietnamese accent-insensitive substring search (`P2-06`).
/// Matches `"Bộ gõ Tiếng Việt"` with `"bo go"`, `"Ếch"` with `"ếch"`, and `"Đổi"` with `"doi"`.
pub fn matches_vi_query(haystack: &str, needle: &str) -> bool {
    let q = needle.trim();
    if q.is_empty() {
        return true;
    }
    let h_lower = haystack.to_lowercase();
    let q_lower = q.to_lowercase();
    if h_lower.contains(&q_lower) {
        return true;
    }
    minkey_core::strip_diacritics(&h_lower).contains(&minkey_core::strip_diacritics(&q_lower))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_i18n_all_labels_non_empty_in_vi_and_en() {
        for is_vi in [true, false] {
            for tab in [
                NavTab::Control,
                NavTab::Engine,
                NavTab::Apps,
                NavTab::Snippets,
                NavTab::Ai,
                NavTab::System,
            ] {
                assert!(!nav_tab_label(tab, is_vi).is_empty());
            }
            for sub in [
                SystemSubTab::PerformanceTheme,
                SystemSubTab::ConvertProfiles,
                SystemSubTab::WindowsUpdates,
            ] {
                assert!(!system_sub_tab_label(sub, is_vi).is_empty());
            }
            for m in [
                InputMethod::Telex,
                InputMethod::SimpleTelex,
                InputMethod::Vni,
                InputMethod::Viqr,
                InputMethod::Custom,
            ] {
                assert!(!input_method_name(m, is_vi).is_empty());
            }
            for cs in [
                Charset::Unicode,
                Charset::UnicodeComposite,
                Charset::VniWindows,
                Charset::Tcvn3,
                Charset::Cp1258,
            ] {
                assert!(!charset_label(cs, is_vi).is_empty());
                assert!(!charset_short(cs).is_empty());
            }
            for c in [
                TextCaseTransform::Keep,
                TextCaseTransform::UpperCase,
                TextCaseTransform::LowerCase,
                TextCaseTransform::TitleCase,
                TextCaseTransform::SentenceCase,
            ] {
                assert!(!case_transform_label(c, is_vi).is_empty());
            }
            for r in [
                AppInputRule::RememberLast,
                AppInputRule::ForceVietnamese,
                AppInputRule::ForceEnglish,
                AppInputRule::BypassHook,
            ] {
                assert!(!app_rule_label(r, is_vi).is_empty());
            }
            for tone in [
                Tone::Ngang,
                Tone::Sac,
                Tone::Huyen,
                Tone::Hoi,
                Tone::Nga,
                Tone::Nang,
            ] {
                assert!(!tone_label(tone, is_vi).is_empty());
            }
            for st in [
                BackdropStatus::Disabled,
                BackdropStatus::AcrylicActive,
                BackdropStatus::MicaFallback,
                BackdropStatus::OpaqueFallback,
            ] {
                assert!(!backdrop_status_label(st, is_vi).is_empty());
            }
            for p in [
                "gemini_web",
                "chatgpt_web",
                "gemini_cli",
                "codex_cli",
                "gemini",
                "openai",
                "ollama",
            ] {
                assert!(!provider_display_name(p, is_vi).is_empty());
            }
        }
        assert_eq!(hotkey_display_localized(&CustomHotkey::disabled(), true), "Đã tắt");
        assert_eq!(
            hotkey_display_localized(&CustomHotkey::disabled(), false),
            "Disabled"
        );
        assert!(matches_vi_query("Bộ gõ Tiếng Việt", "bo go"));
        assert!(matches_vi_query("Kiểm tra cập nhật MinKey", "cap nhat"));
        assert!(matches_vi_query("Ếch ngồi đáy giếng", "ếch"));
        assert!(matches_vi_query("Đổi ngôn ngữ", "doi ngon ngu"));
        assert!(!matches_vi_query("Bộ gõ Tiếng Việt", "ollama"));
    }
}
