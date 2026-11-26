//! Read side of the core governance forest (certs, revocations, root policy) used by the catalog and package verifiers.

use dlabs_licensing::cert::RootPolicy;
use dlabs_licensing::store::StoredCert;

/// `CertResolver` + `RootPolicyResolver`; the host implementation reads the core license store, tests use memory.
pub trait Trust {
    /// Any cert type, release signers included; callers apply the key-separation rule.
    fn resolve_any(&self, cert_id: &str) -> Result<Option<StoredCert>, String>;
    fn revoked_cert_ids(&self) -> Result<Vec<String>, String>;
    fn root_policy(&self, epoch: u32) -> Result<Option<RootPolicy>, String>;

    /// License/catalog path: a release signer never resolves here.
    fn resolve(&self, cert_id: &str) -> Result<Option<StoredCert>, String> {
        Ok(self.resolve_any(cert_id)?.filter(|cert| !matches!(cert, StoredCert::ReleaseSigner(_))))
    }

    fn resolve_release_signer(&self, cert_id: &str) -> Result<Option<StoredCert>, String> {
        Ok(self.resolve_any(cert_id)?.filter(|cert| matches!(cert, StoredCert::ReleaseSigner(_))))
    }

    fn is_revoked(&self, cert_id: &str) -> Result<bool, String> {
        Ok(self.revoked_cert_ids()?.iter().any(|id| id == cert_id))
    }
}

/// The core license store reached through the `licensing` hostcalls.
#[derive(Debug, Default, Clone, Copy)]
pub struct HostTrust;

impl Trust for HostTrust {
    fn resolve_any(&self, cert_id: &str) -> Result<Option<StoredCert>, String> {
        Ok(dlabs_plugin_sdk::capabilities::licensing::resolve_cert(cert_id)?.as_ref().and_then(StoredCert::from_value))
    }

    fn revoked_cert_ids(&self) -> Result<Vec<String>, String> {
        dlabs_plugin_sdk::capabilities::licensing::revoked_cert_ids()
    }

    fn root_policy(&self, epoch: u32) -> Result<Option<RootPolicy>, String> {
        dlabs_plugin_sdk::capabilities::licensing::root_policy(epoch)?
            .map(|value| serde_json::from_value(value).map_err(|e| e.to_string()))
            .transpose()
    }
}

/// In-memory governance forest for tests and offline tooling.
#[derive(Debug, Default, Clone)]
pub struct MemoryTrust {
    pub certs: Vec<StoredCert>,
    pub revoked: Vec<String>,
    pub policies: Vec<RootPolicy>,
}

impl Trust for MemoryTrust {
    fn resolve_any(&self, cert_id: &str) -> Result<Option<StoredCert>, String> {
        Ok(self.certs.iter().find(|cert| cert.cert_id() == cert_id).cloned())
    }

    fn revoked_cert_ids(&self) -> Result<Vec<String>, String> {
        Ok(self.revoked.clone())
    }

    fn root_policy(&self, epoch: u32) -> Result<Option<RootPolicy>, String> {
        Ok(self.policies.iter().find(|policy| policy.epoch == epoch).cloned())
    }
}
