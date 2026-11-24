use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

pub const CLOCK_TOLERANCE_SECONDS: i64 = 300;
pub const MAX_TRIAL_DAYS: i64 = 30;
pub const WATERMARK_WRITE_INTERVAL: i64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrialState {
    None,
    Active,
    Expired,
    Tampered,
    Unverifiable,
}

impl TrialState {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Active => "active",
            Self::Expired => "expired",
            Self::Tampered => "tampered",
            Self::Unverifiable => "unverifiable",
        }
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
    pub fn to_value(&self) -> Value {
        json!({
            "state": self.state.as_str(),
            "started_at": self.started_at,
            "expires_at": self.expires_at,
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

pub struct TrialService {
    machine_id: String,
    trial_days_map: std::collections::HashMap<String, i64>,
    default_trial_days: i64,
}

impl TrialService {
    pub fn new(machine_id: String) -> Self {
        Self {
            machine_id,
            trial_days_map: std::collections::HashMap::new(),
            default_trial_days: 0,
        }
    }

    pub fn with_trial_days(mut self, product_id: &str, days: i64) -> Self {
        self.trial_days_map.insert(product_id.to_string(), days.clamp(0, MAX_TRIAL_DAYS));
        self
    }

    pub fn with_default_trial_days(mut self, days: i64) -> Self {
        self.default_trial_days = days.clamp(0, MAX_TRIAL_DAYS);
        self
    }

    pub fn trial_days_for(&self, product_id: &str) -> i64 {
        self.trial_days_map
            .get(product_id)
            .copied()
            .unwrap_or(self.default_trial_days)
    }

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
        if record.mac != expected_mac {
            return TrialEvaluation {
                state: TrialState::Tampered,
                started_at: Some(record.started_at),
                expires_at: Some(record.expires_at),
                clock_suspicious: false,
            };
        }

        let clock_behind = now < record.last_seen_wall_clock - CLOCK_TOLERANCE_SECONDS;
        let effective = now.max(record.last_seen_wall_clock);

        if effective >= record.expires_at {
            TrialEvaluation {
                state: TrialState::Expired,
                started_at: Some(record.started_at),
                expires_at: Some(record.expires_at),
                clock_suspicious: clock_behind,
            }
        } else {
            TrialEvaluation {
                state: TrialState::Active,
                started_at: Some(record.started_at),
                expires_at: Some(record.expires_at),
                clock_suspicious: clock_behind,
            }
        }
    }
}
