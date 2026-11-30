//! Moving one license between devices: the old device answers, or a silent 3-day wait lets the new one claim.
//!
//! One license is one active device: the migration never forks the license, it moves the binding.

use dlabs_licensing::canonical::CanonicalError;
use dlabs_licensing::domain_separation::{OBJECT_MIGRATION_REQUEST, SCHEMA_VERSION};
use dlabs_licensing::signed_struct::SignedStruct;
use dlabs_plugin_sdk::capabilities::db;
use serde_json::{Value, json};

use crate::order::SigningKey;
use crate::wire::Fields;

pub const CLAIM_WAIT_SECONDS: i64 = 3 * 86400;
pub const GRACE_EXTENSION_SECONDS: i64 = 3 * 86400;
pub const STATUS_PENDING: &str = "pending";
pub const STATUS_ACCEPTED: &str = "accepted";
pub const STATUS_REJECTED: &str = "rejected";
pub const STATUS_CLAIMED: &str = "claimed";

/// Signed request from the new device; its key, not the store's, is what the old device answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationRequest {
    pub network_id: String,
    pub migration_id: String,
    pub license_id: String,
    pub product_id: String,
    pub store_pubkey: String,
    pub old_node_pubkey: String,
    pub new_node_pubkey: String,
    pub reason: String,
    pub requested_at: i64,
    pub signature: String,
}

impl SignedStruct for MigrationRequest {
    fn object_type(&self) -> &'static str {
        OBJECT_MIGRATION_REQUEST
    }

    fn payload(&self) -> Result<Value, CanonicalError> {
        Ok(json!({
            "schema_version": SCHEMA_VERSION,
            "network_id": self.network_id,
            "migration_id": self.migration_id,
            "license_id": self.license_id,
            "product_id": self.product_id,
            "store_pubkey": self.store_pubkey,
            "old_node_pubkey": self.old_node_pubkey,
            "new_node_pubkey": self.new_node_pubkey,
            "reason": self.reason,
            "requested_at": self.requested_at,
        }))
    }
}

impl MigrationRequest {
    pub fn from_array(data: &Value) -> Result<Self, String> {
        let f = Fields(data);
        Ok(Self {
            network_id: f.string("network_id")?,
            migration_id: f.string("migration_id")?,
            license_id: f.string("license_id")?,
            product_id: f.string("product_id")?,
            store_pubkey: f.string("store_pubkey")?,
            old_node_pubkey: f.string("old_node_pubkey")?,
            new_node_pubkey: f.string("new_node_pubkey")?,
            reason: f.string("reason")?,
            requested_at: f.int("requested_at")?,
            signature: f.opt_string("signature")?.unwrap_or_default(),
        })
    }
}

const COLUMNS: &str = "migration_id, license_id, product_id, store_pubkey, old_node_pubkey, new_node_pubkey, status, \
    requested_at, claimable_after, grace_expires_at, resolved_at, request_json";

fn row_to_json(row: &db::DbRow) -> Value {
    json!({
        "migration_id": crate::db::text(row, "migration_id"),
        "license_id": crate::db::text(row, "license_id"),
        "product_id": crate::db::text(row, "product_id"),
        "store_pubkey": crate::db::text(row, "store_pubkey"),
        "old_node_pubkey": crate::db::text(row, "old_node_pubkey"),
        "new_node_pubkey": crate::db::text(row, "new_node_pubkey"),
        "status": crate::db::text(row, "status"),
        "requested_at": crate::db::int(row, "requested_at"),
        "claimable_after": crate::db::int(row, "claimable_after"),
        "grace_expires_at": crate::db::opt_int(row, "grace_expires_at"),
        "resolved_at": crate::db::opt_int(row, "resolved_at"),
    })
}

fn now_stamp() -> String {
    crate::db::now_stamp()
}

