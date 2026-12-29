pub mod chars;
pub mod config;
pub mod encodings;
pub mod engine;
pub mod input_methods;
pub mod phonotactics;
pub mod snippets;
pub mod syllable;

pub use chars::{BaseVowel, Tone, VnLetter, VowelMod, strip_diacritics};
pub use config::{Charset, CustomKeymap, EngineConfig, InputMethod, ToneStyle};
pub use encodings::{
    TextCaseTransform, apply_case_transform, convert_rtf_stream, convert_text,
    decode_charset_to_utf8, detect_charset, encode_utf8_to_charset,
};
pub use engine::{Engine, KeyAction, ProcessResult};
pub use phonotactics::{ValidationStatus, validate_complete_word, validate_in_progress};
pub use snippets::{ExpandedSnippet, SnippetContext, SnippetEntry, SnippetStore};
pub use syllable::{SyllableBreakdown, breakdown_syllable, find_tone_target_index};
