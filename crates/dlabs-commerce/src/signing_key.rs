use crate::error::CommerceError;
use std::fmt::Debug;

/// Signing key abstraction matching `App\Commerce\SigningKey`.
pub trait SigningKey: Debug + Send + Sync {
    fn sign(&self, bytes: &[u8]) -> Result<String, CommerceError>;
    fn public_key(&self) -> &str;
}

/// Simple in-memory signing key with seed
#[derive(Debug, Clone)]
pub struct MemorySigningKey {
    pubkey: String,
    seed_hex: String,
}

impl MemorySigningKey {
    pub fn from_seed(seed_hex: &str) -> Result<Self, CommerceError> {
        let (pubkey, _) = dlabs_licensing::Canonical::keypair_from_seed(seed_hex)?;
        Ok(Self {
            pubkey,
            seed_hex: seed_hex.to_string(),
        })
    }
}

impl SigningKey for MemorySigningKey {
    fn sign(&self, bytes: &[u8]) -> Result<String, CommerceError> {
        dlabs_licensing::Canonical::sign(bytes, &self.seed_hex).map_err(CommerceError::Canonical)
    }

    fn public_key(&self) -> &str {
        &self.pubkey
    }
}
