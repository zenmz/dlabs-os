use std::future::Future;
use std::pin::Pin;

use dlabs_licensing::LicenseDecision;
use ed25519_dalek::{Signature, VerifyingKey};

use crate::capabilities::bindings::dlabsos::plugin::licensing::LicenseStatus;

pub type LicenseFuture<'a> = Pin<Box<dyn Future<Output = Result<Option<LicenseDecision>, String>> + Send + 'a>>;
pub type LicenseStoreFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, String>> + Send + 'a>>;

/// Host-injected license lookup and core license store access for plugin backends.
pub trait LicenseResolver: Send + Sync {
    /// Decision for the package's licensed product; `None` when the package declares none.
    fn package_decision<'a>(&'a self, package_slug: &'a str) -> LicenseFuture<'a>;

    /// `{cert_type, cert}` of a cert in the stored governance forest, release signers included.
    fn resolve_cert<'a>(&'a self, _cert_id: &'a str) -> LicenseStoreFuture<'a, Option<serde_json::Value>> {
        Box::pin(async { Err("license-store-unavailable".to_string()) })
    }

    /// Cert ids revoked by a valid per-cert `cert-revoke`.
    fn revoked_cert_ids(&self) -> LicenseStoreFuture<'_, Vec<String>> {
        Box::pin(async { Err("license-store-unavailable".to_string()) })
    }

    /// The current RootPolicy when its epoch is `epoch`.
    fn root_policy(&self, _epoch: u32) -> LicenseStoreFuture<'_, Option<serde_json::Value>> {
        Box::pin(async { Err("license-store-unavailable".to_string()) })
    }

    /// License Center summary `{licenses, trials, freshness, gate_readiness}`.
    fn overview(&self) -> LicenseStoreFuture<'_, serde_json::Value> {
        Box::pin(async { Err("license-store-unavailable".to_string()) })
    }

    /// Offline LicenseBundle import; returns `{entitlement, changed}` (the recomputed cache row and whether it moved).
    fn import_bundle<'a>(
        &'a self,
        _bundle: serde_json::Value,
        _held_payloads: serde_json::Value,
    ) -> LicenseStoreFuture<'a, serde_json::Value> {
        Box::pin(async { Err("license-store-unavailable".to_string()) })
    }

    /// Appends a signed IssuerEvent to this node's license forest; the core verifies cert, signature and chain.
    fn issue_issuer_event<'a>(&'a self, _event: serde_json::Value) -> LicenseStoreFuture<'a, serde_json::Value> {
        Box::pin(async { Err("license-store-unavailable".to_string()) })
    }
}

/// Maps a package decision to the hostcall record: packages without a product stay open (`free`), like manifests without `license`.
pub fn license_status(decision: Option<&LicenseDecision>) -> LicenseStatus {
    match decision {
        None => LicenseStatus { valid: true, tier: "free".to_string(), expires_at: None },
        Some(decision) => LicenseStatus {
            valid: decision.allowed,
            tier: decision.status.clone(),
            expires_at: decision
                .effective_expiry
                .and_then(|ts| chrono::DateTime::from_timestamp(ts, 0))
                .map(|dt| dt.to_rfc3339()),
        },
    }
}

/// Fail-closed answer when the license cannot be resolved.
pub fn license_unavailable() -> LicenseStatus {
    LicenseStatus { valid: false, tier: "absent".to_string(), expires_at: None }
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
