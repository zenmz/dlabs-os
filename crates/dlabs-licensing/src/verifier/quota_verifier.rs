use crate::cert::ResellerCert;
use crate::governance::QuotaTopup;
use crate::license::{ACTION_ISSUE, IssuerEvent};
use std::collections::HashSet;

/// Reseller quota verifier matching `App\Licensing\Verifier\QuotaVerifier`.
pub struct QuotaVerifier;

impl QuotaVerifier {
    /// Calculate effective quota: base_quota + unique topups referencing this cert.
    pub fn effective_quota(cert: &ResellerCert, topups: &[QuotaTopup]) -> i64 {
        let mut seen_ids = HashSet::new();
        let mut sum = 0i64;

        for topup in topups {
            if topup.reseller_cert_id != cert.cert_id {
                continue;
            }
            if seen_ids.insert(topup.topup_id.as_str()) {
                sum += topup.additional_quota;
            }
        }

        cert.base_quota + sum
    }

    /// Issue must raise issue_counter by 1 within effective quota; other actions keep it unchanged.
    pub fn is_issue_counter_transition_valid(
        previous_issue_counter: u64,
        event: &IssuerEvent,
        effective_quota: i64,
    ) -> bool {
        if event.action == ACTION_ISSUE {
            event.issue_counter == previous_issue_counter + 1
                && (event.issue_counter as i64) <= effective_quota
        } else {
            event.issue_counter == previous_issue_counter
        }
    }
}
