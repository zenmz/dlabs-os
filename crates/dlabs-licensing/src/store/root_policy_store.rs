use serde_json::{Value, json};
use sqlx::SqlitePool;

use crate::cert::{RootKey, RootPolicy};
use crate::domain_separation::{NETWORK_ID, SCHEMA_VERSION};
use crate::store::license_store::{LicenseStoreError, eloquent_now};

pub const SETTING_KEY: &str = "licensing_root_policy";

fn scalar_string(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Root policy config shape (`config('licensing.root_policy')` / the stored Setting value).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RootPolicyConfig {
    pub epoch: u32,
    pub threshold: usize,
    pub valid_from: i64,
    pub valid_until: Option<i64>,
    pub root_keys: Vec<RootKey>,
}

impl RootPolicyConfig {
    /// `LicenseRootPolicySeedCommand::normalise()`: strict genesis validation (hex pubkeys, threshold range).
    pub fn normalise_genesis(raw: &Value, source: &str) -> Result<Self, String> {
        let keys = raw
            .get("root_keys")
            .and_then(Value::as_array)
            .filter(|keys| !keys.is_empty())
            .ok_or_else(|| format!("Genesis from {source} has no root_keys."))?;
        let mut root_keys = Vec::with_capacity(keys.len());
        for (i, key) in keys.iter().enumerate() {
            let (Some(key_id), Some(pubkey)) = (key.get("key_id"), key.get("pubkey")) else {
                return Err(format!("root_keys[{i}] must have key_id and pubkey."));
            };
            let pubkey = scalar_string(pubkey).trim().to_lowercase();
            if pubkey.len() != 64 || !pubkey.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(format!("root_keys[{i}].pubkey must be 64 hex characters (ed25519), got: {pubkey}"));
            }
            root_keys.push(RootKey { key_id: scalar_string(key_id), pubkey });
        }
        let threshold = raw.get("threshold").and_then(Value::as_i64).unwrap_or(0);
        if threshold < 1 || threshold > root_keys.len() as i64 {
            return Err(format!(
                "threshold ({threshold}) must be between 1 and the root key count ({}).",
                root_keys.len()
            ));
        }
        Ok(Self {
            epoch: raw.get("epoch").and_then(Value::as_u64).and_then(|e| u32::try_from(e).ok()).unwrap_or(1),
            threshold: threshold as usize,
            valid_from: raw.get("valid_from").and_then(Value::as_i64).unwrap_or(0),
            valid_until: raw.get("valid_until").and_then(Value::as_i64),
            root_keys,
        })
    }

    /// `config/licensing.php` root_policy from `LICENSING_ROOT_*`; broken key JSON yields no keys (fail-closed).
    pub fn from_env() -> Self {
        let int = |name: &str, default: i64| {
            std::env::var(name)
                .ok()
                .filter(|raw| !raw.is_empty())
                .and_then(|raw| raw.trim().parse::<i64>().ok())
                .filter(|value| *value != 0)
                .unwrap_or(default)
        };
        let valid_until = std::env::var("LICENSING_ROOT_VALID_UNTIL")
            .ok()
            .filter(|raw| !raw.is_empty())
            .map(|raw| raw.trim().parse::<i64>().unwrap_or(0));
        let root_keys = std::env::var("LICENSING_ROOT_KEYS")
            .ok()
            .and_then(|raw| serde_json::from_str::<Vec<RootKey>>(&raw).ok())
            .unwrap_or_default();
        Self {
            epoch: u32::try_from(int("LICENSING_ROOT_EPOCH", 1)).unwrap_or(1),
            threshold: usize::try_from(int("LICENSING_ROOT_THRESHOLD", 2)).unwrap_or(2),
            valid_from: int("LICENSING_ROOT_VALID_FROM", 0),
            valid_until,
            root_keys,
        }
    }

    fn from_value(value: &Value) -> Result<Self, LicenseStoreError> {
        let corrupt = |field: &str| LicenseStoreError::Corrupt(format!("{SETTING_KEY}.{field} is invalid"));
        Ok(Self {
            epoch: value.get("epoch").and_then(Value::as_u64).and_then(|v| u32::try_from(v).ok()).ok_or_else(|| corrupt("epoch"))?,
            threshold: value.get("threshold").and_then(Value::as_u64).and_then(|v| usize::try_from(v).ok()).ok_or_else(|| corrupt("threshold"))?,
            valid_from: value.get("valid_from").and_then(Value::as_i64).ok_or_else(|| corrupt("valid_from"))?,
            valid_until: value.get("valid_until").and_then(Value::as_i64),
            root_keys: value
                .get("root_keys")
                .cloned()
                .and_then(|keys| serde_json::from_value(keys).ok())
                .ok_or_else(|| corrupt("root_keys"))?,
        })
    }

    pub fn to_value(&self) -> Value {
        json!({
            "epoch": self.epoch,
            "threshold": self.threshold,
            "valid_from": self.valid_from,
            "valid_until": self.valid_until,
            "root_keys": self.root_keys,
        })
    }

    pub fn into_policy(self) -> RootPolicy {
        RootPolicy {
            network_id: NETWORK_ID.to_string(),
            epoch: self.epoch,
            root_keys: self.root_keys,
            threshold: self.threshold,
            valid_from: self.valid_from,
            valid_until: self.valid_until,
            schema_version: SCHEMA_VERSION,
        }
    }
}

