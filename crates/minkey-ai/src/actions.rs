use serde::{Deserialize, Serialize};

/// Built-in 1-click inline AI writing actions plus freeform custom instruction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AiQuickAction {
    /// Restore Vietnamese diacritics on unaccented text & fix spelling/typos accurately in context.
    RestoreAccentsAndFix,
    /// Automatically translate Vietnamese <-> English while preserving tone & formatting.
    TranslateBilingual,
    /// Rewrite in polished, respectful professional business tone.
    RewriteProfessional,
    /// Make text tighter, clearer, and more concise.
    RewriteConcise,
    /// Freeform custom user prompt applied to the selected text.
    Custom { instruction: String },
}

/// Constructs a clean `(system_prompt, user_prompt)` pair tailored for zero-chatter inline replacement.
pub fn build_prompt_pair(action: &AiQuickAction, text: &str) -> (String, String) {
    const BASE_GUARD: &str = "You are MinKey AI, an ultra-fast inline Vietnamese & English writing engine. \
Return ONLY the transformed text itself. Do NOT add quotes, markdown code fences, explanations, or preamble. \
Preserve line breaks and punctuation style unless fixing grammar.";

    match action {
        AiQuickAction::RestoreAccentsAndFix => (
            format!(
                "{BASE_GUARD} Your task: restore accurate Vietnamese diacritics (if the text is unaccented or partially accented Vietnamese) and fix spelling, tone placement, and typing mistakes naturally in context. Preserve English technical terms unchanged."
            ),
            text.to_string(),
        ),
        AiQuickAction::TranslateBilingual => (
            format!(
                "{BASE_GUARD} Your task: detect the language of the input. If it is primarily Vietnamese, translate it into natural, idiomatic English. If it is English or another language, translate it into natural, idiomatic Vietnamese."
            ),
            text.to_string(),
        ),
        AiQuickAction::RewriteProfessional => (
            format!(
                "{BASE_GUARD} Your task: rewrite the text in a polite, clear, professional tone suitable for workplace emails and reports, keeping the same language as the input."
            ),
            text.to_string(),
        ),
        AiQuickAction::RewriteConcise => (
            format!(
                "{BASE_GUARD} Your task: rewrite the text to be concise, sharp, and easy to read without losing key meaning, keeping the same language as the input."
            ),
            text.to_string(),
        ),
        AiQuickAction::Custom { instruction } => (
            format!(
                "{BASE_GUARD} Apply the user's exact instruction to the provided text and return ONLY the resulting text."
            ),
            if text.trim().is_empty() {
                instruction.trim().to_string()
            } else {
                format!(
                    "Instruction: {}\n\nText:\n{}",
                    instruction.trim(),
                    text
                )
            },
        ),
    }
}
