use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const ALGORITHM: &str = "xchacha20-poly1305";
pub const NONCE_BYTES: usize = 24;

/// XChaCha20-Poly1305 cipher envelope matching `App\KeyVault\CipherEnvelope`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CipherEnvelope {
    pub algorithm: String,
    pub nonce: String,
    pub ciphertext: String,
}

impl CipherEnvelope {
    pub fn new(nonce_hex: String, ciphertext_hex: String) -> Self {
        Self {
            algorithm: ALGORITHM.to_string(),
            nonce: nonce_hex,
            ciphertext: ciphertext_hex,
        }
    }

    pub fn to_value(&self) -> Value {
        json!({
            "algorithm": self.algorithm,
            "nonce": self.nonce,
            "ciphertext": self.ciphertext,
        })
    }
}
