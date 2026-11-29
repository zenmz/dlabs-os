//! DMarket packages: signed PackageRelease/PackageWithdrawal, their verifier, ingest pipeline, store and artifact checks.

use std::io::{Cursor, Read};

use dlabs_licensing::canonical::{Canonical, CanonicalError};
use dlabs_licensing::domain_separation::{NETWORK_ID, OBJECT_PACKAGE_RELEASE, OBJECT_PACKAGE_WITHDRAWAL, SCHEMA_VERSION};
use dlabs_licensing::signed_struct::SignedStruct;
use dlabs_licensing::store::{IngestOutcome, IngestResult};
use dlabs_plugin_sdk::capabilities::db;
use serde_json::{Value, json};

use crate::catalog::{CatalogVerifyResult, ProductDefinition};
use crate::db::{VERIFY_QUARANTINED, VERIFY_VALID, int, now_stamp, opt_text, placeholders, text};
use crate::host::{PLATFORM_ANY, compare_versions};
use crate::trust::Trust;
use crate::wire::Fields;

pub const FORMAT_PLUGIN_ZIP: &str = "dlabsos-plugin-zip";
pub const FORMAT_WIDGET_ZIP: &str = "dlabsos-widget-zip";
pub const SOURCE_PROTECTION_NONE: &str = "none";
pub const SOURCE_PROTECTION_PHP_LOADER_V1: &str = "dlabs-php-loader-v1";

// ==========================================
// PACKAGE RELEASE
// ==========================================

/// Content-addressed release signed by a ReleaseSignerCert; `artifact_hash` binds the zip, `manifest_hash` the manifest inside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageRelease {
    pub network_id: String,
    pub release_id: String,
    pub product_id: String,
    pub version: String,
    pub artifact_hash: String,
    pub artifact_size: i64,
    pub artifact_format: String,
    pub platform: String,
    pub min_kernel: String,
    pub max_kernel: Option<String>,
    pub manifest_hash: String,
    pub source_protection: String,
    pub release_signer_cert_id: String,
    pub issued_at: i64,
    pub signature: String,
    pub schema_version: i64,
}

impl SignedStruct for PackageRelease {
    fn object_type(&self) -> &'static str {
        OBJECT_PACKAGE_RELEASE
    }

    fn payload(&self) -> Result<Value, CanonicalError> {
        Ok(json!({
            "schema_version": self.schema_version,
            "network_id": self.network_id,
            "release_id": self.release_id,
            "product_id": self.product_id,
            "version": self.version,
            "artifact_hash": self.artifact_hash,
            "artifact_size": self.artifact_size,
            "artifact_format": self.artifact_format,
            "platform": self.platform,
            "compatibility": { "min_kernel": self.min_kernel, "max_kernel": self.max_kernel },
            "manifest_hash": self.manifest_hash,
            "source_protection": self.source_protection,
            "release_signer_cert_id": self.release_signer_cert_id,
            "issued_at": self.issued_at,
        }))
    }
}

impl PackageRelease {
    pub fn to_array(&self) -> Value {
        let mut value = self.payload().unwrap_or(Value::Null);
        value["signature"] = json!(self.signature);
        value
    }

    pub fn from_array(data: &Value) -> Result<Self, String> {
        let f = Fields(data);
        let compat = data.get("compatibility").cloned().unwrap_or(Value::Null);
        let c = Fields(&compat);
        Ok(Self {
            network_id: f.string("network_id")?,
            release_id: f.string("release_id")?,
            product_id: f.string("product_id")?,
            version: f.string("version")?,
            artifact_hash: f.string("artifact_hash")?,
            artifact_size: f.int("artifact_size")?,
            artifact_format: f.string("artifact_format")?,
            platform: f.string("platform")?,
            min_kernel: c.opt_string("min_kernel")?.unwrap_or_else(|| "0.0.0".to_string()),
            max_kernel: c.opt_string("max_kernel")?,
            manifest_hash: f.string("manifest_hash")?,
            source_protection: f.string("source_protection")?,
            release_signer_cert_id: f.string("release_signer_cert_id")?,
            issued_at: f.int("issued_at")?,
            signature: f.opt_string("signature")?.unwrap_or_default(),
            schema_version: f.int("schema_version")?,
        })
    }

    /// `any` matches every platform.
    pub fn runs_on(&self, platform: &str) -> bool {
        self.platform == PLATFORM_ANY || self.platform == platform
    }

