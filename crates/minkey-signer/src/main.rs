use std::env;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use minisign::{SecretKey, SecretKeyBox};

const UNTRUSTED_COMMENT: &str = "signature from MinKey Ed25519 release signer";

fn main() -> ExitCode {
    match run_cli(env::args().skip(1).collect()) {
        Ok(msg) => {
            println!("{msg}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("minkey-signer error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run_cli(args: Vec<String>) -> Result<String, String> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help" | "help") {
        return Ok(usage_text().to_string());
    }
    if args[0] != "sign" {
        return Err(format!(
            "Unsupported subcommand '{}'.\n{}",
            args[0],
            usage_text()
        ));
    }

    let mut file_path: Option<PathBuf> = None;
    let mut app_version: Option<String> = None;
    let mut output_sig: Option<PathBuf> = None;
    let mut idx = 1usize;

    while idx < args.len() {
        match args[idx].as_str() {
            "--app-version" | "-v" => {
                idx += 1;
                let val = args
                    .get(idx)
                    .ok_or_else(|| "Missing value after --app-version".to_string())?;
                app_version = Some(val.clone());
            }
            "--output" | "-o" => {
                idx += 1;
                let val = args
                    .get(idx)
                    .ok_or_else(|| "Missing value after --output".to_string())?;
                output_sig = Some(PathBuf::from(val));
            }
            flag if flag.starts_with('-') => {
                return Err(format!("Unknown flag '{flag}'.\n{}", usage_text()));
            }
            positional => {
                if file_path.is_some() {
                    return Err(format!("Unexpected extra argument '{positional}'."));
                }
                file_path = Some(PathBuf::from(positional));
            }
        }
        idx += 1;
    }

    let artifact_path =
        file_path.ok_or_else(|| format!("Missing artifact file path.\n{}", usage_text()))?;
    let version = app_version
        .ok_or_else(|| format!("Missing required --app-version <ver>.\n{}", usage_text()))?;

    let raw_key_env = env::var("TAURI_SIGNING_PRIVATE_KEY").map_err(|_| {
        "Environment variable TAURI_SIGNING_PRIVATE_KEY is not set.".to_string()
    })?;
    let password_env = env::var("TAURI_SIGNING_PRIVATE_KEY_PASSWORD").ok();

    let sig_b64 = sign_file_to_base64(
        &artifact_path,
        &version,
        &raw_key_env,
        password_env.as_deref(),
    )?;

    let sig_path = output_sig.unwrap_or_else(|| {
        let mut s = artifact_path.as_os_str().to_os_string();
        s.push(".sig");
        PathBuf::from(s)
    });
    fs::write(&sig_path, format!("{sig_b64}\n")).map_err(|e| {
        format!(
            "Failed to write signature file '{}': {e}",
            sig_path.display()
        )
    })?;

    Ok(format!(
        "Signed '{}' -> '{}' (Ed25519, v{})",
        artifact_path.display(),
        sig_path.display(),
        normalize_version(&version)
    ))
}

fn usage_text() -> &'static str {
    "Usage: minkey-signer sign <artifact_path> --app-version <version> [--output <sig_path>]\n\
     Env: TAURI_SIGNING_PRIVATE_KEY (raw, base64, or key file path), TAURI_SIGNING_PRIVATE_KEY_PASSWORD (optional)"
}

fn normalize_version(raw: &str) -> String {
    raw.trim()
        .trim_start_matches(['v', 'V'])
        .trim()
        .to_string()
}

/// Resolves a Tauri/minisign private key supplied as inline text, Base64-encoded text, or a file path.
fn resolve_secret_key_text(raw_input: &str) -> Result<String, String> {
    let trimmed = raw_input.trim();
    if trimmed.is_empty() {
        return Err("TAURI_SIGNING_PRIVATE_KEY is empty.".to_string());
    }
    if trimmed.starts_with("untrusted comment:") {
        return Ok(trimmed.to_string());
    }
    if !trimmed.contains('\n') && Path::new(trimmed).is_file() {
        let content = fs::read_to_string(trimmed)
            .map_err(|e| format!("Failed to read signing key file: {e}"))?;
        let inner = content.trim();
        if inner.starts_with("untrusted comment:") {
            return Ok(inner.to_string());
        }
        if let Some(decoded) = base64_decode_to_utf8(inner)
            && decoded.trim_start().starts_with("untrusted comment:")
        {
            return Ok(decoded.trim().to_string());
        }
        return Err("Signing key file does not contain a valid minisign secret key.".to_string());
    }
    if let Some(decoded) = base64_decode_to_utf8(trimmed)
        && decoded.trim_start().starts_with("untrusted comment:")
    {
        return Ok(decoded.trim().to_string());
    }
    Err("TAURI_SIGNING_PRIVATE_KEY is not a valid minisign secret key (raw, base64, or file path)."
        .to_string())
}

fn unlock_secret_key(sk_box_text: &str, password: Option<&str>) -> Result<SecretKey, String> {
    let non_empty_pw = password.filter(|p| !p.is_empty());
    if let Some(pw) = non_empty_pw {
        let sk_box = SecretKeyBox::from_string(sk_box_text)
            .map_err(|_| "Failed to parse minisign SecretKeyBox.".to_string())?;
        return sk_box
            .into_secret_key(Some(pw.to_string()))
            .map_err(|_| "Failed to unlock minisign secret key with provided password.".to_string());
    }

    // Try unencrypted secret key first, then fall back to encrypted key with empty passphrase.
    let sk_box = SecretKeyBox::from_string(sk_box_text)
        .map_err(|_| "Failed to parse minisign SecretKeyBox.".to_string())?;
    if let Ok(sk) = sk_box.into_unencrypted_secret_key() {
        return Ok(sk);
    }
    let sk_box_retry = SecretKeyBox::from_string(sk_box_text)
        .map_err(|_| "Failed to parse minisign SecretKeyBox.".to_string())?;
    sk_box_retry
        .into_secret_key(Some(String::new()))
        .map_err(|_| {
            "Secret key is password-protected; set TAURI_SIGNING_PRIVATE_KEY_PASSWORD.".to_string()
        })
}

fn build_trusted_comment(filename: &str, app_version: &str) -> Result<String, String> {
    let norm_ver = normalize_version(app_version);
    if norm_ver.is_empty() {
        return Err("Normalized app version cannot be empty.".to_string());
    }
    if filename.trim().is_empty() {
        return Err("Artifact filename cannot be empty.".to_string());
    }
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    Ok(format!("timestamp:{ts}\tfile:{filename}\tversion:{norm_ver}"))
}

fn sign_bytes_to_base64(
    payload: &[u8],
    canonical_filename: &str,
    app_version: &str,
    raw_key_input: &str,
    password: Option<&str>,
) -> Result<String, String> {
    let sk_text = resolve_secret_key_text(raw_key_input)?;
    let sk = unlock_secret_key(&sk_text, password)?;
    let trusted_comment = build_trusted_comment(canonical_filename, app_version)?;

    let sig_box = minisign::sign(
        None,
        &sk,
        Cursor::new(payload),
        Some(trusted_comment.as_str()),
        Some(UNTRUSTED_COMMENT),
    )
    .map_err(|e| format!("Ed25519 signing failed: {e}"))?;

    let raw_sig = sig_box.to_string();
    Ok(base64_encode(raw_sig.as_bytes()))
}

fn sign_file_to_base64(
    artifact_path: &Path,
    app_version: &str,
    raw_key_input: &str,
    password: Option<&str>,
) -> Result<String, String> {
    let canonical_filename = artifact_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| {
            format!(
                "Cannot extract UTF-8 filename from '{}'.",
                artifact_path.display()
            )
        })?;
    let payload = fs::read(artifact_path).map_err(|e| {
        format!(
            "Failed to read artifact '{}': {e}",
            artifact_path.display()
        )
    })?;
    sign_bytes_to_base64(&payload, canonical_filename, app_version, raw_key_input, password)
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut i = 0;
    while i < input.len() {
        let b0 = input[i];
        let b1 = if i + 1 < input.len() { input[i + 1] } else { 0 };
        let b2 = if i + 2 < input.len() { input[i + 2] } else { 0 };

        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if i + 1 < input.len() {
            out.push(TABLE[(((b1 & 0x0F) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if i + 2 < input.len() {
            out.push(TABLE[(b2 & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        i += 3;
    }
    out
}

fn base64_decode_to_utf8(input: &str) -> Option<String> {
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if clean.is_empty() || !clean.len().is_multiple_of(4) {
        return None;
    }
    let val = |b: u8| -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    for chunk in clean.as_chunks::<4>().0 {
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        out.push((a << 2) | (b >> 4));
        if chunk[2] != b'=' {
            let c = val(chunk[2])?;
            out.push((b << 4) | (c >> 2));
            if chunk[3] != b'=' {
                let d = val(chunk[3])?;
                out.push((c << 6) | d);
            }
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use minisign::{KeyAlgorithm, KeyPair};
    use minisign_verify::{PublicKey as VerifyPublicKey, Signature as VerifySignature};

    #[test]
    fn test_sign_and_verify_unencrypted_raw_and_base64_keys() {
        let kp = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519)
            .expect("generate unencrypted keypair");
        let sk_raw = kp
            .sk
            .to_box(None)
            .expect("serialize unencrypted sk")
            .to_string();
        let sk_b64 = base64_encode(sk_raw.as_bytes());
        let pk_box = kp.pk.to_box().expect("serialize pk").to_string();
        let pk_b64 = pk_box
            .lines()
            .nth(1)
            .expect("pubkey base64 line")
            .to_string();

        let payload = b"MinKey pure-Rust Ed25519 signed payload v0.6.2";
        let filename = "MinKey_0.6.2_x64-setup.exe";

        for key_repr in [&sk_raw, &sk_b64] {
            let sig_b64 =
                sign_bytes_to_base64(payload, filename, "v0.6.2", key_repr, None).expect("sign");
            let sig_text = base64_decode_to_utf8(&sig_b64).expect("base64 decode sig");
            let verify_pk = VerifyPublicKey::from_base64(&pk_b64).expect("parse verify pk");
            let verify_sig = VerifySignature::decode(&sig_text).expect("decode sig");

            verify_pk
                .verify(payload, &verify_sig, true)
                .expect("Ed25519 signature must verify");

            let fields: Vec<&str> = verify_sig.trusted_comment().split('\t').collect();
            assert!(fields.iter().any(|f| f.starts_with("timestamp:")));
            assert!(fields.contains(&"file:MinKey_0.6.2_x64-setup.exe"));
            assert!(fields.contains(&"version:0.6.2"));
        }
    }

    #[test]
    fn test_sign_and_verify_password_encrypted_key() {
        let pw = "minkey-test-secret-pass";
        let kp = KeyPair::generate_encrypted_keypair(KeyAlgorithm::Ed25519, Some(pw.to_string()))
            .expect("generate encrypted keypair");
        let sk_raw = kp
            .sk
            .to_box(None)
            .expect("serialize encrypted sk")
            .to_string();
        let sk_b64 = base64_encode(sk_raw.as_bytes());
        let pk_box = kp.pk.to_box().expect("serialize pk").to_string();
        let pk_b64 = pk_box.lines().nth(1).expect("pk line").to_string();

        // Missing password must fail cleanly without leaking secret key text
        let err = sign_bytes_to_base64(b"abc", "MinKey_0.6.2_x64_portable.exe", "0.6.2", &sk_b64, None)
            .expect_err("must fail without password");
        assert!(err.contains("password"));

        let payload = b"MinKey portable encrypted-key test";
        let sig_b64 = sign_bytes_to_base64(
            payload,
            "MinKey_0.6.2_x64_portable.exe",
            "0.6.2",
            &sk_b64,
            Some(pw),
        )
        .expect("sign with password");
        let sig_text = base64_decode_to_utf8(&sig_b64).expect("decode sig");
        let verify_pk = VerifyPublicKey::from_base64(&pk_b64).expect("parse pk");
        let verify_sig = VerifySignature::decode(&sig_text).expect("decode sig");
        verify_pk
            .verify(payload, &verify_sig, true)
            .expect("verify encrypted-key signature");
    }

    #[test]
    fn test_base64_roundtrip() {
        for sample in [b"".as_slice(), b"a", b"ab", b"abc", b"MinKey Ed25519!\nline2"] {
            let enc = base64_encode(sample);
            if sample.is_empty() {
                assert!(enc.is_empty());
            } else {
                let dec = base64_decode_to_utf8(&enc).expect("decode");
                assert_eq!(dec.as_bytes(), sample);
            }
        }
    }
}
