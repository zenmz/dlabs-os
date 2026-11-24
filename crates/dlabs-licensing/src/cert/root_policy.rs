use crate::canonical::{Canonical, CanonicalError};
use crate::domain_separation;
use crate::signed_struct::SignedStruct;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RootKey {
    pub key_id: String,
    pub pubkey: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignatureEntry {
    pub key_id: String,
    pub signature: String,
}

/// M-of-N root of trust policy matching `App\Licensing\Cert\RootPolicy`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RootPolicy {
    pub network_id: String,
    pub epoch: u32,
    pub root_keys: Vec<RootKey>,
    pub threshold: usize,
    pub valid_from: i64,
    pub valid_until: Option<i64>,
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
}

fn default_schema_version() -> u32 {
    domain_separation::SCHEMA_VERSION
}

impl SignedStruct for RootPolicy {
    fn object_type(&self) -> &'static str {
        domain_separation::OBJECT_ROOT_POLICY
    }

    fn payload(&self) -> Result<Value, CanonicalError> {
        let keys_json = self
            .root_keys
            .iter()
            .map(|k| json!({ "key_id": k.key_id, "pubkey": k.pubkey }))
            .collect::<Vec<_>>();

        Ok(json!({
            "schema_version": self.schema_version,
            "network_id": self.network_id,
            "epoch": self.epoch,
            "root_keys": keys_json,
            "threshold": self.threshold,
            "valid_from": self.valid_from,
            "valid_until": self.valid_until,
        }))
    }
}

impl RootPolicy {
    pub fn is_active_at(&self, timestamp: i64) -> bool {
        if timestamp < self.valid_from {
            return false;
        }
        match self.valid_until {
            Some(until) => timestamp <= until,
            None => true,
        }
    }

    /// Verifies threshold root signatures unique per public key (not key_id).
    pub fn verify_threshold_signatures(&self, signatures: &[SignatureEntry], signing_bytes: &[u8]) -> bool {
        if self.threshold < 1 || self.root_keys.len() < self.threshold {
            return false;
        }

        let mut pubkeys_by_id = HashMap::new();
        for rk in &self.root_keys {
            pubkeys_by_id.insert(rk.key_id.as_str(), rk.pubkey.as_str());
        }

        let mut valid_pubkeys = HashSet::new();
        for entry in signatures {
            if let Some(&pubkey) = pubkeys_by_id.get(entry.key_id.as_str())
                && Canonical::verify(signing_bytes, &entry.signature, pubkey)
            {
                valid_pubkeys.insert(pubkey);
            }
        }

        valid_pubkeys.len() >= self.threshold
    }
}
