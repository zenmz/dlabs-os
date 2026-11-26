use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum IngestOutcome {
    Valid,
    Quarantined,
    Duplicate,
    Invalid,
}

/// Outcome of one ingest attempt matching `App\Licensing\Store\IngestResult`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IngestResult {
    pub outcome: IngestOutcome,
    pub event_hash: Option<String>,
    pub reason: Option<String>,
}

impl IngestResult {
    pub fn valid(event_hash: impl Into<String>) -> Self {
        Self { outcome: IngestOutcome::Valid, event_hash: Some(event_hash.into()), reason: None }
    }

    pub fn quarantined(event_hash: impl Into<String>, reason: impl Into<String>) -> Self {
        Self { outcome: IngestOutcome::Quarantined, event_hash: Some(event_hash.into()), reason: Some(reason.into()) }
    }

    pub fn duplicate(event_hash: impl Into<String>) -> Self {
        Self { outcome: IngestOutcome::Duplicate, event_hash: Some(event_hash.into()), reason: None }
    }

    pub fn invalid(reason: impl Into<String>) -> Self {
        Self { outcome: IngestOutcome::Invalid, event_hash: None, reason: Some(reason.into()) }
    }

    /// Hashes of the `valid` results, in order.
    pub fn valid_hashes(results: &[Self]) -> Vec<String> {
        results
            .iter()
            .filter(|r| r.outcome == IngestOutcome::Valid)
            .filter_map(|r| r.event_hash.clone())
            .collect()
    }
}
