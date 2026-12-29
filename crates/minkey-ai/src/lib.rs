pub mod actions;
pub mod cli_bridge;
pub mod credentials;
pub mod provider;

pub use actions::{AiQuickAction, build_prompt_pair};
pub use cli_bridge::{
    CliLoginStatus, build_web_companion_prompt, build_web_companion_prompt_localized,
    build_web_companion_url, build_web_companion_url_with_options, detect_cli_status,
    encode_powershell_command, format_cmd_c_raw_args, launch_cli_login_terminal,
    launch_cli_login_terminal_localized, run_codex_cli, run_codex_cli_cancellable, run_gemini_cli,
    run_gemini_cli_cancellable, url_encode_query, validate_cli_model_arg,
};
pub use credentials::{
    CredentialError, delete_api_key, has_api_key, load_api_key, purge_all_api_keys, save_api_key,
};
pub use provider::{
    AiError, AiExecutionResult, AiRuntimeConfig, CancelToken, list_ollama_models,
    parse_ollama_tags_json, run_inline_action, run_inline_action_cancellable,
    run_inline_action_streaming, run_inline_action_streaming_cancellable, sanitize_model_output,
    test_provider_connection, validate_ai_endpoint_url,
};
