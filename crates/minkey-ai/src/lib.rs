pub mod actions;
pub mod cli_bridge;
pub mod credentials;
pub mod provider;

pub use actions::{AiQuickAction, build_prompt_pair};
pub use cli_bridge::{
    CliLoginStatus, build_web_companion_prompt, build_web_companion_url, detect_cli_status,
    encode_powershell_command, launch_cli_login_terminal, run_codex_cli, run_gemini_cli,
    url_encode_query, validate_cli_model_arg,
};
pub use credentials::{CredentialError, delete_api_key, has_api_key, load_api_key, save_api_key};
pub use provider::{
    AiError, AiExecutionResult, AiRuntimeConfig, run_inline_action, sanitize_model_output,
    test_provider_connection, validate_ai_endpoint_url,
};
