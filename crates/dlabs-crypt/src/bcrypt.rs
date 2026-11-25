use bcrypt::{DEFAULT_COST, hash, verify};

use crate::error::CryptoError;

/// Hashes a plaintext PIN or password using bcrypt ($2y$ format).
pub fn hash_pin(pin: &str, cost: Option<u32>) -> Result<String, CryptoError> {
    let cost = cost.unwrap_or(DEFAULT_COST);
    let hashed = hash(pin, cost).map_err(|e| CryptoError::Bcrypt(e.to_string()))?;
    if let Some(stripped) = hashed.strip_prefix("$2b$") {
        Ok(format!("$2y${stripped}"))
    } else {
        Ok(hashed)
    }
}

/// Verifies a PIN or password against a bcrypt hash ($2y$, $2b$, or $2a$).
pub fn verify_pin(pin: &str, hash_str: &str) -> Result<bool, CryptoError> {
    let normalized = if let Some(stripped) = hash_str.strip_prefix("$2y$") {
        format!("$2b${stripped}")
    } else {
        hash_str.to_string()
    };
    verify(pin, &normalized).map_err(|e| CryptoError::Bcrypt(e.to_string()))
}
