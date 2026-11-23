use thiserror::Error;

#[derive(Debug, Error)]
pub enum CryptoError {
    #[error("Invalid key: {0}")]
    InvalidKey(String),

    #[error("Base64 decode error: {0}")]
    Base64(#[from] base64::DecodeError),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Decryption failed: invalid ciphertext, padding, or corrupt payload")]
    DecryptionFailed,

    #[error("MAC mismatch: message authentication failed across all available keys")]
    MacMismatch,

    #[error("Invalid payload format: {0}")]
    InvalidPayload(String),

    #[error("Bcrypt error: {0}")]
    Bcrypt(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}
