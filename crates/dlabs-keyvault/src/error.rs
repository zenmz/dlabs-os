use thiserror::Error;

#[derive(Debug, Error)]
pub enum KeyVaultError {
    #[error("Failed to open envelope: wrong passphrase/machine-id or corrupt file.")]
    DecryptionFailed,

    #[error("Decrypted public key does not match the envelope: corrupt or tampered file.")]
    PublicKeyMismatch,

    #[error("Invalid hex data: {0}")]
    Hex(#[from] hex::FromHexError),

    #[error("KDF error: {0}")]
    Kdf(String),

    #[error("AEAD error: {0}")]
    Aead(String),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Licensing canonical error: {0}")]
    Canonical(#[from] dlabs_licensing::CanonicalError),

    #[error("Too many failed attempts; try again in {seconds} seconds.")]
    Throttled { seconds: i64 },

    #[error("Vault error: {0}")]
    Vault(String),
}
