use super::issuer_event::IssuerEvent;
use super::license_payload::LicensePayload;
use crate::cert::{OperationalSignerCert, ResellerCert};
use crate::governance::AuthorityEvent;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "cert_type", content = "cert")]
pub enum BundleCert {
    #[serde(rename = "operational-signer")]
    Operational(OperationalSignerCert),
    #[serde(rename = "reseller")]
    Reseller(ResellerCert),
}

/// Offline-import container matching `App\Licensing\License\LicenseBundle`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LicenseBundle {
    pub event: IssuerEvent,
    pub payload: LicensePayload,
    pub issuer_cert_chain: Vec<BundleCert>,
    #[serde(default)]
    pub authorization_objects: Vec<AuthorityEvent>,
    #[serde(default)]
    pub relevant_governance_events: Vec<AuthorityEvent>,
    #[serde(default)]
    pub prior_events: Vec<IssuerEvent>,
}
