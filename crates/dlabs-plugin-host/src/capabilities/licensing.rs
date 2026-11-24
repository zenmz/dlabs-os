use ed25519_dalek::{Signature, VerifyingKey};

use crate::capabilities::bindings::dlabsos::plugin::licensing::LicenseStatus;

/// Resolves license status for a package.
pub fn licensing_get_status(tier: &str, valid: bool, expires_at: Option<String>) -> LicenseStatus {
    LicenseStatus {
        valid,
        tier: tier.to_string(),
        expires_at,
    }
}

/// Verifies Ed25519 detached signature on data.
/// Accepts public key as either a 64-character hex string or 32 raw bytes.
/// Accepts signature as either 64 raw bytes or 128-character hex string.
pub fn licensing_verify_signature(data: &[u8], signature: &[u8], public_key: &str) -> bool {
    // 1. Decode public key bytes
    let pk_bytes: [u8; 32] = if public_key.len() == 64 {
        match hex::decode(public_key) {
            Ok(bytes) => match bytes.try_into() {
                Ok(arr) => arr,
                Err(_) => return false,
            },
            Err(_) => return false,
        }
    } else if public_key.len() == 32 {
        let mut arr = [0u8; 32];
        arr.copy_from_slice(public_key.as_bytes());
        arr
    } else {
        return false;
    };

    let verifying_key = match VerifyingKey::from_bytes(&pk_bytes) {
        Ok(vk) => vk,
        Err(_) => return false,
    };

    // 2. Decode signature bytes
    let sig_bytes: [u8; 64] = if signature.len() == 128 {
        match hex::decode(signature) {
            Ok(bytes) => match bytes.try_into() {
                Ok(arr) => arr,
                Err(_) => return false,
            },
            Err(_) => return false,
        }
    } else if signature.len() == 64 {
        match signature.try_into() {
            Ok(arr) => arr,
            Err(_) => return false,
        }
    } else {
        return false;
    };

    let sig = Signature::from_bytes(&sig_bytes);

    verifying_key.verify_strict(data, &sig).is_ok()
}