    pub fn is_widget(&self) -> bool {
        self.artifact_format == FORMAT_WIDGET_ZIP
    }
}

// ==========================================
// PACKAGE WITHDRAWAL
// ==========================================

/// Append-only withdrawal of a release; the original PackageRelease stays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageWithdrawal {
    pub network_id: String,
    pub withdrawal_id: String,
    pub release_id: String,
    pub reason_code: String,
    pub issued_at: i64,
    pub release_signer_cert_id: String,
    pub signature: String,
    pub schema_version: i64,
}

impl SignedStruct for PackageWithdrawal {
    fn object_type(&self) -> &'static str {
        OBJECT_PACKAGE_WITHDRAWAL
    }

    fn payload(&self) -> Result<Value, CanonicalError> {
        Ok(json!({
            "schema_version": self.schema_version,
            "network_id": self.network_id,
            "withdrawal_id": self.withdrawal_id,
            "release_id": self.release_id,
            "reason_code": self.reason_code,
            "issued_at": self.issued_at,
            "release_signer_cert_id": self.release_signer_cert_id,
        }))
    }
}

impl PackageWithdrawal {
    pub fn to_array(&self) -> Value {
        let mut value = self.payload().unwrap_or(Value::Null);
        value["signature"] = json!(self.signature);
        value
    }

    pub fn from_array(data: &Value) -> Result<Self, String> {
        let f = Fields(data);
        Ok(Self {
            network_id: f.string("network_id")?,
            withdrawal_id: f.string("withdrawal_id")?,
            release_id: f.string("release_id")?,
            reason_code: f.string("reason_code")?,
            issued_at: f.int("issued_at")?,
            release_signer_cert_id: f.string("release_signer_cert_id")?,
            signature: f.opt_string("signature")?.unwrap_or_default(),
            schema_version: f.int("schema_version")?,
        })
    }
}

// ==========================================
// WIRE CODEC
// ==========================================

pub const KIND_RELEASE: &str = "package-release";
pub const KIND_WITHDRAWAL: &str = "package-withdrawal";

#[derive(Debug, Clone)]
pub enum PackageEnvelope {
    Release(PackageRelease),
    Withdrawal(PackageWithdrawal),
}

/// Shares the catalog feed topic; `kind` values never collide with the catalog kinds.
pub struct PackageWireCodec;

impl PackageWireCodec {
    pub fn encode_release(release: &PackageRelease) -> Value {
        json!({ "kind": KIND_RELEASE, "data": release.to_array() })
    }

    pub fn encode_withdrawal(withdrawal: &PackageWithdrawal) -> Value {
        json!({ "kind": KIND_WITHDRAWAL, "data": withdrawal.to_array() })
    }

    pub fn decode_envelope(frame: &Value) -> Option<PackageEnvelope> {
        let data = frame.get("data").filter(|d| d.is_object())?;
        match frame.get("kind").and_then(Value::as_str)? {
            KIND_RELEASE => PackageRelease::from_array(data).ok().map(PackageEnvelope::Release),
            KIND_WITHDRAWAL => PackageWithdrawal::from_array(data).ok().map(PackageEnvelope::Withdrawal),
            _ => None,
        }
    }
}

// ==========================================
// VERIFIER
// ==========================================

/// Mirrors the catalog verifier: pure and fail-closed.
pub struct PackageVerifier<'a> {
    trust: &'a dyn Trust,
}

impl<'a> PackageVerifier<'a> {
    pub fn new(trust: &'a dyn Trust) -> Self {
        Self { trust }
    }

    pub fn verify_release(&self, release: &PackageRelease, product: &ProductDefinition, now: i64) -> Result<CatalogVerifyResult, String> {
        if release.network_id != NETWORK_ID {
            return Ok(CatalogVerifyResult::invalid("unknown network_id."));
        }
        if ![FORMAT_PLUGIN_ZIP, FORMAT_WIDGET_ZIP].contains(&release.artifact_format.as_str()) {
            return Ok(CatalogVerifyResult::invalid(format!("unknown artifact_format: {}", release.artifact_format)));
        }
        if ![SOURCE_PROTECTION_NONE, SOURCE_PROTECTION_PHP_LOADER_V1].contains(&release.source_protection.as_str()) {
            return Ok(CatalogVerifyResult::invalid(format!("unknown source_protection: {}", release.source_protection)));
        }
        if release.artifact_size <= 0 {
            return Ok(CatalogVerifyResult::invalid("artifact_size must be > 0."));
        }
        let signer = self.verify_signer(&release.release_signer_cert_id, &release.product_id, release, now)?;
        if !signer.valid {
            return Ok(signer);
        }
        if release.product_id != product.product_id {
            return Ok(CatalogVerifyResult::invalid("release product_id does not match the resolved ProductDefinition."));
        }
        Ok(CatalogVerifyResult::ok())
    }

