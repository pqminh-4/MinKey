use std::sync::OnceLock;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;

use crate::actions::{AiQuickAction, build_prompt_pair};
use crate::credentials::load_api_key;

static SHARED_HTTP_CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();

fn http_client() -> Result<&'static reqwest::Client, AiError> {
    SHARED_HTTP_CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .timeout(Duration::from_secs(45))
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(|e| AiError::Network(e.clone()))
}

#[derive(Debug, Error)]
pub enum AiError {
    #[error("Thiếu API Key cho nhà cung cấp '{0}'. Hãy nhập và lưu API Key trong mục AI Inline Assistant.")]
    MissingApiKey(String),
    #[error("Không thể kết nối tới máy chủ AI: {0}")]
    Network(String),
    #[error("Máy chủ AI trả về lỗi ({status}): {detail}")]
    ApiStatus { status: u16, detail: String },
    #[error("Không đọc được nội dung phản hồi từ mô hình AI.")]
    EmptyResponse,
}

/// Request settings passed from the MinKey desktop app.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiRuntimeConfig {
    /// `"gemini_web"`, `"chatgpt_web"`, `"gemini_cli"`, `"codex_cli"`, `"gemini"`, `"openai"`, or `"ollama"`
    pub provider: String,
    pub model: String,
    pub endpoint_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiExecutionResult {
    pub output_text: String,
    pub elapsed_ms: u64,
    pub provider: String,
    pub model: String,
}

/// Executes an inline AI transformation action using the configured provider and securely stored API key.
pub async fn run_inline_action(
    cfg: &AiRuntimeConfig,
    action: &AiQuickAction,
    input_text: &str,
) -> Result<AiExecutionResult, AiError> {
    let (system_prompt, user_prompt) = build_prompt_pair(action, input_text);
    execute_raw_prompt(cfg, &system_prompt, &user_prompt).await
}

/// Verifies connectivity & API key validity with a lightweight ping request.
pub async fn test_provider_connection(cfg: &AiRuntimeConfig) -> Result<AiExecutionResult, AiError> {
    execute_raw_prompt(
        cfg,
        "Reply with exactly: OK",
        "Ping",
    )
    .await
}

async fn execute_raw_prompt(
    cfg: &AiRuntimeConfig,
    system_prompt: &str,
    user_prompt: &str,
) -> Result<AiExecutionResult, AiError> {
    let provider = cfg.provider.trim().to_ascii_lowercase();
    let model = cfg.model.trim().to_string();
    let started = Instant::now();

    let (output_text, resolved_model) = match provider.as_str() {
        "gemini_cli" => {
            return crate::cli_bridge::run_gemini_cli(&model, system_prompt, user_prompt).await;
        }
        "codex_cli" => {
            return crate::cli_bridge::run_codex_cli(&model, system_prompt, user_prompt).await;
        }
        "gemini_web" | "chatgpt_web" => {
            return Err(AiError::Network(
                "Chế độ Web Đăng nhập sử dụng Cửa sổ Web Companion trực tiếp.".to_string(),
            ));
        }
        "gemini" => {
            let client = http_client()?;
            let key = load_api_key(&provider)
                .map_err(|e| AiError::Network(e.to_string()))?
                .ok_or_else(|| AiError::MissingApiKey("Google Gemini".to_string()))?;
            let model_id = normalize_gemini_model(&model)?;
            let text = call_gemini(client, &key, &model_id, system_prompt, user_prompt).await?;
            (text, model_id)
        }
        "ollama" => {
            let client = http_client()?;
            let api_key = load_api_key(&provider).ok().flatten();
            let base = normalize_ollama_base(&cfg.endpoint_url);
            let model_id = if model.is_empty() || model.eq_ignore_ascii_case("default") {
                "qwen2.5:7b".to_string()
            } else {
                model
            };
            let text = call_openai_compatible(
                client,
                &base,
                api_key.as_deref(),
                &model_id,
                system_prompt,
                user_prompt,
            )
            .await?;
            (text, model_id)
        }
        "openai" => {
            let client = http_client()?;
            let key = load_api_key(&provider)
                .map_err(|e| AiError::Network(e.to_string()))?
                .ok_or_else(|| AiError::MissingApiKey("OpenAI / Compatible".to_string()))?;
            let base = normalize_openai_base(&cfg.endpoint_url, "https://api.openai.com/v1");
            let model_id = if model.is_empty() || model.eq_ignore_ascii_case("default") {
                "gpt-4o-mini".to_string()
            } else {
                model
            };
            let text = call_openai_compatible(
                client,
                &base,
                Some(&key),
                &model_id,
                system_prompt,
                user_prompt,
            )
            .await?;
            (text, model_id)
        }
        other => {
            return Err(AiError::Network(format!(
                "Nhà cung cấp AI không được hỗ trợ: '{other}'."
            )));
        }
    };

    let cleaned = sanitize_model_output(&output_text);
    if cleaned.is_empty() {
        return Err(AiError::EmptyResponse);
    }

    Ok(AiExecutionResult {
        output_text: cleaned,
        elapsed_ms: started.elapsed().as_millis() as u64,
        provider,
        model: resolved_model,
    })
}

