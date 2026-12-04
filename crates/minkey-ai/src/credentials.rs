use thiserror::Error;

const SERVICE_NAME: &str = "vn.minkey.ai";
const MAX_API_KEY_BYTES: usize = 2048;

#[derive(Debug, Error)]
pub enum CredentialError {
    #[error("Không thể truy cập Windows Credential Manager: {0}")]
    Keyring(String),
    #[error("Nhà cung cấp API Key không hợp lệ: '{0}'.")]
    InvalidProvider(String),
    #[error("API Key vượt quá độ dài tối đa cho phép (2048 byte).")]
    SecretTooLong,
}

fn normalize_account(provider: &str) -> Result<String, CredentialError> {
    let norm = provider.trim().to_ascii_lowercase();
    match norm.as_str() {
        "gemini" | "openai" | "ollama" => Ok(format!("api_key_{norm}")),
        _ => Err(CredentialError::InvalidProvider(norm)),
    }
}

/// Securely stores an API key inside Windows Credential Manager (`CredWriteW`).
pub fn save_api_key(provider: &str, secret: &str) -> Result<(), CredentialError> {
    let account = normalize_account(provider)?;
    let trimmed = secret.trim();
    if trimmed.is_empty() {
        return delete_api_key(provider);
    }
    if trimmed.len() > MAX_API_KEY_BYTES {
        return Err(CredentialError::SecretTooLong);
    }
    let entry = keyring::Entry::new(SERVICE_NAME, &account)
        .map_err(|e| CredentialError::Keyring(e.to_string()))?;
    entry
        .set_password(trimmed)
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
