use thiserror::Error;

const SERVICE_NAME: &str = "vn.minkey.ai";
const MAX_API_KEY_BYTES: usize = 2048;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum CredentialError {
    #[error("Không thể truy cập Windows Credential Manager: {0}")]
    Keyring(String),
    #[error("Nhà cung cấp API Key không hợp lệ: '{0}'.")]
    InvalidProvider(String),
    #[error("API Key vượt quá độ dài tối đa cho phép (2048 byte).")]
    SecretTooLong,
    #[error("API Key chứa ký tự điều khiển hoặc xuống dòng không hợp lệ.")]
    InvalidCharacters,
}

impl CredentialError {
    pub fn to_localized_string(&self, is_vi: bool) -> String {
        if is_vi {
            return self.to_string();
        }
        match self {
            Self::Keyring(msg) => format!("Cannot access Windows Credential Manager: {msg}"),
            Self::InvalidProvider(p) => format!("Invalid API key provider: '{p}'."),
            Self::SecretTooLong => "API key exceeds maximum allowed length (2048 bytes).".to_string(),
            Self::InvalidCharacters => {
                "API key contains invalid control characters or line breaks.".to_string()
            }
        }
    }
}

fn normalize_account(provider: &str) -> Result<String, CredentialError> {
    let norm = provider.trim().to_ascii_lowercase();
    match norm.as_str() {
        "gemini" | "openai" | "ollama" => Ok(format!("api_key_{norm}")),
        _ => Err(CredentialError::InvalidProvider(norm)),
    }
}

/// Validates and trims a raw API key input before storing in Windows Vault,
/// rejecting embedded CR/LF/NUL or ASCII control bytes (prevents HTTP header injection).
pub fn validate_api_key_input(secret: &str) -> Result<Option<&str>, CredentialError> {
    let trimmed = secret.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.len() > MAX_API_KEY_BYTES {
        return Err(CredentialError::SecretTooLong);
    }
    if trimmed.bytes().any(|b| b < 0x21 || b == 0x7F) {
        return Err(CredentialError::InvalidCharacters);
    }
    Ok(Some(trimmed))
}

/// Securely stores an API key inside Windows Credential Manager (`CredWriteW`).
pub fn save_api_key(provider: &str, secret: &str) -> Result<(), CredentialError> {
    let account = normalize_account(provider)?;
    let Some(validated) = validate_api_key_input(secret)? else {
        return delete_api_key(provider);
    };
    let entry = keyring::Entry::new(SERVICE_NAME, &account)
        .map_err(|e| CredentialError::Keyring(e.to_string()))?;
    entry
        .set_password(validated)
        .map_err(|e| CredentialError::Keyring(e.to_string()))
}

/// Retrieves an API key from Windows Credential Manager (`CredReadW`), returning `Ok(None)` if not set.
pub fn load_api_key(provider: &str) -> Result<Option<String>, CredentialError> {
    let account = normalize_account(provider)?;
    let entry = keyring::Entry::new(SERVICE_NAME, &account)
        .map_err(|e| CredentialError::Keyring(e.to_string()))?;
    match entry.get_password() {
        Ok(pw) if !pw.trim().is_empty() => Ok(Some(pw)),
        Ok(_) => Ok(None),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(CredentialError::Keyring(e.to_string())),
    }
}

/// Checks whether a non-empty API key is currently stored for `provider`.
pub fn has_api_key(provider: &str) -> bool {
    matches!(load_api_key(provider), Ok(Some(_)))
}

/// Deletes a stored API key from Windows Credential Manager (`CredDeleteW`).
pub fn delete_api_key(provider: &str) -> Result<(), CredentialError> {
    let account = normalize_account(provider)?;
    let entry = keyring::Entry::new(SERVICE_NAME, &account)
        .map_err(|e| CredentialError::Keyring(e.to_string()))?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(CredentialError::Keyring(e.to_string())),
    }
}

/// Removes all MinKey API keys (`gemini`, `openai`, `ollama`) directly via Windows Credential Manager
/// (`CredDeleteW`) — 100% OS-language independent (never parses localized `cmdkey` output, `P1-05`).
pub fn purge_all_api_keys() -> Result<usize, CredentialError> {
    let mut removed = 0usize;
    let mut last_err = None;
    for provider in ["gemini", "openai", "ollama"] {
        let had = has_api_key(provider);
        match delete_api_key(provider) {
            Ok(()) => {
                if had {
                    removed += 1;
                }
            }
            Err(e) => last_err = Some(e),
        }
    }
    if let Some(err) = last_err {
        Err(err)
    } else {
        Ok(removed)
    }
}
