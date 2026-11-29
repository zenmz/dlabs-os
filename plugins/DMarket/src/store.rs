//! Store identity and trust: a signed `StoreProfile` per store key, three tiers, and the buyer's explicit trust.

use dlabs_licensing::canonical::CanonicalError;
use dlabs_licensing::domain_separation::{NETWORK_ID, OBJECT_STORE_PROFILE, SCHEMA_VERSION};
use dlabs_licensing::signed_struct::SignedStruct;
use dlabs_plugin_sdk::capabilities::db;
use serde_json::{Value, json};

use crate::order::SigningKey;
use crate::wire::Fields;

/// Who signed the catalog entry, and therefore how much the buyer may rely on it.
pub const TIER_DLABS: &str = "dlabs";
pub const TIER_VERIFIED: &str = "verified";
pub const TIER_COMMUNITY: &str = "community";

/// The KeyVault role that signs store objects; never the node's endpoint key.
pub const STORE_ROLE: &str = "store";

/// Signed store identity (`store` key). Append-only: a change is a higher `store_version`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreProfile {
    pub network_id: String,
    pub store_pubkey: String,
    pub endpoint_id: String,
    pub display_name: String,
    pub description: Option<String>,
    pub logo_blob_sha256: Option<String>,
    pub contact_method: Option<String>,
    pub store_version: i64,
    pub signature: String,
    pub schema_version: i64,
}

impl SignedStruct for StoreProfile {
    fn object_type(&self) -> &'static str {
        OBJECT_STORE_PROFILE
    }

    fn payload(&self) -> Result<Value, CanonicalError> {
        Ok(json!({
            "schema_version": self.schema_version,
            "network_id": self.network_id,
            "store_pubkey": self.store_pubkey,
            "endpoint_id": self.endpoint_id,
            "display_name": self.display_name,
            "description": self.description,
            "logo_blob_sha256": self.logo_blob_sha256,
            "contact_method": self.contact_method,
            "store_version": self.store_version,
        }))
    }
}

impl StoreProfile {
    pub fn to_array(&self) -> Value {
        let mut value = self.payload().unwrap_or(Value::Null);
        value["signature"] = json!(self.signature);
        value
    }

    pub fn from_array(data: &Value) -> Result<Self, String> {
        let f = Fields(data);
        Ok(Self {
            network_id: f.string("network_id")?,
            store_pubkey: f.string("store_pubkey")?,
            endpoint_id: f.string("endpoint_id")?,
            display_name: f.string("display_name")?,
            description: f.opt_string("description")?,
            logo_blob_sha256: f.opt_string("logo_blob_sha256")?,
            contact_method: f.opt_string("contact_method")?,
            store_version: f.int("store_version")?,
            signature: f.string("signature")?,
            schema_version: f.int("schema_version")?,
        })
    }

    pub fn signed_with(&self, key: &SigningKey) -> Result<Self, String> {
        let signature = self.sign_with(&key.seed_hex).map_err(|e| e.to_string())?;
        let mut signed = self.clone();
        signed.signature = signature;
        Ok(signed)
    }

    pub fn is_valid(&self) -> bool {
        self.signature_valid_for(&self.signature, &self.store_pubkey)
    }
}

/// One store as the directory shows it: profile fields plus the tier and whether this buyer trusted it.
pub fn store_entry(profile: &StoreProfile) -> Value {
    let trusted = is_trusted(&profile.store_pubkey).unwrap_or(false);
    json!({
        "profile": profile.to_array(),
        "tier": tier_for(&profile.store_pubkey).unwrap_or(TIER_COMMUNITY),
        "trusted": trusted,
        "own": profile.endpoint_id == dlabs_plugin_sdk::capabilities::p2p::identity(),
    })
}

/// `StoreTrustService::tierOf`: a DLabs store cert wins, then a verified badge, then community.
pub fn tier_of(has_dlabs_store_cert: bool, has_verified_badge: bool) -> &'static str {
    if has_dlabs_store_cert {
        TIER_DLABS
    } else if has_verified_badge {
        TIER_VERIFIED
    } else {
        TIER_COMMUNITY
    }
}

