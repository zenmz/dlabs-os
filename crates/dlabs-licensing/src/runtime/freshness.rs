use serde::{Deserialize, Serialize};

pub const STALE_AFTER_SECONDS: i64 = 86400;

/// License forest freshness summary matching `App\Licensing\Runtime\LicenseFreshness`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LicenseFreshness {
    pub last_mesh_sync_at: Option<i64>,
    pub age_seconds: Option<i64>,
    pub stale: bool,
    pub stale_after_seconds: i64,
    pub forked: bool,
    pub forked_issuers: Vec<String>,
    pub forked_authorities: Vec<String>,
}

impl LicenseFreshness {
    pub fn new(
        last_mesh_sync_at: Option<i64>,
        now: i64,
        forked_issuers: Vec<String>,
        forked_authorities: Vec<String>,
    ) -> Self {
        let age_seconds = last_mesh_sync_at.map(|sync| (now - sync).max(0));
        let stale = last_mesh_sync_at.is_none() || age_seconds.is_some_and(|age| age > STALE_AFTER_SECONDS);
        let forked = !forked_issuers.is_empty() || !forked_authorities.is_empty();

        Self {
            last_mesh_sync_at,
            age_seconds,
            stale,
            stale_after_seconds: STALE_AFTER_SECONDS,
            forked,
            forked_issuers,
            forked_authorities,
        }
    }
}
