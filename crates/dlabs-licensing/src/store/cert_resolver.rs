use crate::cert::{OperationalSignerCert, ReleaseSignerCert, ResellerCert};
use std::collections::{HashMap, HashSet};

pub const TYPE_OPERATIONAL_SIGNER: &str = "operational-signer";
pub const TYPE_RESELLER: &str = "reseller";
pub const TYPE_RELEASE_SIGNER: &str = "release-signer";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedCert {
    Operational(OperationalSignerCert),
    Reseller(ResellerCert),
}

/// Cert resolver with strict domain & role separation matching `App\Licensing\Store\CertResolver`.
pub struct CertResolver {
    operational_certs: HashMap<String, OperationalSignerCert>,
    reseller_certs: HashMap<String, ResellerCert>,
    release_signer_certs: HashMap<String, ReleaseSignerCert>,
    revoked_cert_ids: HashSet<String>,
}

impl Default for CertResolver {
    fn default() -> Self {
        Self::new()
    }
}

impl CertResolver {
    pub fn new() -> Self {
        Self {
            operational_certs: HashMap::new(),
            reseller_certs: HashMap::new(),
            release_signer_certs: HashMap::new(),
            revoked_cert_ids: HashSet::new(),
        }
    }

    pub fn register_operational(&mut self, cert: OperationalSignerCert) {
        self.operational_certs.insert(cert.cert_id.clone(), cert);
    }

    pub fn register_reseller(&mut self, cert: ResellerCert) {
        self.reseller_certs.insert(cert.cert_id.clone(), cert);
    }

    pub fn register_release_signer(&mut self, cert: ReleaseSignerCert) {
        self.release_signer_certs.insert(cert.cert_id.clone(), cert);
    }

    pub fn mark_revoked(&mut self, cert_id: &str) {
        self.revoked_cert_ids.insert(cert_id.to_string());
    }

    pub fn is_revoked(&self, cert_id: &str) -> bool {
        self.revoked_cert_ids.contains(cert_id)
    }

    /// Resolve license or catalog cert. Never returns ReleaseSignerCert (key separation).
    pub fn resolve(&self, cert_id: &str) -> Option<ResolvedCert> {
        if self.is_revoked(cert_id) {
            return None;
        }

        if let Some(cert) = self.operational_certs.get(cert_id) {
            return Some(ResolvedCert::Operational(cert.clone()));
        }

        if let Some(cert) = self.reseller_certs.get(cert_id) {
            return Some(ResolvedCert::Reseller(cert.clone()));
        }

        None
    }

    /// Resolve release signer cert.
    pub fn resolve_release_signer(&self, cert_id: &str) -> Option<&ReleaseSignerCert> {
        if self.is_revoked(cert_id) {
            return None;
        }
        self.release_signer_certs.get(cert_id)
    }
}
