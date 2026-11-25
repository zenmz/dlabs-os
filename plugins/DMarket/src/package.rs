//! DMarket Package: PackageRelease, PackageWithdrawal, and PackageStore persistence.

use dlabs_licensing::canonical::Canonical;
use dlabs_licensing::domain_separation::{
    NETWORK_ID, OBJECT_PACKAGE_RELEASE, OBJECT_PACKAGE_WITHDRAWAL, SCHEMA_VERSION, TAG,
};
use dlabs_plugin_sdk::capabilities::db;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

// ==========================================
// PACKAGE RELEASE
// ==========================================
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PackageRelease {
    pub network_id: String,
    pub release_id: String,
    pub product_id: String,
    pub version: String,
    pub artifact_hash: String,
    pub artifact_size: u64,
    pub artifact_format: String,
    pub platform: String,
    pub min_kernel: String,
    pub max_kernel: Option<String>,
    pub manifest_hash: String,
    pub source_protection: String,
    pub release_signer_cert_id: String,
    pub issued_at: i64,
    #[serde(default)]
    pub signature: String,
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
}

fn default_schema_version() -> u32 {
    SCHEMA_VERSION
}

impl PackageRelease {
    pub fn payload(&self) -> Value {
        json!({
            "schema_version": self.schema_version,
            "network_id": self.network_id,
            "release_id": self.release_id,
            "product_id": self.product_id,
            "version": self.version,
            "artifact_hash": self.artifact_hash,
            "artifact_size": self.artifact_size,
            "artifact_format": self.artifact_format,
            "platform": self.platform,
            "compatibility": {
                "min_kernel": self.min_kernel,
                "max_kernel": self.max_kernel,
            },
            "manifest_hash": self.manifest_hash,
            "source_protection": self.source_protection,
            "release_signer_cert_id": self.release_signer_cert_id,
            "issued_at": self.issued_at,
        })
    }

    pub fn content_hash(&self) -> Result<String, String> {
        let canonical_str = Canonical::encode(&self.payload()).map_err(|e| e.to_string())?;
        Ok(Canonical::sha256_hex(canonical_str.as_bytes()))
    }

    pub fn signing_bytes(&self) -> Result<Vec<u8>, String> {
        Canonical::signing_bytes(TAG, OBJECT_PACKAGE_RELEASE, &self.payload()).map_err(|e| e.to_string())
    }

    pub fn sign(&mut self, seed_hex: &str) -> Result<(), String> {
        let bytes = self.signing_bytes()?;
        self.signature = Canonical::sign(&bytes, seed_hex).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn verify_signature(&self, public_key_hex: &str) -> bool {
        if self.signature.is_empty() {
            return false;
        }
        match self.signing_bytes() {
            Ok(bytes) => Canonical::verify(&bytes, &self.signature, public_key_hex),
            Err(_) => false,
        }
    }
}

// ==========================================
// PACKAGE WITHDRAWAL
// ==========================================
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PackageWithdrawal {
    pub network_id: String,
    pub withdrawal_id: String,
    pub release_id: String,
    pub reason_code: String,
    pub issued_at: i64,
    pub release_signer_cert_id: String,
    #[serde(default)]
    pub signature: String,
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
}

impl PackageWithdrawal {
    pub fn payload(&self) -> Value {
        json!({
            "schema_version": self.schema_version,
            "network_id": self.network_id,
            "withdrawal_id": self.withdrawal_id,
            "release_id": self.release_id,
            "reason_code": self.reason_code,
            "issued_at": self.issued_at,
            "release_signer_cert_id": self.release_signer_cert_id,
        })
    }

    pub fn content_hash(&self) -> Result<String, String> {
        let canonical_str = Canonical::encode(&self.payload()).map_err(|e| e.to_string())?;
        Ok(Canonical::sha256_hex(canonical_str.as_bytes()))
    }

    pub fn signing_bytes(&self) -> Result<Vec<u8>, String> {
        Canonical::signing_bytes(TAG, OBJECT_PACKAGE_WITHDRAWAL, &self.payload()).map_err(|e| e.to_string())
    }

