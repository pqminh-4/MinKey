use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;

use crate::actions::{AiQuickAction, build_prompt_pair};
use crate::credentials::load_api_key;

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
    /// `"gemini"`, `"openai"`, or `"ollama"`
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

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(45))
        .build()
        .map_err(|e| AiError::Network(e.to_string()))?;

    let api_key = load_api_key(&provider).ok().flatten();

    let output_text = match provider.as_str() {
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
            let key = api_key.ok_or_else(|| AiError::MissingApiKey("Google Gemini".to_string()))?;
            call_gemini(&client, &key, &model, system_prompt, user_prompt).await?
        }
        "ollama" => {
            let base = normalize_openai_base(&cfg.endpoint_url, "http://localhost:11434/v1");
            call_openai_compatible(&client, &base, api_key.as_deref(), &model, system_prompt, user_prompt).await?
        }
        _ => {
            // `"openai"` / OpenRouter / custom OpenAI-compatible gateway
            let key = api_key.ok_or_else(|| AiError::MissingApiKey("OpenAI / Compatible".to_string()))?;
            let base = if cfg.endpoint_url.trim().is_empty()
                || cfg.endpoint_url.contains("localhost:11434")
            {
                "https://api.openai.com/v1".to_string()
            } else {
                normalize_openai_base(&cfg.endpoint_url, "https://api.openai.com/v1")
            };
            call_openai_compatible(&client, &base, Some(&key), &model, system_prompt, user_prompt).await?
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
        model,
    })
}

async fn call_gemini(
    client: &reqwest::Client,
    api_key: &str,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
) -> Result<String, AiError> {
    let model_id = if model.is_empty() {
        "gemini-2.5-flash"
    } else {
        model
    };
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
    let body: Value = resp
        .json()
        .await
        .map_err(|e| AiError::Network(e.to_string()))?;

    if !status.is_success() {
        let detail = body
            .pointer("/error/message")
            .and_then(Value::as_str)
            .unwrap_or("Lỗi không xác định từ Gemini API")
            .to_string();
        return Err(AiError::ApiStatus {
            status: status.as_u16(),
            detail,
        });
    }

    body.pointer("/candidates/0/content/parts/0/text")
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .ok_or(AiError::EmptyResponse)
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
    let payload = json!({
        "model": model,
        "temperature": 0.25,
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": user_prompt }
        ]
    });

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
    let body: Value = resp
        .json()
        .await
        .map_err(|e| AiError::Network(e.to_string()))?;

    if !status.is_success() {
        let detail = body
            .pointer("/error/message")
            .and_then(Value::as_str)
            .unwrap_or("Lỗi từ OpenAI/Ollama endpoint")
            .to_string();
        return Err(AiError::ApiStatus {
            status: status.as_u16(),
            detail,
        });
    }

    body.pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .ok_or(AiError::EmptyResponse)
}

fn normalize_openai_base(endpoint: &str, fallback: &str) -> String {
    let trimmed = endpoint.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        fallback.to_string()
    } else if trimmed.ends_with("/chat/completions") {
        trimmed.trim_end_matches("/chat/completions").to_string()
    } else {
        trimmed.to_string()
    }
}

/// Strips accidental outer markdown code fences if a local LLM wraps its response.
pub fn sanitize_model_output(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(without_open) = trimmed.strip_prefix("```")
        && let Some(after_lang) = without_open.find('\n')
        && let Some(body) = without_open[after_lang + 1..].strip_suffix("```")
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
        assert_eq!(
            normalize_openai_base("http://localhost:11434/v1/chat/completions", ""),
            "http://localhost:11434/v1"
        );

        let chatgpt_url = crate::cli_bridge::build_web_companion_url("chatgpt_web", "xin chào");
        assert!(chatgpt_url.starts_with("https://chatgpt.com/?q=xin%20ch"));
        let gemini_url = crate::cli_bridge::build_web_companion_url("gemini_web", "xin chào");
        assert_eq!(gemini_url, "https://gemini.google.com/app");
    }
}
