use minkey_ai::AiQuickAction;
use minkey_core::{Charset, InputMethod, TextCaseTransform, Tone};
use minkey_platform_win::{AppInputRule, CustomHotkey};
use minstudio_ui::BackdropStatus;

/// Zero-allocation bilingual UI copy helper (`true` = Vietnamese, `false` = English).
#[inline]
pub const fn tr(is_vi: bool, vi: &'static str, en: &'static str) -> &'static str {
    if is_vi { vi } else { en }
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

pub const fn input_method_upper(m: InputMethod, is_vi: bool) -> &'static str {
    match m {
        InputMethod::Telex => "TELEX",
        InputMethod::SimpleTelex => "SIMPLE TELEX",
        InputMethod::Vni => "VNI",
        InputMethod::Viqr => "VIQR",
        InputMethod::Custom => tr(is_vi, "TUỲ CHỈNH", "CUSTOM"),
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
        Charset::UnicodeComposite => "NFD",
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
        AppInputRule::ForceVietnamese => {
            tr(is_vi, "Luôn Tiếng Việt (VI)", "Always Vietnamese (VI)")
        }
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
        BackdropStatus::Disabled => tr(is_vi, "Nền đặc", "Opaque"),
        BackdropStatus::AcrylicActive => tr(is_vi, "Win11 Acrylic", "Win11 Acrylic"),
        BackdropStatus::ClearGlassActive => {
            tr(is_vi, "Kính trong (0-Blur)", "Clear Glass (0-Blur)")
        }
        BackdropStatus::MicaFallback => tr(is_vi, "Win11 Mica", "Win11 Mica"),
        BackdropStatus::OpaqueFallback => tr(is_vi, "Dự phòng nền đặc", "Opaque Fallback"),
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
        "ollama" => tr(is_vi, "Ollama cục bộ", "Local Ollama"),
        _ => "Gemini Web",
    }
}

pub fn model_placeholder_for_provider(provider: &str) -> &'static str {
    match provider {
        "gemini" => "gemini-2.5-flash",
        "openai" => "gpt-4o-mini",
        "ollama" => "qwen2.5:7b",
        _ => "default",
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
    if !hk.is_enabled() {
        return tr(is_vi, "Đã tắt", "Disabled").to_string();
    }
    hk.display_label()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_i18n_all_enum_labels_non_empty_in_both_languages() {
        for is_vi in [true, false] {
            for m in [
                InputMethod::Telex,
                InputMethod::SimpleTelex,
                InputMethod::Vni,
                InputMethod::Viqr,
                InputMethod::Custom,
            ] {
                assert!(!input_method_name(m, is_vi).is_empty());
                assert!(!input_method_upper(m, is_vi).is_empty());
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
                BackdropStatus::ClearGlassActive,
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
                assert!(!model_placeholder_for_provider(p).is_empty());
            }
        }
        let disabled = CustomHotkey::disabled();
        assert_eq!(hotkey_display_localized(&disabled, true), "Đã tắt");
        assert_eq!(hotkey_display_localized(&disabled, false), "Disabled");
    }
}