    pub fn sign(&mut self, seed_hex: &str) -> Result<(), String> {
        let bytes = self.signing_bytes()?;
        self.signature = Canonical::sign(&bytes, seed_hex).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn verify_signature(&self, public_key_hex: &str) -> bool {
        if self.signature.is_empty() {
            return false;
        }
        match self.signing_bytes() {
            Ok(bytes) => Canonical::verify(&bytes, &self.signature, public_key_hex),
            Err(_) => false,
        }
    }
}

// ==========================================
// PACKAGE STORE
// ==========================================
pub struct PackageStore;

impl PackageStore {
    pub fn verified_release_by_id(release_id: &str) -> Result<Option<PackageRelease>, String> {
        let rows = db::query(
            "SELECT content_hash, schema_version, network_id, release_id, product_id, version, \
                    artifact_hash, artifact_size, artifact_format, platform, min_kernel, max_kernel, \
                    manifest_hash, source_protection, release_signer_cert_id, issued_at, signature \
             FROM dmarket_package_releases WHERE release_id = ? AND verify_status = 'valid'",
            &[release_id],
        ).map_err(|e| e.to_string())?;

        let r = match rows.first() {
            Some(r) => r,
            None => return Ok(None),
        };

        Ok(Some(PackageRelease {
            network_id: r.get("network_id").unwrap_or(NETWORK_ID).to_string(),
            release_id: r.get("release_id").unwrap_or("").to_string(),
            product_id: r.get("product_id").unwrap_or("").to_string(),
            version: r.get("version").unwrap_or("").to_string(),
            artifact_hash: r.get("artifact_hash").unwrap_or("").to_string(),
            artifact_size: r.get("artifact_size").and_then(|v| v.parse().ok()).unwrap_or(0),
            artifact_format: r.get("artifact_format").unwrap_or("dlabsos-package-v2").to_string(),
            platform: r.get("platform").unwrap_or("any").to_string(),
            min_kernel: r.get("min_kernel").unwrap_or("0.0.0").to_string(),
            max_kernel: r.get("max_kernel").map(|s| s.to_string()),
            manifest_hash: r.get("manifest_hash").unwrap_or("").to_string(),
            source_protection: r.get("source_protection").unwrap_or("none").to_string(),
            release_signer_cert_id: r.get("release_signer_cert_id").unwrap_or("").to_string(),
            issued_at: r.get("issued_at").and_then(|v| v.parse().ok()).unwrap_or(0),
            signature: r.get("signature").unwrap_or("").to_string(),
            schema_version: r.get("schema_version").and_then(|v| v.parse().ok()).unwrap_or(1),
        }))
    }

    pub fn pick_release(product_id: &str) -> Result<Option<PackageRelease>, String> {
        let rows = db::query(
            "SELECT content_hash, schema_version, network_id, release_id, product_id, version, \
                    artifact_hash, artifact_size, artifact_format, platform, min_kernel, max_kernel, \
                    manifest_hash, source_protection, release_signer_cert_id, issued_at, signature \
             FROM dmarket_package_releases WHERE product_id = ? AND verify_status = 'valid' \
             ORDER BY issued_at DESC",
            &[product_id],
        ).map_err(|e| e.to_string())?;

        let r = match rows.first() {
            Some(r) => r,
            None => return Ok(None),
        };

        Ok(Some(PackageRelease {
            network_id: r.get("network_id").unwrap_or(NETWORK_ID).to_string(),
            release_id: r.get("release_id").unwrap_or("").to_string(),
            product_id: r.get("product_id").unwrap_or("").to_string(),
            version: r.get("version").unwrap_or("").to_string(),
            artifact_hash: r.get("artifact_hash").unwrap_or("").to_string(),
            artifact_size: r.get("artifact_size").and_then(|v| v.parse().ok()).unwrap_or(0),
            artifact_format: r.get("artifact_format").unwrap_or("dlabsos-package-v2").to_string(),
            platform: r.get("platform").unwrap_or("any").to_string(),
            min_kernel: r.get("min_kernel").unwrap_or("0.0.0").to_string(),
            max_kernel: r.get("max_kernel").map(|s| s.to_string()),
            manifest_hash: r.get("manifest_hash").unwrap_or("").to_string(),
            source_protection: r.get("source_protection").unwrap_or("none").to_string(),
            release_signer_cert_id: r.get("release_signer_cert_id").unwrap_or("").to_string(),
            issued_at: r.get("issued_at").and_then(|v| v.parse().ok()).unwrap_or(0),
            signature: r.get("signature").unwrap_or("").to_string(),
            schema_version: r.get("schema_version").and_then(|v| v.parse().ok()).unwrap_or(1),
        }))
    }

