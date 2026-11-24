use crate::cipher::CipherEnvelope;
use crate::kdf::KdfParams;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const ROLE_OPERATIONAL_ADMIN: &str = "operational-admin";
pub const ROLE_RESELLER: &str = "reseller";
pub const ROLE_RELEASE_SIGNER: &str = "release-signer";
pub const ROLE_ROOT_SHARE: &str = "root-share";
pub const ROLE_BUYER: &str = "buyer";
pub const ROLE_MERCHANT: &str = "merchant";

/// On-disk key envelope matching `App\KeyVault\KeyEnvelope`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyEnvelope {
    pub format_version: u32,
    pub key_role: String,
    pub network_id: String,
    pub public_key: String,
    pub kdf: KdfParams,
    pub cipher: CipherEnvelope,
}

impl KeyEnvelope {
    /// Fields bound into the cipher via AAD, excluding nonce/ciphertext.
    pub fn aad_payload(&self) -> Value {
        json!({
            "format_version": self.format_version,
            "key_role": self.key_role,
            "network_id": self.network_id,
            "public_key": self.public_key,
            "kdf": self.kdf.to_value(),
        })
    }

    pub fn to_value(&self) -> Value {
        json!({
            "format_version": self.format_version,
            "key_role": self.key_role,
            "network_id": self.network_id,
            "public_key": self.public_key,
            "kdf": self.kdf.to_value(),
            "cipher": self.cipher.to_value(),
        })
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(&self.to_value())
    }

    pub fn from_json(json_str: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json_str)
    }
}
