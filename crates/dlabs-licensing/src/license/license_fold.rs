use super::entitlement::Entitlement;
use super::issuer_event::{ACTION_REVOKE, IssuerEvent};
use super::license_payload::{KIND_SUBSCRIPTION, LicensePayload, TYPE_ISSUE, TYPE_REVOKE};
use crate::capability::ProductScope;
use crate::governance::CascadeRevoke;
use std::collections::HashMap;

/// Chain entry for one license_id containing public IssuerEvent and optional private LicensePayload.
#[derive(Debug, Clone)]
pub struct ChainEntry {
    pub event: IssuerEvent,
    pub payload: Option<LicensePayload>,
}

/// Effective entitlement fold matching `App\Licensing\License\LicenseFold`.
pub struct LicenseFold;

impl LicenseFold {
    pub fn fold(chain: &[ChainEntry], now: i64, cascade_revokes: &[CascadeRevoke]) -> Entitlement {
        let issue_entry = chain
            .iter()
            .find(|e| e.payload.as_ref().map(|p| p.payload_type.as_str()) == Some(TYPE_ISSUE));

        let Some(issue_entry) = issue_entry else {
            return Entitlement::absent();
        };

        let mut by_successor_of: HashMap<String, Vec<&ChainEntry>> = HashMap::new();
        for entry in chain {
            if let Some(replaces) = Self::replaces_of(entry) {
                by_successor_of.entry(replaces).or_default().push(entry);
            }
        }

        let mut cursor = issue_entry;
        let mut terms = issue_entry;
        let mut revoked_entry: Option<&ChainEntry> = None;
        let mut quarantined = false;

        loop {
            let cursor_comm = Self::commitment_of(cursor);
            let successors = by_successor_of.get(&cursor_comm).cloned().unwrap_or_default();

            if successors.is_empty() {
                break;
            }

            if successors.len() > 1 {
                let mut revoke = None;
                for candidate in &successors {
                    if Self::is_revoke(candidate) {
                        revoke = Some(*candidate);
                        break;
                    }
                }

                if let Some(r) = revoke {
                    revoked_entry = Some(r);
                    break;
                }

                quarantined = true;
                break;
            }

            cursor = successors[0];

            if Self::is_revoke(cursor) {
                revoked_entry = Some(cursor);
                break;
            }

            if cursor.payload.is_some() {
                terms = cursor;
            }
        }

        let Some(issue_payload) = &issue_entry.payload else {
            return Entitlement::absent();
        };
        let license_id = issue_payload.license_id.clone();
        let product_id = issue_payload.product_id.clone();

        if quarantined {
            return Entitlement::quarantined(license_id, product_id);
        }

        if let Some(r_entry) = revoked_entry {
            let reason = r_entry
                .payload
                .as_ref()
                .and_then(|p| p.reason_code.clone())
                .unwrap_or_else(|| Entitlement::REASON_REVOKED_FEED_ONLY.to_string());
            return Entitlement::revoked(license_id, product_id, Some(reason));
        }

        for cascade in cascade_revokes {
            if !cascade.applies_to(cursor.event.issue_counter) {
                continue;
            }

            if let Some(scope) = &cascade.product_scope
                && !ProductScope::matches(scope, &product_id)
            {
                continue;
            }

            return Entitlement::revoked(license_id, product_id, Some("cascade-revoke".to_string()));
        }

        let Some(terms_payload) = &terms.payload else {
            return Entitlement::absent();
        };

        if terms_payload.kind == KIND_SUBSCRIPTION
            && terms_payload
                .effective_expiry
                .is_some_and(|exp| now > exp)
        {
            return Entitlement::expired(
                license_id,
                product_id,
                terms_payload.node_pubkey.clone(),
                terms_payload.effective_expiry,
            );
        }

        Entitlement::active(
            license_id,
            product_id,
            terms_payload.kind.clone(),
            terms_payload.node_pubkey.clone(),
            terms_payload.effective_expiry,
        )
    }

    fn commitment_of(entry: &ChainEntry) -> String {
        if let Some(p) = &entry.payload
            && let Ok(c) = p.commitment()
        {
            return c;
        }
        entry.event.license_commitment.clone()
    }

    fn replaces_of(entry: &ChainEntry) -> Option<String> {
        if let Some(p) = &entry.payload
            && let Some(r) = &p.replaces_commitment
        {
            return Some(r.clone());
        }
        entry.event.replaces_commitment.clone()
    }

    fn is_revoke(entry: &ChainEntry) -> bool {
        if let Some(p) = &entry.payload {
            p.payload_type == TYPE_REVOKE
        } else {
            entry.event.action == ACTION_REVOKE
        }
    }
}
