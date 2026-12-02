use thiserror::Error;

const SERVICE_NAME: &str = "vn.minkey.ai";

#[derive(Debug, Error)]
pub enum CredentialError {
    #[error("Không thể truy cập Windows Credential Manager: {0}")]
    Keyring(String),
}

fn normalize_account(provider: &str) -> String {
    format!("api_key_{}", provider.trim().to_ascii_lowercase())
}

/// Securely stores an API key inside Windows Credential Manager (`CredWriteW`).
pub fn save_api_key(provider: &str, secret: &str) -> Result<(), CredentialError> {
    let trimmed = secret.trim();
    if trimmed.is_empty() {
        return delete_api_key(provider);
    }
    let entry = keyring::Entry::new(SERVICE_NAME, &normalize_account(provider))
        .map_err(|e| CredentialError::Keyring(e.to_string()))?;
    entry
        .set_password(trimmed)
        .map_err(|e| CredentialError::Keyring(e.to_string()))
}

/// Retrieves an API key from Windows Credential Manager (`CredReadW`), returning `Ok(None)` if not set.
pub fn load_api_key(provider: &str) -> Result<Option<String>, CredentialError> {
    let entry = keyring::Entry::new(SERVICE_NAME, &normalize_account(provider))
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
    let entry = keyring::Entry::new(SERVICE_NAME, &normalize_account(provider))
        .map_err(|e| CredentialError::Keyring(e.to_string()))?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(CredentialError::Keyring(e.to_string())),
    }
}