    pub fn is_withdrawn(release_id: &str) -> bool {
        let rows = db::query(
            "SELECT 1 FROM dmarket_package_withdrawals WHERE release_id = ? AND verify_status = 'valid'",
            &[release_id],
        ).unwrap_or_default();
        !rows.is_empty()
    }

    pub fn status_summary() -> usize {
        let rows = db::query("SELECT COUNT(*) FROM dmarket_package_releases WHERE verify_status = 'quarantined'", &[])
            .unwrap_or_default();
        rows.first().and_then(|r| r.values.first()).and_then(|v| v.parse().ok()).unwrap_or(0)
    }

    pub fn save_release(release: &PackageRelease, verify_status: &str) -> Result<(), String> {
        let hash = release.content_hash()?;
        let now = chrono::Utc::now().to_rfc3339();

        db::execute(
            "INSERT OR REPLACE INTO dmarket_package_releases \
             (content_hash, schema_version, network_id, release_id, product_id, version, \
              artifact_hash, artifact_size, artifact_format, platform, min_kernel, max_kernel, \
              manifest_hash, source_protection, release_signer_cert_id, issued_at, signature, \
              verify_status, created_at, updated_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NULLIF(?, ''), ?, ?, ?, ?, ?, ?, ?, ?)",
            &[
                &hash,
                &release.schema_version.to_string(),
                &release.network_id,
                &release.release_id,
                &release.product_id,
                &release.version,
                &release.artifact_hash,
                &release.artifact_size.to_string(),
                &release.artifact_format,
                &release.platform,
                &release.min_kernel,
                release.max_kernel.as_deref().unwrap_or(""),
                &release.manifest_hash,
                &release.source_protection,
                &release.release_signer_cert_id,
                &release.issued_at.to_string(),
                &release.signature,
                verify_status,
                &now,
                &now,
            ],
        ).map_err(|e| e.to_string())?;

        Ok(())
    }

    pub fn save_withdrawal(withdrawal: &PackageWithdrawal, verify_status: &str) -> Result<(), String> {
        let hash = withdrawal.content_hash()?;
        let now = chrono::Utc::now().to_rfc3339();

        db::execute(
            "INSERT OR REPLACE INTO dmarket_package_withdrawals \
             (content_hash, schema_version, network_id, withdrawal_id, release_id, reason_code, \
              issued_at, release_signer_cert_id, signature, verify_status, created_at, updated_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            &[
                &hash,
                &withdrawal.schema_version.to_string(),
                &withdrawal.network_id,
                &withdrawal.withdrawal_id,
                &withdrawal.release_id,
                &withdrawal.reason_code,
                &withdrawal.issued_at.to_string(),
                &withdrawal.release_signer_cert_id,
                &withdrawal.signature,
                verify_status,
                &now,
                &now,
            ],
        ).map_err(|e| e.to_string())?;

        Ok(())
    }
}

// ==========================================
// ARTIFACT VERIFIER
// ==========================================
pub struct ArtifactVerifier;

impl ArtifactVerifier {
    pub fn verify_bytes(bytes: &[u8], release: &PackageRelease) -> Result<(), String> {
        if bytes.len() as u64 != release.artifact_size {
            return Err(format!(
                "Artifact size mismatch: expected {} bytes, found {}",
                release.artifact_size,
                bytes.len()
            ));
        }

        let mut hasher = Sha256::new();
        hasher.update(bytes);
        let actual_hash = hex::encode(hasher.finalize());

        if !actual_hash.eq_ignore_ascii_case(&release.artifact_hash) {
            return Err(format!(
                "Artifact hash mismatch: expected {}, got {}",
                release.artifact_hash, actual_hash
            ));
        }

        if PackageStore::is_withdrawn(&release.release_id) {
            return Err("Release is withdrawn by publisher".to_string());
        }

        Ok(())
    }
}
