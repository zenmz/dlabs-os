use serde_json::Value;
use sqlx::SqlitePool;

use crate::governance::{ACTION_CERT_ISSUE, ACTION_CERT_REVOKE};
use crate::store::license_store::{LicenseStoreError, STATUS_VALID};
use crate::store::stored_cert::StoredCert;

/// Resolves certs from the stored governance forest matching `App\Licensing\Store\CertResolver`; reads fresh each call.
#[derive(Debug, Clone)]
pub struct CertStore {
    pool: SqlitePool,
}

impl CertStore {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    /// Any cert type, including release signers.
    pub async fn resolve_any(&self, cert_id: &str) -> Result<Option<StoredCert>, LicenseStoreError> {
        for payload in self.valid_payloads(ACTION_CERT_ISSUE).await? {
            if payload.pointer("/cert/cert_id").and_then(Value::as_str) == Some(cert_id) {
                return Ok(StoredCert::from_payload(payload.get("cert_type").and_then(Value::as_str), payload.get("cert")));
            }
        }
        Ok(None)
    }

    /// License/catalog path: a release signer is never valid here (key separation, fail-closed).
    pub async fn resolve(&self, cert_id: &str) -> Result<Option<StoredCert>, LicenseStoreError> {
        Ok(self.resolve_any(cert_id).await?.filter(|cert| !matches!(cert, StoredCert::ReleaseSigner(_))))
    }

    pub async fn resolve_release_signer(&self, cert_id: &str) -> Result<Option<StoredCert>, LicenseStoreError> {
        Ok(self.resolve_any(cert_id).await?.filter(|cert| matches!(cert, StoredCert::ReleaseSigner(_))))
    }

    /// Per-cert_id `cert-revoke` only; `cascade-revoke` is deliberately not counted.
    pub async fn is_revoked(&self, cert_id: &str) -> Result<bool, LicenseStoreError> {
        Ok(self.revoked_cert_ids().await?.iter().any(|id| id == cert_id))
    }

    pub async fn revoked_cert_ids(&self) -> Result<Vec<String>, LicenseStoreError> {
        let mut ids: Vec<String> = Vec::new();
        for payload in self.valid_payloads(ACTION_CERT_REVOKE).await? {
            if let Some(id) = payload.get("cert_id").and_then(Value::as_str)
                && !ids.iter().any(|known| known == id)
            {
                ids.push(id.to_string());
            }
        }
        Ok(ids)
    }

    async fn valid_payloads(&self, action: &str) -> Result<Vec<Value>, LicenseStoreError> {
        let rows: Vec<String> = sqlx::query_scalar(
            "SELECT payload FROM license_authority_events WHERE action = ? AND status = ? ORDER BY authority_id, authority_sequence",
        )
        .bind(action)
        .bind(STATUS_VALID)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.iter().filter_map(|raw| serde_json::from_str(raw).ok()).collect())
    }
}