fn normalize_gemini_model(raw: &str) -> Result<String, AiError> {
    let stripped = raw.trim().strip_prefix("models/").unwrap_or(raw.trim());
    let model_id = if stripped.is_empty() || stripped.eq_ignore_ascii_case("default") {
        "gemini-2.5-flash"
    } else {
        stripped
    };
    if !model_id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        return Err(AiError::Network(format!(
            "Tên model Gemini không hợp lệ: '{model_id}'."
        )));
    }
    Ok(model_id.to_string())
}

fn extract_gemini_text(body: &Value) -> Option<String> {
    let parts = body.pointer("/candidates/0/content/parts")?.as_array()?;
    let mut joined = String::new();
    for part in parts {
        // Skip internal Gemini 2.5 thinking / reasoning parts (`"thought": true`)
        if part.get("thought").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        if let Some(t) = part.get("text").and_then(Value::as_str) {
            joined.push_str(t);
        }
    }
    if joined.trim().is_empty() {
        None
    } else {
        Some(joined)
    }
}

fn extract_http_error_detail(raw_body: &str, fallback: &str) -> String {
    if let Ok(json_val) = serde_json::from_str::<Value>(raw_body)
        && let Some(msg) = json_val
            .pointer("/error/message")
            .and_then(Value::as_str)
            .or_else(|| json_val.get("error").and_then(Value::as_str))
            .or_else(|| json_val.get("message").and_then(Value::as_str))
    {
        let trimmed = msg.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    let snippet: String = raw_body.trim().chars().take(240).collect();
    if snippet.is_empty() {
        fallback.to_string()
    } else {
        snippet
    }
}

fn is_reasoning_model(model: &str) -> bool {
    let lower = model.trim().to_ascii_lowercase();
    let base = lower.rsplit('/').next().unwrap_or(&lower);
    base.starts_with("o1")
        || base.starts_with("o3")
        || base.starts_with("o4")
        || base.starts_with("gpt-5")
}

async fn call_gemini(
    client: &reqwest::Client,
    api_key: &str,
    model_id: &str,
    system_prompt: &str,
    user_prompt: &str,
) -> Result<String, AiError> {
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{model_id}:generateContent"
    );

    let payload = json!({
        "system_instruction": {
            "parts": [{ "text": system_prompt }]
        },
        "contents": [{
            "role": "user",
            "parts": [{ "text": user_prompt }]
        }],
        "generationConfig": {
            "temperature": 0.25
        }
    });

    let resp = client
        .post(&url)
        .header("x-goog-api-key", api_key)
        .json(&payload)
        .send()
        .await
        .map_err(|e| AiError::Network(e.to_string()))?;

    let status = resp.status();
    let raw_body = resp
        .text()
        .await
        .map_err(|e| AiError::Network(e.to_string()))?;

    if !status.is_success() {
        let detail = extract_http_error_detail(&raw_body, "Lỗi không xác định từ Gemini API");
        return Err(AiError::ApiStatus {
            status: status.as_u16(),
            detail,
        });
    }

    let body: Value = serde_json::from_str(&raw_body)
        .map_err(|e| AiError::Network(format!("Phản hồi Gemini không phải JSON hợp lệ: {e}")))?;

    extract_gemini_text(&body).ok_or(AiError::EmptyResponse)
}

async fn call_openai_compatible(
    client: &reqwest::Client,
    base_url: &str,
    api_key: Option<&str>,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
) -> Result<String, AiError> {
    let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    let mut payload = json!({
        "model": model,
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": user_prompt }
        ]
    });
    if !is_reasoning_model(model)
        && let Some(obj) = payload.as_object_mut()
    {
        obj.insert("temperature".to_string(), json!(0.25));
    }

    let mut req = client.post(&url).json(&payload);
    if let Some(key) = api_key
        && !key.trim().is_empty()
    {
        req = req.bearer_auth(key.trim());
    }

    let resp = req
        .send()
        .await
        .map_err(|e| AiError::Network(e.to_string()))?;

    let status = resp.status();
    let raw_body = resp
        .text()
        .await
        .map_err(|e| AiError::Network(e.to_string()))?;

    if !status.is_success() {
        let detail = extract_http_error_detail(&raw_body, "Lỗi từ OpenAI/Ollama endpoint");
        return Err(AiError::ApiStatus {
            status: status.as_u16(),
            detail,
        });
    }

    let body: Value = serde_json::from_str(&raw_body)
        .map_err(|e| AiError::Network(format!("Phản hồi API không phải JSON hợp lệ: {e}")))?;

    body.pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .ok_or(AiError::EmptyResponse)
}

