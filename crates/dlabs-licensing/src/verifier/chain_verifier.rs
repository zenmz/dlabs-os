use crate::canonical::Canonical;
use crate::capability::Capability;
use crate::cert::{OperationalSignerCert, ResellerCert, RootPolicy, RootRotation, SignatureEntry};
use crate::governance::{AuthorityEvent, CascadeRevoke, MODE_ALL};
use crate::license::{ACTION_ISSUE, ACTION_MIGRATE, ACTION_RENEW, ACTION_REVOKE, IssuerEvent};
use crate::signed_struct::SignedStruct;

/// Reverse chain verifier matching `App\Licensing\Verifier\ChainVerifier`.
pub struct ChainVerifier;

impl ChainVerifier {
    /// Generic root-signed cert verification.
    pub fn verify_root_signed(
        policy_at_epoch: &RootPolicy,
        cert: &impl SignedStruct,
        cert_root_epoch: u32,
        root_signatures: &[SignatureEntry],
    ) -> bool {
        if cert_root_epoch != policy_at_epoch.epoch {
            return false;
        }

        let Ok(signing_bytes) = cert.signing_bytes() else {
            return false;
        };

        policy_at_epoch.verify_threshold_signatures(root_signatures, &signing_bytes)
    }

    /// Root rotation requires both the old and new root threshold signatures.
    pub fn verify_root_rotation(old_policy: &RootPolicy, rotation: &RootRotation) -> bool {
        let Ok(old_policy_hash) = old_policy.content_hash() else {
            return false;
        };
        if rotation.old_policy_hash != old_policy_hash {
            return false;
        }

        if rotation.new_policy.epoch != old_policy.epoch + 1 {
            return false;
        }

        let Ok(signing_bytes) = rotation.signing_bytes() else {
            return false;
        };

        old_policy.verify_threshold_signatures(&rotation.old_root_signatures, &signing_bytes)
            && rotation
                .new_policy
                .verify_threshold_signatures(&rotation.new_root_signatures, &signing_bytes)
    }

    pub fn verify_issuer_event_signature(event: &IssuerEvent, issuer_pubkey: &str) -> bool {
        let Some(sig) = &event.signature else {
            return false;
        };
        event.signature_valid_for(sig, issuer_pubkey)
    }

    /// Per-issuer continuity: sequence + 1, prev_event_hash matches, issue_counter rises only on issue.
    pub fn verify_issuer_chain_continuity(event: &IssuerEvent, prev_event: Option<&IssuerEvent>) -> bool {
        match prev_event {
            None => event.sequence == 1 && event.prev_event_hash.is_none(),
            Some(prev) => {
                if event.sequence != prev.sequence + 1 {
                    return false;
                }
                let Ok(prev_hash) = prev.event_hash() else {
                    return false;
                };
                if event.prev_event_hash.as_deref() != Some(&prev_hash) {
                    return false;
                }

                if event.action == ACTION_ISSUE {
                    event.issue_counter == prev.issue_counter + 1
                } else {
                    event.issue_counter == prev.issue_counter
                }
            }
        }
    }

    pub fn verify_authority_event_signature(
        event: &AuthorityEvent,
        root_policy_at_epoch: Option<&RootPolicy>,
        authority_pubkey: Option<&str>,
    ) -> bool {
        if event.is_root_authored() {
            let (Some(policy), Some(root_sigs)) = (root_policy_at_epoch, &event.root_signatures) else {
                return false;
            };
            if policy.epoch != event.root_epoch {
                return false;
            }
            let Ok(bytes) = event.signing_bytes() else {
                return false;
            };
            return policy.verify_threshold_signatures(root_sigs, &bytes);
        }

        let (Some(pk), Some(sig)) = (authority_pubkey, &event.signature) else {
            return false;
        };
        let Ok(bytes) = event.signing_bytes() else {
            return false;
        };
        Canonical::verify(&bytes, sig, pk)
    }

    pub fn verify_authority_chain_continuity(
        event: &AuthorityEvent,
        prev_event: Option<&AuthorityEvent>,
    ) -> bool {
        match prev_event {
            None => event.authority_sequence == 1 && event.prev_authority_hash.is_none(),
            Some(prev) => {
                if event.authority_sequence != prev.authority_sequence + 1 {
                    return false;
                }
                let Ok(prev_hash) = prev.event_hash() else {
                    return false;
                };
                event.prev_authority_hash.as_deref() == Some(&prev_hash)
            }
        }
    }

    pub fn verify_event_not_after_revoke_cutoff(
        event: &IssuerEvent,
        last_valid_issuer_sequence: Option<u64>,
    ) -> bool {
        match last_valid_issuer_sequence {
            Some(cutoff) => event.sequence <= cutoff,
            None => true,
        }
    }

    pub fn verify_operational_authorized_for_action(
        cert: &OperationalSignerCert,
        action: &str,
        timestamp: i64,
        revoking_own_issuance: bool,
    ) -> bool {
        if !cert.is_valid_at(timestamp) {
            return false;
        }

        let required_capability = match action {
            ACTION_ISSUE => Some(Capability::LicenseIssue),
            ACTION_RENEW => Some(Capability::LicenseRenew),
            ACTION_MIGRATE => Some(Capability::LicenseMigrate),
            ACTION_REVOKE => {
                if revoking_own_issuance {
                    Some(Capability::LicenseRevoke)
                } else {
                    Some(Capability::LicenseRevokeAny)
                }
            }
            _ => None,
        };

        match required_capability {
            Some(cap) => cert.has_capability(cap),
            None => false,
        }
    }

    pub fn verify_reseller_authorized_for_action(
        cert: &ResellerCert,
        action: &str,
        timestamp: i64,
        revoking_own_issuance: bool,
    ) -> bool {
        if !cert.is_valid_at(timestamp) {
            return false;
        }
        if action == ACTION_REVOKE {
            return revoking_own_issuance;
        }
        true
    }

    pub fn verify_cascade_authorization(
        cascade: &CascadeRevoke,
        authority_event: &AuthorityEvent,
        root_policy_at_epoch: Option<&RootPolicy>,
        operational_cert: Option<&OperationalSignerCert>,
        timestamp: i64,
    ) -> bool {
        if cascade.mode == MODE_ALL {
            let Some(policy) = root_policy_at_epoch else {
                return false;
            };
            return Self::verify_authority_event_signature(authority_event, Some(policy), None)
                && authority_event.is_root_authored();
        }

        let Some(op_cert) = operational_cert else {
            return false;
        };
        if !op_cert.is_valid_at(timestamp) {
            return false;
        }

        op_cert.has_capability(Capability::ResellerRevokeCascade)
    }
}
