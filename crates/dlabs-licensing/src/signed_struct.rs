use crate::canonical::{Canonical, CanonicalError};
use crate::domain_separation;
use serde_json::Value;

/// Base trait for signed structs matching `App\Licensing\SignedStruct`.
pub trait SignedStruct {
    fn object_type(&self) -> &'static str;

    /// Returns signed payload as JSON Value without signature fields.
    fn payload(&self) -> Result<Value, CanonicalError>;

    fn content_hash(&self) -> Result<String, CanonicalError> {
        let canonical_str = Canonical::encode(&self.payload()?)?;
        Ok(Canonical::sha256_hex(canonical_str.as_bytes()))
    }

    fn signing_bytes(&self) -> Result<Vec<u8>, CanonicalError> {
        Canonical::signing_bytes(domain_separation::TAG, self.object_type(), &self.payload()?)
    }

    fn sign_with(&self, secret_seed_hex: &str) -> Result<String, CanonicalError> {
        Canonical::sign(&self.signing_bytes()?, secret_seed_hex)
    }

    fn signature_valid_for(&self, signature_hex: &str, public_key_hex: &str) -> bool {
        match self.signing_bytes() {
            Ok(bytes) => Canonical::verify(&bytes, signature_hex, public_key_hex),
            Err(_) => false,
        }
    }
}