fn normalize_openai_base(endpoint: &str, fallback: &str) -> String {
    let trimmed = endpoint.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        fallback.to_string()
    } else if let Some(prefix) = trimmed.strip_suffix("/chat/completions") {
        prefix.trim_end_matches('/').to_string()
    } else {
        trimmed.to_string()
    }
}

fn normalize_ollama_base(endpoint: &str) -> String {
    let base = normalize_openai_base(endpoint, "http://localhost:11434/v1");
    if base.ends_with("/v1") || base.contains("/v1/") {
        base
    } else {
        format!("{base}/v1")
    }
}

/// Strips accidental outer markdown code fences ONLY if the entire response is wrapped in a single fence.
pub fn sanitize_model_output(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(without_open) = trimmed.strip_prefix("```")
        && let Some(after_lang) = without_open.find('\n')
        && let Some(body) = without_open[after_lang + 1..].strip_suffix("```")
        && !body.contains("```")
    {
        return body.trim().to_string();
    }
    trimmed.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_prompt_builder_and_sanitizer() {
        let (sys, usr) = build_prompt_pair(
            &AiQuickAction::RestoreAccentsAndFix,
            "hom nay toi rat vui",
        );
        assert!(sys.contains("Vietnamese diacritics"));
        assert_eq!(usr, "hom nay toi rat vui");

        let fenced = "```text\nHôm nay tôi rất vui\n```";
        assert_eq!(sanitize_model_output(fenced), "Hôm nay tôi rất vui");

        // Multi-block markdown must NOT be corrupted by outer fence stripping
        let multi = "```rust\nlet a = 1;\n```\nGiải thích\n```rust\nlet b = 2;\n```";
        assert_eq!(sanitize_model_output(multi), multi);

        assert_eq!(
            normalize_openai_base("http://localhost:11434/v1/chat/completions", ""),
            "http://localhost:11434/v1"
        );
        assert_eq!(
            normalize_ollama_base("http://localhost:11434"),
            "http://localhost:11434/v1"
        );
        assert_eq!(
            normalize_gemini_model("models/gemini-2.5-flash").unwrap(),
            "gemini-2.5-flash"
        );

        let chatgpt_url = crate::cli_bridge::build_web_companion_url("chatgpt_web", "xin chào");
        assert!(chatgpt_url.starts_with("https://chatgpt.com/?q=xin%20ch"));
        let gemini_url = crate::cli_bridge::build_web_companion_url("gemini_web", "xin chào");
        assert_eq!(gemini_url, "https://gemini.google.com/app");
    }

    #[test]
    fn test_gemini_thinking_parts_and_http_error_parsing() {
        let thinking_resp = json!({
            "candidates": [{
                "content": {
                    "parts": [
                        { "thought": true, "text": "Let me analyze the Vietnamese tone marks..." },
                        { "text": "Hôm nay trời rất đẹp." }
                    ]
                }
            }]
        });
        assert_eq!(
            extract_gemini_text(&thinking_resp).as_deref(),
            Some("Hôm nay trời rất đẹp.")
        );

        let html_err = "<html><body>502 Bad Gateway</body></html>";
        assert!(extract_http_error_detail(html_err, "fallback").contains("502 Bad Gateway"));
        assert!(is_reasoning_model("o3-mini"));
        assert!(is_reasoning_model("openai/gpt-5"));
        assert!(!is_reasoning_model("gpt-4o-mini"));
    }

    #[test]
    fn test_cli_model_validation_blocks_injection() {
        use crate::cli_bridge::validate_cli_model_arg;
        assert_eq!(validate_cli_model_arg("default").unwrap(), None);
        assert_eq!(
            validate_cli_model_arg("gemini-2.5-flash").unwrap(),
            Some("gemini-2.5-flash")
        );
        assert!(validate_cli_model_arg("gpt-4o & calc.exe").is_err());
        assert!(validate_cli_model_arg("model|whoami").is_err());
        assert!(validate_cli_model_arg("%APPDATA%").is_err());
    }
}