    /// The withdrawing cert must scope the release's product, else another product's holder could withdraw it.
    pub fn verify_withdrawal(&self, withdrawal: &PackageWithdrawal, release: &PackageRelease, now: i64) -> Result<CatalogVerifyResult, String> {
        if withdrawal.network_id != NETWORK_ID {
            return Ok(CatalogVerifyResult::invalid("unknown network_id."));
        }
        if withdrawal.release_id != release.release_id {
            return Ok(CatalogVerifyResult::invalid("withdrawal release_id does not match the resolved release."));
        }
        self.verify_signer(&withdrawal.release_signer_cert_id, &release.product_id, withdrawal, now)
    }

    fn verify_signer(&self, cert_id: &str, product_id: &str, object: &dyn SignedObject, now: i64) -> Result<CatalogVerifyResult, String> {
        let Some(cert) = self.trust.resolve_release_signer(cert_id)? else {
            return Ok(CatalogVerifyResult::missing(
                vec![format!("cert:{cert_id}")],
                "Release signer cert has not arrived — waiting for governance forest catch-up.",
            ));
        };
        if self.trust.is_revoked(cert_id)? {
            return Ok(CatalogVerifyResult::invalid("Release signer cert is revoked."));
        }
        let Some(policy) = self.trust.root_policy(cert.root_epoch())? else {
            return Ok(CatalogVerifyResult::invalid(format!("Unknown RootPolicy epoch {}.", cert.root_epoch())));
        };
        if !cert.is_root_signed_by(&policy) {
            return Ok(CatalogVerifyResult::invalid("Release signer cert is not validly root-signed at its claimed epoch."));
        }
        if !cert.is_valid_at(now) {
            return Ok(CatalogVerifyResult::invalid("Release signer cert is not valid at this time (expired or not yet active)."));
        }
        if !cert.allows_product(product_id) {
            return Ok(CatalogVerifyResult::invalid("Release signer cert product_scope does not cover this product_id."));
        }
        if !object.signed_by(cert.holder_pubkey()) {
            return Ok(CatalogVerifyResult::invalid("Object signature is invalid for the release signer cert holder_pubkey."));
        }
        Ok(CatalogVerifyResult::ok())
    }
}

/// A signed package object whose own `signature` is checked.
trait SignedObject {
    fn signed_by(&self, pubkey: &str) -> bool;
}

impl SignedObject for PackageRelease {
    fn signed_by(&self, pubkey: &str) -> bool {
        self.signature_valid_for(&self.signature, pubkey)
    }
}

impl SignedObject for PackageWithdrawal {
    fn signed_by(&self, pubkey: &str) -> bool {
        self.signature_valid_for(&self.signature, pubkey)
    }
}

// ==========================================
// INGEST PIPELINE
// ==========================================

const RELEASE_COLUMNS: &str = "content_hash, schema_version, network_id, release_id, product_id, version, artifact_hash, \
    artifact_size, artifact_format, platform, min_kernel, max_kernel, manifest_hash, source_protection, \
    release_signer_cert_id, issued_at, signature, verify_status, missing_refs";

const WITHDRAWAL_COLUMNS: &str = "content_hash, schema_version, network_id, withdrawal_id, release_id, reason_code, \
    issued_at, release_signer_cert_id, signature, verify_status, missing_refs";

fn release_from_row(row: &db::DbRow) -> PackageRelease {
    PackageRelease {
        network_id: text(row, "network_id"),
        release_id: text(row, "release_id"),
        product_id: text(row, "product_id"),
        version: text(row, "version"),
        artifact_hash: text(row, "artifact_hash"),
        artifact_size: int(row, "artifact_size"),
        artifact_format: text(row, "artifact_format"),
        platform: text(row, "platform"),
        min_kernel: text(row, "min_kernel"),
        max_kernel: opt_text(row, "max_kernel"),
        manifest_hash: text(row, "manifest_hash"),
        source_protection: text(row, "source_protection"),
        release_signer_cert_id: text(row, "release_signer_cert_id"),
        issued_at: int(row, "issued_at"),
        signature: text(row, "signature"),
        schema_version: int(row, "schema_version"),
    }
}