/// DB-backed RootPolicy (Setting `licensing_root_policy`) matching `App\Licensing\Store\RootPolicyStore`; read fresh each call.
#[derive(Debug, Clone)]
pub struct RootPolicyStore {
    pool: SqlitePool,
    fallback: RootPolicyConfig,
}

impl RootPolicyStore {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool, fallback: RootPolicyConfig::from_env() }
    }

    /// Store with an explicit config fallback (tests, embedders).
    pub fn with_fallback(pool: SqlitePool, fallback: RootPolicyConfig) -> Self {
        Self { pool, fallback }
    }

    async fn stored(&self) -> Result<Option<Value>, LicenseStoreError> {
        let raw: Option<Option<String>> = sqlx::query_scalar("SELECT value FROM settings WHERE key = ? ORDER BY id DESC LIMIT 1")
            .bind(SETTING_KEY)
            .fetch_optional(&self.pool)
            .await?;
        match raw.flatten() {
            None => Ok(None),
            Some(raw) => serde_json::from_str(&raw)
                .map(Some)
                .map_err(|e| LicenseStoreError::Corrupt(format!("{SETTING_KEY}: {e}"))),
        }
    }

    pub async fn is_stored(&self) -> Result<bool, LicenseStoreError> {
        Ok(self.stored().await?.is_some())
    }

    pub async fn current(&self) -> Result<RootPolicy, LicenseStoreError> {
        let config = match self.stored().await? {
            Some(value) => RootPolicyConfig::from_value(&value)?,
            None => self.fallback.clone(),
        };
        Ok(config.into_policy())
    }

    pub async fn for_epoch(&self, epoch: u32) -> Result<Option<RootPolicy>, LicenseStoreError> {
        let policy = self.current().await?;
        Ok((policy.epoch == epoch).then_some(policy))
    }

    /// Saves keys + threshold; unique pubkeys and 1 <= threshold <= key count, else fail-open or impossible policies.
    pub async fn save(
        &self,
        root_keys: Vec<RootKey>,
        threshold: usize,
        epoch: Option<u32>,
        valid_from: Option<i64>,
        valid_until: Option<Option<i64>>,
    ) -> Result<RootPolicy, RootPolicySaveError> {
        let mut pubkeys: Vec<&str> = root_keys.iter().map(|k| k.pubkey.as_str()).collect();
        pubkeys.sort_unstable();
        pubkeys.dedup();
        if pubkeys.len() != root_keys.len() {
            return Err(RootPolicySaveError::Invalid(
                "root_keys contains a duplicate pubkey; every root key must have a unique pubkey.".into(),
            ));
        }
        if threshold < 1 || threshold > root_keys.len() {
            return Err(RootPolicySaveError::Invalid(format!(
                "threshold ({threshold}) must be between 1 and the number of root keys ({}).",
                root_keys.len()
            )));
        }

        let current = self.current().await?;
        let config = RootPolicyConfig {
            epoch: epoch.unwrap_or(current.epoch),
            threshold,
            valid_from: valid_from.unwrap_or(current.valid_from),
            valid_until: valid_until.unwrap_or(current.valid_until),
            root_keys,
        };
        let value = config.to_value().to_string();
        let now = eloquent_now();
        let updated = sqlx::query("UPDATE settings SET value = ?, updated_at = ? WHERE key = ?")
            .bind(&value)
            .bind(&now)
            .bind(SETTING_KEY)
            .execute(&self.pool)
            .await
            .map_err(LicenseStoreError::from)?;
        if updated.rows_affected() == 0 {
            sqlx::query("INSERT INTO settings (key, value, created_at, updated_at) VALUES (?, ?, ?, ?)")
                .bind(SETTING_KEY)
                .bind(&value)
                .bind(&now)
                .bind(&now)
                .execute(&self.pool)
                .await
                .map_err(LicenseStoreError::from)?;
        }
        Ok(self.current().await?)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RootPolicySaveError {
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Store(#[from] LicenseStoreError),
}