/// The tier of the store behind `store_pubkey`, from the certs this node verified for that key.
pub fn tier_for(store_pubkey: &str) -> Result<&'static str, String> {
    // Badge and store certs arrive through governance; until they are classified by kind in Rust, a
    // community store is the honest answer, and the buyer's own trust raises what it may install.
    let _ = store_pubkey;
    Ok(TIER_COMMUNITY)
}

pub fn is_trusted(store_pubkey: &str) -> Result<bool, String> {
    Ok(crate::db::count(
        "SELECT COUNT(*) FROM dmarket_store_trusts WHERE store_pubkey = ?",
        &[store_pubkey],
    )? > 0)
}

pub fn trust(store_pubkey: &str) -> Result<(), String> {
    if !crate::storefront::is_sha256(store_pubkey) {
        return Err("The store pubkey must be 64 lowercase hex characters.".to_string());
    }
    let now = crate::db::now_stamp();
    db::execute(
        "INSERT OR REPLACE INTO dmarket_store_trusts (store_pubkey, trusted_at, created_at, updated_at) VALUES (?, ?, ?, ?)",
        &[store_pubkey, &now, &now, &now],
    )?;
    Ok(())
}

pub fn untrust(store_pubkey: &str) -> Result<(), String> {
    db::execute("DELETE FROM dmarket_store_trusts WHERE store_pubkey = ?", &[store_pubkey])?;
    Ok(())
}

/// `StoreTrustService::assertInstallAllowed`: a community store is browse-only until this buyer trusts it.
pub fn assert_install_allowed(store_pubkey: &str, tier: &str) -> Result<(), String> {
    if tier == TIER_COMMUNITY && !is_trusted(store_pubkey)? {
        return Err(format!(
            "Community store \"{store_pubkey}\" is browse-only until explicitly trusted by the buyer."
        ));
    }
    Ok(())
}

/// `StoreTrustService::ingestProfile`: verify, then keep only a newer version.
pub fn ingest(profile: &StoreProfile) -> Result<(), String> {
    if !profile.is_valid() {
        return Err("Invalid StoreProfile signature.".to_string());
    }
    let existing: Option<i64> = db::query(
        "SELECT store_version FROM dmarket_store_profiles WHERE store_pubkey = ?",
        &[&profile.store_pubkey],
    )?
    .first()
    .map(|row| crate::db::int(row, "store_version"));
    if existing.is_some_and(|version| version >= profile.store_version) {
        return Ok(());
    }
    let now = crate::db::now_stamp();
    db::execute(
        "INSERT OR REPLACE INTO dmarket_store_profiles \
           (store_pubkey, endpoint_id, display_name, description, logo_blob_sha256, contact_method, store_version, \
            profile_json, created_at, updated_at) \
         VALUES (?, ?, ?, NULLIF(?, ''), NULLIF(?, ''), NULLIF(?, ''), ?, ?, ?, ?)",
        &[
            &profile.store_pubkey,
            &profile.endpoint_id,
            &profile.display_name,
            profile.description.as_deref().unwrap_or(""),
            profile.logo_blob_sha256.as_deref().unwrap_or(""),
            profile.contact_method.as_deref().unwrap_or(""),
            &profile.store_version.to_string(),
            &profile.to_array().to_string(),
            &now,
            &now,
        ],
    )?;
    Ok(())
}

/// This node's own profile (the highest version it signed), if any.
pub fn own_profile() -> Result<Option<StoreProfile>, String> {
    let Some(row) = db::query(
        "SELECT profile_json FROM dmarket_store_profiles WHERE endpoint_id = ? ORDER BY store_version DESC LIMIT 1",
        &[&dlabs_plugin_sdk::capabilities::p2p::identity()],
    )?
    .into_iter()
    .next()
    else {
        return Ok(None);
    };
    let raw = crate::db::json(&row, "profile_json");
    StoreProfile::from_array(&raw).map(Some)
}

