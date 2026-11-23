use aes::Aes256;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use hmac::{Hmac, Mac};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use subtle::ConstantTimeEq;

use crate::error::CryptoError;

type Aes256CbcEnc = cbc::Encryptor<Aes256>;
type Aes256CbcDec = cbc::Decryptor<Aes256>;
type HmacSha256 = Hmac<Sha256>;

const KEY_LEN: usize = 32;
const IV_LEN: usize = 16;

/// Parsed 32-byte encryption key.
#[derive(Clone, PartialEq, Eq)]
pub struct Key([u8; KEY_LEN]);

impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Key([REDACTED])")
    }
}

impl Key {
    /// Creates a key from a raw 32-byte array.
    pub fn from_bytes(bytes: [u8; KEY_LEN]) -> Self {
        Self(bytes)
    }

    /// Parses a key from a string representation.
    /// Supports `base64:<data>` or raw 32-byte string.
    pub fn parse(key_str: &str) -> Result<Self, CryptoError> {
        let trimmed = key_str.trim();
        let bytes = if let Some(b64) = trimmed.strip_prefix("base64:") {
            BASE64.decode(b64.trim())?
        } else {
            trimmed.as_bytes().to_vec()
        };

        if bytes.len() != KEY_LEN {
            return Err(CryptoError::InvalidKey(format!(
                "Key must be 32 bytes (256 bits), got {} bytes",
                bytes.len()
            )));
        }

        let mut key_arr = [0u8; KEY_LEN];
        key_arr.copy_from_slice(&bytes);
        Ok(Self(key_arr))
    }

    pub fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }
}

/// JSON payload structure serialized into Laravel's encryption envelope.
#[derive(Debug, Serialize, Deserialize)]
struct EncryptedPayload {
    iv: String,
    value: String,
    mac: String,
    #[serde(default)]
    tag: String,
}

/// Laravel-compatible AES-256-CBC Encrypter with HMAC-SHA256 authentication.
#[derive(Debug, Clone)]
pub struct Encrypter {
    primary_key: Key,
    previous_keys: Vec<Key>,
}

impl Encrypter {
    /// Creates a new encrypter with a primary key and optional fallback keys.
    pub fn new(primary_key: Key, previous_keys: Vec<Key>) -> Self {
        Self {
            primary_key,
            previous_keys,
        }
    }

    /// Initializes an encrypter from environment strings (e.g. `APP_KEY` and `APP_PREVIOUS_KEYS`).
    pub fn from_env(
        app_key_str: &str,
        previous_keys_str: Option<&str>,
    ) -> Result<Self, CryptoError> {
        let primary_key = Key::parse(app_key_str)?;
        let mut previous_keys = Vec::new();

        if let Some(prev) = previous_keys_str {
            for part in prev.split(',') {
                let trimmed = part.trim();
                if !trimmed.is_empty() {
                    previous_keys.push(Key::parse(trimmed)?);
                }
            }
        }

        Ok(Self::new(primary_key, previous_keys))
    }

    /// Encrypts a string without PHP serialization (identical to Laravel's `Crypt::encryptString`).
    pub fn encrypt_string(&self, plaintext: &str) -> Result<String, CryptoError> {
        self.encrypt_raw(plaintext.as_bytes())
    }

    /// Encrypts raw bytes into Laravel's base64-encoded JSON envelope.
    pub fn encrypt_raw(&self, plaintext: &[u8]) -> Result<String, CryptoError> {
        let mut iv = [0u8; IV_LEN];
        rand::rng().fill_bytes(&mut iv);

        let encryptor = Aes256CbcEnc::new(self.primary_key.as_bytes().into(), (&iv).into());
        let ciphertext = encryptor.encrypt_padded_vec_mut::<Pkcs7>(plaintext);

        let iv_b64 = BASE64.encode(iv);
        let value_b64 = BASE64.encode(&ciphertext);

        let mac = compute_mac(self.primary_key.as_bytes(), &iv_b64, &value_b64)?;

        let payload = EncryptedPayload {
            iv: iv_b64,
            value: value_b64,
            mac,
            tag: String::new(),
        };

        let json_bytes = serde_json::to_vec(&payload)?;
        Ok(BASE64.encode(json_bytes))
    }