fn withdrawal_from_row(row: &db::DbRow) -> PackageWithdrawal {
    PackageWithdrawal {
        network_id: text(row, "network_id"),
        withdrawal_id: text(row, "withdrawal_id"),
        release_id: text(row, "release_id"),
        reason_code: text(row, "reason_code"),
        issued_at: int(row, "issued_at"),
        release_signer_cert_id: text(row, "release_signer_cert_id"),
        signature: text(row, "signature"),
        schema_version: int(row, "schema_version"),
    }
}

fn save_release(release: &PackageRelease, status: &str, missing: Option<&[String]>) -> Result<(), String> {
    let now = now_stamp();
    let missing = missing.map(|m| json!(m).to_string()).unwrap_or_default();
    db::execute(
        &format!(
            "INSERT INTO dmarket_package_releases ({RELEASE_COLUMNS}, created_at, updated_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NULLIF(?, ''), ?, ?, ?, ?, ?, ?, NULLIF(?, ''), ?, ?)"
        ),
        &[
            &release.content_hash().map_err(|e| e.to_string())?,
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
            status,
            &missing,
            &now,
            &now,
        ],
    )?;
    Ok(())
}

fn save_withdrawal(withdrawal: &PackageWithdrawal, status: &str, missing: Option<&[String]>) -> Result<(), String> {
    let now = now_stamp();
    let missing = missing.map(|m| json!(m).to_string()).unwrap_or_default();
    db::execute(
        &format!(
            "INSERT INTO dmarket_package_withdrawals ({WITHDRAWAL_COLUMNS}, created_at, updated_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NULLIF(?, ''), ?, ?)"
        ),
        &[
            &withdrawal.content_hash().map_err(|e| e.to_string())?,
            &withdrawal.schema_version.to_string(),
            &withdrawal.network_id,
            &withdrawal.withdrawal_id,
            &withdrawal.release_id,
            &withdrawal.reason_code,
            &withdrawal.issued_at.to_string(),
            &withdrawal.release_signer_cert_id,
            &withdrawal.signature,
            status,
            &missing,
            &now,
            &now,
        ],
    )?;
    Ok(())
}

/// Verify before persist: missing refs quarantine, invalid is rejected for good.
pub struct PackageIngestPipeline<'a> {
    trust: &'a dyn Trust,
}

impl<'a> PackageIngestPipeline<'a> {
    pub fn new(trust: &'a dyn Trust) -> Self {
        Self { trust }
    }

    pub fn ingest_release(&self, release: &PackageRelease, now: i64) -> Result<IngestResult, String> {
        if release.network_id != NETWORK_ID {
            return Ok(IngestResult::invalid("unknown network_id"));
        }
        if release.schema_version != i64::from(SCHEMA_VERSION) {
            return Ok(IngestResult::invalid("unknown schema_version"));
        }
        let hash = release.content_hash().map_err(|e| e.to_string())?;
        if crate::db::count("SELECT COUNT(*) FROM dmarket_package_releases WHERE content_hash = ?", &[&hash])? > 0 {
            return Ok(IngestResult::duplicate(hash));
        }
        let Some(product) = crate::catalog::latest_valid_product(&release.product_id)? else {
            let refs = vec![format!("product:{}", release.product_id)];
            save_release(release, VERIFY_QUARANTINED, Some(&refs))?;
            return Ok(IngestResult::quarantined(hash, refs.join(",")));
        };
        let result = PackageVerifier::new(self.trust).verify_release(release, &product, now)?;
        if let Some(refs) = &result.missing_refs {
            save_release(release, VERIFY_QUARANTINED, Some(refs))?;
            return Ok(IngestResult::quarantined(hash, refs.join(",")));
        }
        if !result.valid {
            return Ok(IngestResult::invalid(result.reason.unwrap_or_else(|| "PackageRelease rejected by verifier.".into())));
        }
        save_release(release, VERIFY_VALID, None)?;
        Ok(IngestResult::valid(hash))
    }

