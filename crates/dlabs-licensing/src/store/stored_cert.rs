use serde_json::{Value, json};

use crate::cert::{OperationalSignerCert, ReleaseSignerCert, ResellerCert, RootPolicy};
use crate::verifier::ChainVerifier;
use crate::store::cert_resolver::{TYPE_OPERATIONAL_SIGNER, TYPE_RELEASE_SIGNER, TYPE_RESELLER};

/// A cert from a `cert-issue` AuthorityEvent payload `{cert_type, cert}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoredCert {
    Operational(OperationalSignerCert),
    Reseller(ResellerCert),
    ReleaseSigner(ReleaseSignerCert),
}

impl StoredCert {
    /// `CertResolver::buildFromPayload()`: a malformed payload is an unknown cert (fail-closed).
    pub fn from_payload(cert_type: Option<&str>, cert: Option<&Value>) -> Option<Self> {
        let cert = cert?.clone();
        match cert_type? {
            TYPE_OPERATIONAL_SIGNER => serde_json::from_value(cert).ok().map(Self::Operational),
            TYPE_RESELLER => serde_json::from_value(cert).ok().map(Self::Reseller),
            TYPE_RELEASE_SIGNER => serde_json::from_value(cert).ok().map(Self::ReleaseSigner),
            _ => None,
        }
    }

    /// Parses the `{cert_type, cert}` shape (also the `licensing.resolve-cert` hostcall body).
    pub fn from_value(value: &Value) -> Option<Self> {
        Self::from_payload(value.get("cert_type").and_then(Value::as_str), value.get("cert"))
    }

    pub fn cert_type(&self) -> &'static str {
        match self {
            Self::Operational(_) => TYPE_OPERATIONAL_SIGNER,
            Self::Reseller(_) => TYPE_RESELLER,
            Self::ReleaseSigner(_) => TYPE_RELEASE_SIGNER,
        }
    }

    pub fn cert_id(&self) -> &str {
        match self {
            Self::Operational(c) => &c.cert_id,
            Self::Reseller(c) => &c.cert_id,
            Self::ReleaseSigner(c) => &c.cert_id,
        }
    }

    pub fn root_epoch(&self) -> u32 {
        match self {
            Self::Operational(c) => c.root_epoch,
            Self::Reseller(c) => c.root_epoch,
            Self::ReleaseSigner(c) => c.root_epoch,
        }
    }

    /// `CertResolver::holderPubkey()`: resellers sign with `reseller_pubkey`.
    pub fn holder_pubkey(&self) -> &str {
        match self {
            Self::Operational(c) => &c.holder_pubkey,
            Self::Reseller(c) => &c.reseller_pubkey,
            Self::ReleaseSigner(c) => &c.holder_pubkey,
        }
    }

    pub fn is_valid_at(&self, timestamp: i64) -> bool {
        match self {
            Self::Operational(c) => c.is_valid_at(timestamp),
            Self::Reseller(c) => c.is_valid_at(timestamp),
            Self::ReleaseSigner(c) => c.is_valid_at(timestamp),
        }
    }

    pub fn allows_product(&self, product_id: &str) -> bool {
        match self {
            Self::Operational(c) => c.allows_product(product_id),
            Self::Reseller(c) => c.allows_product(product_id),
            Self::ReleaseSigner(c) => c.allows_product(product_id),
        }
    }

    /// `ChainVerifier::verifyRootSigned($policy, $cert, $cert->rootEpoch, $cert->rootSignatures)`.
    pub fn is_root_signed_by(&self, policy: &RootPolicy) -> bool {
        match self {
            Self::Operational(c) => ChainVerifier::verify_root_signed(policy, c, c.root_epoch, &c.root_signatures),
            Self::Reseller(c) => ChainVerifier::verify_root_signed(policy, c, c.root_epoch, &c.root_signatures),
            Self::ReleaseSigner(c) => ChainVerifier::verify_root_signed(policy, c, c.root_epoch, &c.root_signatures),
        }
    }

    pub fn to_value(&self) -> Value {
        let cert = match self {
            Self::Operational(c) => serde_json::to_value(c),
            Self::Reseller(c) => serde_json::to_value(c),
            Self::ReleaseSigner(c) => serde_json::to_value(c),
        }
        .unwrap_or(Value::Null);
        json!({ "cert_type": self.cert_type(), "cert": cert })
    }
}