/// `requestMigration`: the new device's key must have signed it; the wait and grace are recorded with it.
pub fn request(request: &MigrationRequest, signature: &str, current_expiry: Option<i64>) -> Result<Value, String> {
    if !request.signature_valid_for(signature, &request.new_node_pubkey) {
        return Err("Invalid MigrationRequest signature from new device.".to_string());
    }
    if find(&request.migration_id)?.is_some() {
        return Ok(find(&request.migration_id)?.unwrap_or(Value::Null));
    }
    let claimable_after = request.requested_at + CLAIM_WAIT_SECONDS;
    let grace_expires_at = current_expiry.map(|expiry| expiry + GRACE_EXTENSION_SECONDS);
    let stamp = now_stamp();
    db::execute(
        &format!(
            "INSERT INTO dmarket_license_migrations ({COLUMNS}, created_at, updated_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, NULLIF(?, ''), NULL, ?, ?, ?)"
        ),
        &[
            &request.migration_id,
            &request.license_id,
            &request.product_id,
            &request.store_pubkey,
            &request.old_node_pubkey,
            &request.new_node_pubkey,
            STATUS_PENDING,
            &request.requested_at.to_string(),
            &claimable_after.to_string(),
            &grace_expires_at.map(|v| v.to_string()).unwrap_or_default(),
            &serde_json::to_string(&request.payload().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?,
            &stamp,
            &stamp,
        ],
    )?;
    find(&request.migration_id)?.ok_or_else(|| "migration row vanished".to_string())
}

/// `acceptByOldDevice` / `rejectByOldDevice`: only the key the request names may answer.
pub fn answer(migration_id: &str, key: &SigningKey, accept: bool, now: i64) -> Result<Value, String> {
    let row = require_pending(migration_id)?;
    if crate::db::text(&row, "old_node_pubkey") != key.public_key {
        return Err("Only the old device key may answer this migration.".to_string());
    }
    resolve(migration_id, if accept { STATUS_ACCEPTED } else { STATUS_REJECTED }, now)?;
    find(migration_id)?.ok_or_else(|| "migration row vanished".to_string())
}

/// `claimAfterTimeout`: an unanswered request belongs to the new device after the wait.
pub fn claim(migration_id: &str, now: i64) -> Result<Value, String> {
    let row = require_pending(migration_id)?;
    let claimable_after = crate::db::int(&row, "claimable_after");
    if now < claimable_after {
        return Err(format!(
            "Migration {migration_id} cannot be claimed yet ({} seconds remaining in the 3-day wait).",
            claimable_after - now
        ));
    }
    resolve(migration_id, STATUS_CLAIMED, now)?;
    find(migration_id)?.ok_or_else(|| "migration row vanished".to_string())
}

fn resolve(migration_id: &str, status: &str, now: i64) -> Result<(), String> {
    db::execute(
        "UPDATE dmarket_license_migrations SET status = ?, resolved_at = ?, updated_at = ? WHERE migration_id = ? AND status = ?",
        &[status, &now.to_string(), &now_stamp(), migration_id, STATUS_PENDING],
    )?;
    Ok(())
}

fn require_pending(migration_id: &str) -> Result<db::DbRow, String> {
    let rows = db::query(
        &format!("SELECT {COLUMNS} FROM dmarket_license_migrations WHERE migration_id = ?"),
        &[migration_id],
    )?;
    let Some(row) = rows.first() else {
        return Err(format!("Migration {migration_id} not found."));
    };
    let status = crate::db::text(row, "status");
    if status != STATUS_PENDING {
        return Err(format!("Migration {migration_id} is already resolved ({status})."));
    }
    Ok(rows.into_iter().next().expect("row present"))
}

pub fn find(migration_id: &str) -> Result<Option<Value>, String> {
    Ok(db::query(
        &format!("SELECT {COLUMNS} FROM dmarket_license_migrations WHERE migration_id = ?"),
        &[migration_id],
    )?
    .first()
    .map(row_to_json))
}

pub fn list() -> Result<Vec<Value>, String> {
    Ok(db::query(
        &format!("SELECT {COLUMNS} FROM dmarket_license_migrations ORDER BY requested_at DESC"),
        &[],
    )?
    .iter()
    .map(row_to_json)
    .collect())
}

/// Whether this node still may use the license: a claimed or accepted migration moves it to the new device.
pub fn licenses_moved_away(new_node_pubkey: &str) -> Result<Vec<String>, String> {
    Ok(db::query(
        "SELECT license_id FROM dmarket_license_migrations WHERE new_node_pubkey = ? AND status IN (?, ?)",
        &[new_node_pubkey, STATUS_ACCEPTED, STATUS_CLAIMED],
    )?
    .iter()
    .map(|row| crate::db::text(row, "license_id"))
    .filter(|id| !id.is_empty())
    .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(seed: u32) -> SigningKey {
        let seed_hex = format!("{seed:064x}");
        let (public_key, _) = dlabs_licensing::canonical::Canonical::keypair_from_seed(&seed_hex).unwrap();
        SigningKey { public_key, seed_hex }
    }

    fn request(new: &SigningKey, old: &SigningKey) -> MigrationRequest {
        MigrationRequest {
            network_id: dlabs_licensing::domain_separation::NETWORK_ID.to_string(),
            migration_id: "mig-1".to_string(),
            license_id: "lic-1".to_string(),
            product_id: "plugin:x".to_string(),
            store_pubkey: "aa".repeat(32),
            old_node_pubkey: old.public_key.clone(),
            new_node_pubkey: new.public_key.clone(),
            reason: "new laptop".to_string(),
            requested_at: 1000,
            signature: String::new(),
        }
    }

    #[test]
    fn a_request_signed_by_another_key_does_not_verify() {
        let new = key(11);
        let old = key(12);
        let object = request(&new, &old);
        let foreign = object.sign_with(&key(13).seed_hex).unwrap();
        assert!(!object.signature_valid_for(&foreign, &object.new_node_pubkey));
        let own = object.sign_with(&new.seed_hex).unwrap();
        assert!(object.signature_valid_for(&own, &object.new_node_pubkey));
    }

    #[test]
    fn the_wait_and_grace_are_three_days_each() {
        assert_eq!(CLAIM_WAIT_SECONDS, 259_200);
        assert_eq!(GRACE_EXTENSION_SECONDS, 259_200);
    }
}