    pub fn ingest_withdrawal(&self, withdrawal: &PackageWithdrawal, now: i64) -> Result<IngestResult, String> {
        if withdrawal.network_id != NETWORK_ID {
            return Ok(IngestResult::invalid("unknown network_id"));
        }
        if withdrawal.schema_version != i64::from(SCHEMA_VERSION) {
            return Ok(IngestResult::invalid("unknown schema_version"));
        }
        let hash = withdrawal.content_hash().map_err(|e| e.to_string())?;
        if crate::db::count("SELECT COUNT(*) FROM dmarket_package_withdrawals WHERE content_hash = ?", &[&hash])? > 0 {
            return Ok(IngestResult::duplicate(hash));
        }
        let release = db::query(
            &format!("SELECT {RELEASE_COLUMNS} FROM dmarket_package_releases WHERE release_id = ? AND verify_status = ? LIMIT 1"),
            &[&withdrawal.release_id, VERIFY_VALID],
        )?
        .first()
        .map(release_from_row);
        let Some(release) = release else {
            let refs = vec![format!("release:{}", withdrawal.release_id)];
            save_withdrawal(withdrawal, VERIFY_QUARANTINED, Some(&refs))?;
            return Ok(IngestResult::quarantined(hash, refs.join(",")));
        };
        let result = PackageVerifier::new(self.trust).verify_withdrawal(withdrawal, &release, now)?;
        if let Some(refs) = &result.missing_refs {
            save_withdrawal(withdrawal, VERIFY_QUARANTINED, Some(refs))?;
            return Ok(IngestResult::quarantined(hash, refs.join(",")));
        }
        if !result.valid {
            return Ok(IngestResult::invalid(result.reason.unwrap_or_else(|| "PackageWithdrawal rejected by verifier.".into())));
        }
        save_withdrawal(withdrawal, VERIFY_VALID, None)?;
        Ok(IngestResult::valid(hash))
    }

    /// Repeats until no progress; rows that turn invalid are restored as quarantined instead of dropped.
    pub fn reprocess_quarantine(&self, now: i64) -> Result<Vec<IngestResult>, String> {
        let mut all = Vec::new();
        loop {
            let mut progressed = false;
            let rows = db::query(
                &format!("SELECT {RELEASE_COLUMNS} FROM dmarket_package_releases WHERE verify_status = ?"),
                &[VERIFY_QUARANTINED],
            )?;
            for row in rows {
                let release = release_from_row(&row);
                db::execute("DELETE FROM dmarket_package_releases WHERE content_hash = ?", &[&text(&row, "content_hash")])?;
                let result = self.ingest_release(&release, now)?;
                if result.outcome == IngestOutcome::Invalid {
                    save_release(&release, VERIFY_QUARANTINED, Some(&[result.reason.clone().unwrap_or_else(|| "invalid".into())]))?;
                }
                progressed |= result.outcome == IngestOutcome::Valid;
                all.push(result);
            }
            let rows = db::query(
                &format!("SELECT {WITHDRAWAL_COLUMNS} FROM dmarket_package_withdrawals WHERE verify_status = ?"),
                &[VERIFY_QUARANTINED],
            )?;
            for row in rows {
                let withdrawal = withdrawal_from_row(&row);
                db::execute("DELETE FROM dmarket_package_withdrawals WHERE content_hash = ?", &[&text(&row, "content_hash")])?;
                let result = self.ingest_withdrawal(&withdrawal, now)?;
                if result.outcome == IngestOutcome::Invalid {
                    save_withdrawal(&withdrawal, VERIFY_QUARANTINED, Some(&[result.reason.clone().unwrap_or_else(|| "invalid".into())]))?;
                }
                progressed |= result.outcome == IngestOutcome::Valid;
                all.push(result);
            }
            if !progressed {
                return Ok(all);
            }
        }
    }
}

/// Withdrawals are deliberately not purged: they need not share the release's cert, so deleting one could revive a release.
pub fn purge_revoked_cert(cert_id: &str) -> Result<u64, String> {
    db::execute("DELETE FROM dmarket_package_releases WHERE release_signer_cert_id = ?", &[cert_id])
}

// ==========================================
// STORE
// ==========================================

/// Verified releases from non-revoked certs; withdrawn releases still appear, so installers must check `is_withdrawn`.
pub struct PackageStore<'a> {
    trust: &'a dyn Trust,
}

