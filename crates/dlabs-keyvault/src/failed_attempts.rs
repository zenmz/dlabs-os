use crate::error::KeyVaultError;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const BACKOFF_THRESHOLD: u32 = 5;
pub const MAX_DELAY_SECONDS: i64 = 3600;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AttemptState {
    pub count: u32,
    pub last_attempt_at: Option<i64>,
}

/// Exponential backoff tracker after 5 consecutive failures matching `App\KeyVault\FailedAttemptTracker`.
#[derive(Debug, Clone)]
pub struct FailedAttemptTracker {
    state_path: PathBuf,
}

impl FailedAttemptTracker {
    pub fn new(state_path: impl Into<PathBuf>) -> Self {
        Self {
            state_path: state_path.into(),
        }
    }

    pub fn state_path(&self) -> &Path {
        &self.state_path
    }

    pub fn state(&self) -> AttemptState {
        if !self.state_path.exists() {
            return AttemptState::default();
        }

        match fs::read_to_string(&self.state_path) {
            Ok(content) => serde_json::from_str(&content).unwrap_or_default(),
            Err(_) => AttemptState::default(),
        }
    }

    pub fn delay_seconds_remaining(&self, now: i64) -> i64 {
        let state = self.state();

        if state.count < BACKOFF_THRESHOLD || state.last_attempt_at.is_none() {
            return 0;
        }

        let last = state.last_attempt_at.unwrap_or(0);
        let exp = state.count - BACKOFF_THRESHOLD + 1;
        let delay = (1i64.checked_shl(exp).unwrap_or(MAX_DELAY_SECONDS)).min(MAX_DELAY_SECONDS);
        let elapsed = now - last;

        (delay - elapsed).max(0)
    }

    pub fn record_failure(&self, now: i64) -> Result<(), KeyVaultError> {
        let state = self.state();
        let new_state = AttemptState {
            count: state.count + 1,
            last_attempt_at: Some(now),
        };
        self.save_state(&new_state)
    }

    pub fn record_success(&self) -> Result<(), KeyVaultError> {
        let new_state = AttemptState {
            count: 0,
            last_attempt_at: None,
        };
        self.save_state(&new_state)
    }

    fn save_state(&self, state: &AttemptState) -> Result<(), KeyVaultError> {
        if let Some(parent) = self.state_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json_str = serde_json::to_string(state)?;
        // Atomic write via tempfile in same dir
        let tmp_path = self.state_path.with_extension("tmp");
        fs::write(&tmp_path, json_str)?;
        fs::rename(&tmp_path, &self.state_path)?;
        Ok(())
    }
}