    /// Decrypts a Laravel-encrypted envelope into a UTF-8 string.
    /// Handles both raw string encryptions and legacy PHP serialized scalars.
    pub fn decrypt_string(&self, payload_str: &str) -> Result<String, CryptoError> {
        let raw_bytes = self.decrypt_raw(payload_str)?;
        detect_and_strip_serialized_scalar(&raw_bytes)
    }

    /// Decrypts a Laravel-encrypted envelope into raw decrypted bytes.
    pub fn decrypt_raw(&self, payload_str: &str) -> Result<Vec<u8>, CryptoError> {
        let json_bytes = BASE64.decode(payload_str.trim().as_bytes())?;
        let payload: EncryptedPayload = serde_json::from_slice(&json_bytes)?;

        let iv = BASE64.decode(&payload.iv)?;
        if iv.len() != IV_LEN {
            return Err(CryptoError::InvalidPayload(format!(
                "Expected IV length {}, got {}",
                IV_LEN,
                iv.len()
            )));
        }

        let ciphertext = BASE64.decode(&payload.value)?;

        // Try primary key first, then fallback to previous keys
        let all_keys = std::iter::once(&self.primary_key).chain(self.previous_keys.iter());

        for key in all_keys {
            let expected_mac = compute_mac(key.as_bytes(), &payload.iv, &payload.value)?;
            if constant_time_eq(&expected_mac, &payload.mac) {
                let iv_arr: &[u8; IV_LEN] = iv
                    .as_slice()
                    .try_into()
                    .map_err(|_| CryptoError::DecryptionFailed)?;
                let decryptor = Aes256CbcDec::new(key.as_bytes().into(), iv_arr.into());
                let plaintext = decryptor
                    .decrypt_padded_vec_mut::<Pkcs7>(&ciphertext)
                    .map_err(|_| CryptoError::DecryptionFailed)?;
                return Ok(plaintext);
            }
        }

        Err(CryptoError::MacMismatch)
    }
}

fn compute_mac(key: &[u8; KEY_LEN], iv_b64: &str, value_b64: &str) -> Result<String, CryptoError> {
    let mut mac = HmacSha256::new_from_slice(key)
        .map_err(|_| CryptoError::InvalidKey("Invalid HMAC key length".to_string()))?;
    mac.update(iv_b64.as_bytes());
    mac.update(value_b64.as_bytes());
    let result = mac.finalize().into_bytes();
    Ok(hex::encode(result))
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.as_bytes().ct_eq(b.as_bytes()).unwrap_u8() == 1
}

/// Detects and extracts PHP serialized scalars (e.g. `s:5:"hello";`, `i:123;`, `b:1;`, `N;`).
/// If not serialized or already a plain string/JSON, returns the UTF-8 string as-is.
fn detect_and_strip_serialized_scalar(bytes: &[u8]) -> Result<String, CryptoError> {
    let s = String::from_utf8(bytes.to_vec()).map_err(|_| CryptoError::DecryptionFailed)?;

    // Check PHP string serialization: s:<len>:"<content>";
    if s.starts_with("s:")
        && s.ends_with("\";")
        && let Some(first_quote) = s.find(":\"")
    {
        let content = &s[first_quote + 2..s.len() - 2];
        return Ok(content.to_string());
    }

    // Check PHP integer: i:<number>;
    if s.starts_with("i:") && s.ends_with(';') {
        let num_str = &s[2..s.len() - 1];
        if num_str.chars().all(|c| c.is_ascii_digit() || c == '-') {
            return Ok(num_str.to_string());
        }
    }

    // Check PHP boolean: b:1; or b:0;
    if s == "b:1;" {
        return Ok("true".to_string());
    }
    if s == "b:0;" {
        return Ok("false".to_string());
    }

    // Check PHP null: N;
    if s == "N;" {
        return Ok(String::new());
    }

    Ok(s)
}