impl<'a> PackageStore<'a> {
    pub fn new(trust: &'a dyn Trust) -> Self {
        Self { trust }
    }

    fn query_releases(&self, condition: &str, value: Option<&str>, tail: &str) -> Result<Vec<PackageRelease>, String> {
        let revoked = self.trust.revoked_cert_ids()?;
        let sql = format!(
            "SELECT {RELEASE_COLUMNS} FROM dmarket_package_releases WHERE {condition} verify_status = ? \
             AND release_signer_cert_id NOT IN ({}) {tail}",
            placeholders(revoked.len())
        );
        let mut params: Vec<&str> = value.into_iter().collect();
        params.push(VERIFY_VALID);
        params.extend(revoked.iter().map(String::as_str));
        Ok(db::query(&sql, &params)?.iter().map(release_from_row).collect())
    }

    pub fn verified_release_by_id(&self, release_id: &str) -> Result<Option<PackageRelease>, String> {
        Ok(self.query_releases("release_id = ? AND", Some(release_id), "LIMIT 1")?.into_iter().next())
    }

    /// Every verified release this node holds, newest first.
    pub fn verified_releases(&self) -> Result<Vec<PackageRelease>, String> {
        self.query_releases("", None, "ORDER BY issued_at DESC")
    }

    /// All verified releases of one product, newest first.
    pub fn releases_for_product(&self, product_id: &str) -> Result<Vec<PackageRelease>, String> {
        self.query_releases("product_id = ? AND", Some(product_id), "ORDER BY issued_at DESC")
    }

    /// Verified, not withdrawn, platform-compatible; newest first.
    pub fn installable_releases(&self, product_id: &str, platform: &str) -> Result<Vec<PackageRelease>, String> {
        let withdrawn = self.withdrawn_release_ids()?;
        Ok(self
            .releases_for_product(product_id)?
            .into_iter()
            .filter(|r| !withdrawn.contains(&r.release_id) && r.runs_on(platform))
            .collect())
    }

    pub fn all_verified_releases(&self) -> Result<Vec<PackageRelease>, String> {
        self.query_releases("", None, "ORDER BY issued_at DESC")
    }

    pub fn is_withdrawn(&self, release_id: &str) -> Result<bool, String> {
        Ok(crate::db::count(
            "SELECT COUNT(*) FROM dmarket_package_withdrawals WHERE release_id = ? AND verify_status = ?",
            &[release_id, VERIFY_VALID],
        )? > 0)
    }

    pub fn withdrawn_release_ids(&self) -> Result<Vec<String>, String> {
        Ok(db::query(
            "SELECT DISTINCT release_id FROM dmarket_package_withdrawals WHERE verify_status = ?",
            &[VERIFY_VALID],
        )?
        .iter()
        .map(|row| text(row, "release_id"))
        .collect())
    }

    pub fn status_summary(&self) -> Result<Value, String> {
        let revoked = self.trust.revoked_cert_ids()?;
        let mut params: Vec<&str> = vec![VERIFY_VALID];
        params.extend(revoked.iter().map(String::as_str));
        Ok(json!({
            "releases_valid": crate::db::count(
                &format!(
                    "SELECT COUNT(*) FROM dmarket_package_releases WHERE verify_status = ? AND release_signer_cert_id NOT IN ({})",
                    placeholders(revoked.len())
                ),
                &params,
            )?,
            "releases_quarantined": crate::db::count(
                "SELECT COUNT(*) FROM dmarket_package_releases WHERE verify_status = ?",
                &[VERIFY_QUARANTINED],
            )?,
            "withdrawals_valid": crate::db::count(
                "SELECT COUNT(*) FROM dmarket_package_withdrawals WHERE verify_status = ?",
                &[VERIFY_VALID],
            )?,
            "withdrawals_quarantined": crate::db::count(
                "SELECT COUNT(*) FROM dmarket_package_withdrawals WHERE verify_status = ?",
                &[VERIFY_QUARANTINED],
            )?,
        }))
    }
}

// ==========================================
// ARTIFACT INSPECTOR + VERIFIER
// ==========================================

/// What the bytes actually are; shared by issuer and receiver so both compute identical hashes.
#[derive(Debug, Clone)]
pub struct ArtifactFacts {
    pub artifact_hash: String,
    pub artifact_size: i64,
    pub manifest_hash: String,
    pub manifest: Value,
}

