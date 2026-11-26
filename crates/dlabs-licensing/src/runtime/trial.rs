use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

pub const CLOCK_TOLERANCE_SECONDS: i64 = 300;
pub const MAX_TRIAL_DAYS: i64 = 30;
pub const WATERMARK_WRITE_INTERVAL: i64 = 60;

/// `licensing.trial_days`: trial length lives server-side so a package cannot grant itself a perpetual trial; unlisted products get 0.
pub const CONFIGURED_TRIAL_DAYS: &[(&str, i64)] = &[("dlabsos-dkit", 30), ("dlabsos-core", 30)];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrialState {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "trial")]
    Active,
    #[serde(rename = "trial-expired")]
    Expired,
    #[serde(rename = "trial-tampered")]
    Tampered,
    #[serde(rename = "trial-tak-terverifikasi")]
    Unverifiable,
}

impl TrialState {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Active => "trial",
            Self::Expired => "trial-expired",
            Self::Tampered => "trial-tampered",
            Self::Unverifiable => "trial-tak-terverifikasi",
        }
    }

    pub fn allows_access(&self) -> bool {
        *self == Self::Active
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrialEvaluation {
    pub state: TrialState,
    pub started_at: Option<i64>,
    pub expires_at: Option<i64>,
    pub clock_suspicious: bool,
}

impl TrialEvaluation {
    pub fn none() -> Self {
        Self { state: TrialState::None, started_at: None, expires_at: None, clock_suspicious: false }
    }

    pub fn allows_access(&self) -> bool {
        self.state.allows_access()
    }

    /// Days left (rounded up) while the trial is alive.
    pub fn days_left(&self, now: i64) -> Option<i64> {
        if !self.allows_access() {
            return None;
        }
        self.expires_at.map(|expires_at| ((expires_at - now).max(0) + 86399) / 86400)
    }

    pub fn to_value(&self) -> Value {
        json!({
            "state": self.state.as_str(),
            "started_at": self.started_at,
            "expires_at": self.expires_at,
            "days_left": self.days_left(chrono::Utc::now().timestamp()),
            "clock_suspicious": self.clock_suspicious,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrialRecord {
    pub product_id: String,
    pub node_pubkey: Option<String>,
    pub started_at: i64,
    pub expires_at: i64,
    pub last_seen_wall_clock: i64,
    pub mac: String,
}

/// Local trial matching `App\Licensing\Runtime\Trial\TrialService`; the MAC is keyed on the machine id so copied or edited rows fail closed.
pub struct TrialService {
    machine_id: String,
    machine_id_readable: bool,
    trial_days_map: std::collections::HashMap<String, i64>,
    default_trial_days: i64,
}

impl TrialService {
    pub fn new(machine_id: String) -> Self {
        Self {
            machine_id,
            machine_id_readable: true,
            trial_days_map: std::collections::HashMap::new(),
            default_trial_days: 0,
        }
    }

    /// Random key so every stored MAC mismatches, reported as unverifiable rather than tampered.
    pub fn with_unreadable_machine_id() -> Self {
        let nonce: [u8; 16] = rand::random();
        Self {
            machine_id_readable: false,
            ..Self::new(format!("machine-id-undetected:{}", hex::encode(nonce)))
        }
    }

    /// Applies [`CONFIGURED_TRIAL_DAYS`].
    pub fn with_configured_trial_days(self) -> Self {
        CONFIGURED_TRIAL_DAYS
            .iter()
            .fold(self, |service, (product_id, days)| service.with_trial_days(product_id, *days))
    }

    pub fn with_trial_days(mut self, product_id: &str, days: i64) -> Self {
        self.trial_days_map.insert(product_id.to_string(), days.clamp(0, MAX_TRIAL_DAYS));
        self
    }

    pub fn with_default_trial_days(mut self, days: i64) -> Self {
        self.default_trial_days = days.clamp(0, MAX_TRIAL_DAYS);
        self
    }

    /// Trial length in days; 0 = the product offers no trial.
    pub fn trial_days_for(&self, product_id: &str) -> i64 {
        self.trial_days_map
            .get(product_id)
            .copied()
            .unwrap_or(self.default_trial_days)
    }

    /// The MAC binds every decision-relevant field, including `last_seen_wall_clock`.
    pub fn compute_mac(&self, record: &TrialRecord) -> String {
        let key_seed = format!("dlabsos.license.trial|{}", self.machine_id);
        let machine_key = crate::canonical::Canonical::sha256_hex(key_seed.as_bytes());

        let canonical = format!(
            "{}|{}|{}|{}|{}",
            record.product_id,
            record.node_pubkey.as_deref().unwrap_or(""),
            record.started_at,
            record.expires_at,
            record.last_seen_wall_clock
        );

        let mut mac = HmacSha256::new_from_slice(machine_key.as_bytes())
            .expect("HMAC can take key of any size");
        mac.update(canonical.as_bytes());
        hex::encode(mac.finalize().into_bytes())
    }

    pub fn evaluate_record(&self, record: &TrialRecord, now: i64) -> TrialEvaluation {
        let expected_mac = self.compute_mac(record);
        if !bool::from(subtle::ConstantTimeEq::ct_eq(record.mac.as_bytes(), expected_mac.as_bytes())) {
            return TrialEvaluation {
                state: if self.machine_id_readable { TrialState::Tampered } else { TrialState::Unverifiable },
                started_at: Some(record.started_at),
                expires_at: Some(record.expires_at),
                clock_suspicious: false,
            };
        }

        let clock_behind = now < record.last_seen_wall_clock - CLOCK_TOLERANCE_SECONDS;
        // Highest of now and the high-water mark: a rollback gains nothing, a corrected forward jump does not lock the trial.
        let effective = now.max(record.last_seen_wall_clock);

        TrialEvaluation {
            state: if effective >= record.expires_at { TrialState::Expired } else { TrialState::Active },
            started_at: Some(record.started_at),
            expires_at: Some(record.expires_at),
            clock_suspicious: clock_behind,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl TrialService {
    /// Reads the stored trial; never starts one.
    pub async fn evaluate(
        &self,
        store: &crate::store::LicenseStore,
        product_id: &str,
    ) -> Result<TrialEvaluation, crate::store::LicenseStoreError> {
        let Some(mut record) = store.trial_for(product_id).await? else {
            return Ok(TrialEvaluation::none());
        };

        let now = chrono::Utc::now().timestamp();
        let evaluation = self.evaluate_record(&record, now);

        if evaluation.state == TrialState::Active && now - record.last_seen_wall_clock >= WATERMARK_WRITE_INTERVAL {
            record.last_seen_wall_clock = now;
            record.mac = self.compute_mac(&record);
            store.update_trial(&record).await?;
        }

        Ok(evaluation)
    }

    /// Starts a trial if the product offers one and none exists; an existing trial is only evaluated, never extended.
    pub async fn start_if_eligible(
        &self,
        store: &crate::store::LicenseStore,
        product_id: &str,
        node_pubkey: Option<&str>,
    ) -> Result<TrialEvaluation, crate::store::LicenseStoreError> {
        if store.trial_for(product_id).await?.is_some() {
            return self.evaluate(store, product_id).await;
        }

        let days = self.trial_days_for(product_id);
        if days == 0 {
            return Ok(TrialEvaluation::none());
        }

        let now = chrono::Utc::now().timestamp();
        let mut record = TrialRecord {
            product_id: product_id.to_string(),
            node_pubkey: node_pubkey.map(str::to_string),
            started_at: now,
            expires_at: now + days * 86400,
            last_seen_wall_clock: now,
            mac: String::new(),
        };
        record.mac = self.compute_mac(&record);

        if !store.insert_trial(&record).await? {
            // Lost a concurrent insert race on the primary key; the trial exists, just read it.
            return self.evaluate(store, product_id).await;
        }

        Ok(TrialEvaluation {
            state: TrialState::Active,
            started_at: Some(record.started_at),
            expires_at: Some(record.expires_at),
            clock_suspicious: false,
        })
    }
}
