use crate::error::KeyVaultError;
use dlabs_licensing::Canonical;

/// Holds the unlocked ed25519 secret seed in process memory only matching `App\KeyVault\UnlockedKey`.
#[derive(Debug, Clone)]
pub struct UnlockedKey {
    pub key_role: String,
    pub public_key_hex: String,
    secret_seed_hex: String,
    pub unlocked_at: i64,
}

impl UnlockedKey {
    pub fn new(
        key_role: String,
        public_key_hex: String,
        secret_seed_hex: String,
        unlocked_at: i64,
    ) -> Self {
        Self {
            key_role,
            public_key_hex,
            secret_seed_hex,
            unlocked_at,
        }
    }

    pub fn seed_hex(&self) -> &str {
        &self.secret_seed_hex
    }

    pub fn public_key(&self) -> &str {
        &self.public_key_hex
    }

    pub fn sign(&self, bytes: &[u8]) -> Result<String, KeyVaultError> {
        Canonical::sign(bytes, &self.secret_seed_hex).map_err(KeyVaultError::Canonical)
    }
}