pub struct ArtifactInspector;

impl ArtifactInspector {
    pub fn inspect(bytes: &[u8]) -> Result<ArtifactFacts, String> {
        if bytes.is_empty() {
            return Err("Artifact is empty or its size is unreadable.".to_string());
        }
        let raw = Self::read_manifest(bytes)?;
        let manifest: Value = serde_json::from_slice(&raw).map_err(|_| "manifest.json is invalid (missing \"slug\" field).".to_string())?;
        if !manifest.is_object() || manifest.get("slug").is_none() {
            return Err("manifest.json is invalid (missing \"slug\" field).".to_string());
        }
        Ok(ArtifactFacts {
            artifact_hash: Canonical::sha256_hex(bytes),
            artifact_size: bytes.len() as i64,
            manifest_hash: Canonical::sha256_hex(&raw),
            manifest,
        })
    }

    /// `manifest.json` at the zip root, as raw bytes (its hash is what the release signs).
    pub fn read_manifest(bytes: &[u8]) -> Result<Vec<u8>, String> {
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| "Artifact is not a readable zip file.".to_string())?;
        let mut entry = zip.by_name("manifest.json").map_err(|_| {
            "manifest.json not found in the zip — not a valid DLabsOS plugin/widget package.".to_string()
        })?;
        let mut raw = Vec::new();
        entry.read_to_end(&mut raw).map_err(|_| "Artifact is not a readable zip file.".to_string())?;
        Ok(raw)
    }
}

/// Checks artifact bytes against a metadata-verified release; the byte source never matters.
pub struct ArtifactVerifier;

impl ArtifactVerifier {
    pub fn verify(release: &PackageRelease, bytes: &[u8], withdrawn: bool, platform: &str, kernel_version: &str) -> CatalogVerifyResult {
        // checked first so withdrawn bytes are never treated as a mere compatibility issue
        if withdrawn {
            return CatalogVerifyResult::invalid("Release was withdrawn by the publisher (PackageWithdrawal) — new installs are blocked.");
        }
        let facts = match ArtifactInspector::inspect(bytes) {
            Ok(facts) => facts,
            Err(error) => return CatalogVerifyResult::invalid(format!("Artifact unreadable: {error}")),
        };
        if !facts.artifact_hash.eq_ignore_ascii_case(&release.artifact_hash) {
            return CatalogVerifyResult::invalid("Byte sha256 does not match the publisher-signed artifact_hash.");
        }
        if facts.artifact_size != release.artifact_size {
            return CatalogVerifyResult::invalid(format!(
                "Byte size ({}) does not match artifact_size ({}).",
                facts.artifact_size, release.artifact_size
            ));
        }
        if !facts.manifest_hash.eq_ignore_ascii_case(&release.manifest_hash) {
            return CatalogVerifyResult::invalid("manifest_hash mismatch — the manifest.json inside the zip is not the signed one.");
        }
        // legacy manifests without product_id fall back to the catalog convention `plugin:{slug}`/`widget:{slug}`
        let manifest_product = match facts.manifest.get("product_id").and_then(Value::as_str) {
            Some(id) => id.to_string(),
            None => {
                let slug = facts.manifest.get("slug").and_then(Value::as_str).unwrap_or_default();
                if release.is_widget() { format!("widget:{slug}") } else { format!("plugin:{slug}") }
            }
        };
        if manifest_product != release.product_id {
            return CatalogVerifyResult::invalid(format!(
                "Manifest product_id ({manifest_product}) does not match release ({}).",
                release.product_id
            ));
        }
        if !release.runs_on(platform) {
            return CatalogVerifyResult::invalid(format!(
                "This release targets platform {}, this host is {platform}.",
                release.platform
            ));
        }
        // the range comes from the signed release, not the manifest `compat`
        if compare_versions(kernel_version, &release.min_kernel) == std::cmp::Ordering::Less {
            return CatalogVerifyResult::invalid(format!(
                "Requires kernel >= {}, installed {kernel_version}.",
                release.min_kernel
            ));
        }
        if let Some(max) = &release.max_kernel
            && compare_versions(kernel_version, max) == std::cmp::Ordering::Greater
        {
            return CatalogVerifyResult::invalid(format!(
                "This release only supports kernel <= {max}, installed {kernel_version}."
            ));
        }
        CatalogVerifyResult::ok()
    }
}