/// Every known store, the node's own first, then by newest profile.
pub fn list() -> Result<Vec<Value>, String> {
    let own_endpoint = dlabs_plugin_sdk::capabilities::p2p::identity();
    let rows = db::query(
        "SELECT profile_json, endpoint_id FROM dmarket_store_profiles ORDER BY store_version DESC",
        &[],
    )?;
    let mut entries: Vec<(bool, Value)> = Vec::new();
    for row in rows {
        let raw = crate::db::json(&row, "profile_json");
        let Ok(profile) = StoreProfile::from_array(&raw) else { continue };
        let own = crate::db::text(&row, "endpoint_id") == own_endpoint;
        entries.push((!own, store_entry(&profile)));
    }
    entries.sort_by_key(|(not_own, _)| *not_own);
    Ok(entries.into_iter().map(|(_, entry)| entry).collect())
}

/// Signs and stores a new version of this node's profile with the `store` key.
pub fn publish_profile(
    key: &SigningKey,
    display_name: &str,
    description: Option<&str>,
    logo_blob_sha256: Option<&str>,
    contact_method: Option<&str>,
) -> Result<StoreProfile, String> {
    let previous = own_profile()?;
    let profile = StoreProfile {
        network_id: NETWORK_ID.to_string(),
        store_pubkey: key.public_key.clone(),
        endpoint_id: dlabs_plugin_sdk::capabilities::p2p::identity(),
        display_name: display_name.to_string(),
        description: description.map(str::to_string),
        logo_blob_sha256: logo_blob_sha256.map(str::to_string),
        contact_method: contact_method.map(str::to_string),
        store_version: previous.map_or(1, |p| p.store_version + 1),
        signature: String::new(),
        schema_version: i64::from(SCHEMA_VERSION),
    };
    let signed = profile.signed_with(key)?;
    ingest(&signed)?;
    Ok(signed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(seed: u32) -> SigningKey {
        let seed_hex = format!("{seed:064x}");
        let (public_key, _) = dlabs_licensing::canonical::Canonical::keypair_from_seed(&seed_hex).unwrap();
        SigningKey { public_key, seed_hex }
    }

    fn profile(version: i64) -> StoreProfile {
        StoreProfile {
            network_id: NETWORK_ID.to_string(),
            store_pubkey: key(7).public_key,
            endpoint_id: "e".repeat(64),
            display_name: "Arta Studio".to_string(),
            description: None,
            logo_blob_sha256: None,
            contact_method: None,
            store_version: version,
            signature: String::new(),
            schema_version: i64::from(SCHEMA_VERSION),
        }
    }

    #[test]
    fn the_profile_round_trips_and_its_signature_covers_the_fields() {
        let signed = profile(3).signed_with(&key(7)).unwrap();
        assert!(signed.is_valid());
        assert_eq!(StoreProfile::from_array(&signed.to_array()).unwrap(), signed);

        let mut tampered = signed.clone();
        tampered.display_name = "Gotcha".to_string();
        assert!(!tampered.is_valid());

        let mut forged = signed;
        forged.signature = profile(3).signed_with(&key(8)).unwrap().signature;
        assert!(!forged.is_valid(), "another key's signature does not count");
    }

    #[test]
    fn the_tier_order_prefers_the_dlabs_cert() {
        assert_eq!(tier_of(true, true), TIER_DLABS);
        assert_eq!(tier_of(false, true), TIER_VERIFIED);
        assert_eq!(tier_of(false, false), TIER_COMMUNITY);
    }

    #[test]
    fn a_bad_store_key_is_refused_before_the_database() {
        assert!(trust("nope").is_err());
        assert!(trust(&"AB".repeat(32)).is_err());
    }

    #[test]
    fn the_install_guard_names_the_trust_step() {
        // Without a database row this only proves the message shape.
        let error = assert_install_allowed(&"ab".repeat(32), TIER_COMMUNITY).unwrap_err();
        assert!(error.contains("browse-only"), "{error}");
        assert!(assert_install_allowed(&"ab".repeat(32), TIER_VERIFIED).is_ok());
        assert!(assert_install_allowed(&"ab".repeat(32), TIER_DLABS).is_ok());
    }
}
