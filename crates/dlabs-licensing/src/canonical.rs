use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;

#[derive(Debug, thiserror::Error)]
pub enum CanonicalError {
    #[error("Hex decode error: {0}")]
    Hex(#[from] hex::FromHexError),
    #[error("Invalid seed length: expected 32 bytes (64 hex characters), got {0} bytes")]
    InvalidSeedLength(usize),
    #[error("Invalid signature length: expected 64 bytes (128 hex characters), got {0} bytes")]
    InvalidSignatureLength(usize),
    #[error("Invalid public key length: expected 32 bytes (64 hex characters), got {0} bytes")]
    InvalidPublicKeyLength(usize),
    #[error("Invalid key bytes: {0}")]
    InvalidKey(#[from] ed25519_dalek::SignatureError),
    #[error("Unsupported value type for canonical encoding: {0}")]
    UnsupportedType(&'static str),
}

/// Canonical deterministic JSON encoder matching `App\Support\Canonical`.
pub struct Canonical;

impl Canonical {
    /// Deterministic serialization: object keys sorted lexicographically, lists in order, null preserved.
    pub fn encode(value: &Value) -> Result<String, CanonicalError> {
        let mut out = String::new();
        Self::encode_value(value, &mut out)?;
        Ok(out)
    }

    fn encode_value(value: &Value, out: &mut String) -> Result<(), CanonicalError> {
        match value {
            Value::Null => {
                out.push_str("null");
                Ok(())
            }
            Value::Bool(b) => {
                out.push_str(if *b { "true" } else { "false" });
                Ok(())
            }
            Value::Number(num) => {
                if let Some(i) = num.as_i64() {
                    let _ = write!(out, "{i}");
                } else if let Some(u) = num.as_u64() {
                    let _ = write!(out, "{u}");
                } else if let Some(f) = num.as_f64() {
                    let _ = write!(out, "{f}");
                } else {
                    out.push_str(&num.to_string());
                }
                Ok(())
            }
            Value::String(s) => {
                // In PHP json_encode($value, JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES):
                // serde_json::to_string does NOT escape forward slashes or unicode chars.
                let encoded = serde_json::to_string(s).map_err(|_| CanonicalError::UnsupportedType("string"))?;
                out.push_str(&encoded);
                Ok(())
            }
            Value::Array(arr) => {
                out.push('[');
                for (i, elem) in arr.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    Self::encode_value(elem, out)?;
                }
                out.push(']');
                Ok(())
            }
            Value::Object(map) => {
                // Sort keys by standard string comparison (SORT_STRING)
                let mut keys: Vec<&String> = map.keys().collect();
                keys.sort();

                out.push('{');
                for (i, key) in keys.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    let encoded_key = serde_json::to_string(key).map_err(|_| CanonicalError::UnsupportedType("key"))?;
                    out.push_str(&encoded_key);
                    out.push(':');
                    let val = map.get(*key).unwrap_or(&Value::Null);
                    Self::encode_value(val, out)?;
                }
                out.push('}');
                Ok(())
            }
        }
    }

    /// Calculate SHA-256 hash formatted as lowercase hex string.
    pub fn sha256_hex(bytes: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        hex::encode(hasher.finalize())
    }

    /// Construct canonical signing bytes:
    /// `TAG || object_type || "\0" || sha256_hex(canonical(payload))`
    pub fn signing_bytes(tag: &str, object_type: &str, payload: &Value) -> Result<Vec<u8>, CanonicalError> {
        let canonical_str = Self::encode(payload)?;
        let content_hash = Self::sha256_hex(canonical_str.as_bytes());

        let mut bytes = Vec::new();
        bytes.extend_from_slice(tag.as_bytes());
        bytes.extend_from_slice(object_type.as_bytes());
        bytes.push(0);
        bytes.extend_from_slice(content_hash.as_bytes());
        Ok(bytes)
    }

    /// Derives ed25519 public key hex and signing key from 32-byte hex seed.
    pub fn keypair_from_seed(secret_seed_hex: &str) -> Result<(String, SigningKey), CanonicalError> {
        let seed_bytes = hex::decode(secret_seed_hex)?;
        if seed_bytes.len() != 32 {
            return Err(CanonicalError::InvalidSeedLength(seed_bytes.len()));
        }

        let mut arr = [0u8; 32];
        arr.copy_from_slice(&seed_bytes);
        let signing_key = SigningKey::from_bytes(&arr);
        let public_key_hex = hex::encode(signing_key.verifying_key().to_bytes());
        Ok((public_key_hex, signing_key))
    }

    /// Sign bytes using 32-byte hex seed, returning 64-byte signature formatted as hex string.
    pub fn sign(bytes: &[u8], secret_seed_hex: &str) -> Result<String, CanonicalError> {
        let (_, signing_key) = Self::keypair_from_seed(secret_seed_hex)?;
        let signature: Signature = signing_key.sign(bytes);
        Ok(hex::encode(signature.to_bytes()))
    }

    /// Verify detached ed25519 signature on bytes with public key hex string.
    pub fn verify(bytes: &[u8], signature_hex: &str, public_key_hex: &str) -> bool {
        let sig_bytes = match hex::decode(signature_hex) {
            Ok(b) if b.len() == 64 => b,
            _ => return false,
        };
        let pk_bytes = match hex::decode(public_key_hex) {
            Ok(b) if b.len() == 32 => b,
            _ => return false,
        };

        let mut arr_pk = [0u8; 32];
        arr_pk.copy_from_slice(&pk_bytes);
        let verifying_key = match VerifyingKey::from_bytes(&arr_pk) {
            Ok(vk) => vk,
            Err(_) => return false,
        };

        let mut arr_sig = [0u8; 64];
        arr_sig.copy_from_slice(&sig_bytes);
        let sig = Signature::from_bytes(&arr_sig);

        verifying_key.verify_strict(bytes, &sig).is_ok()
    }
}
