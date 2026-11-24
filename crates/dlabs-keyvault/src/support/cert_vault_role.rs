use crate::envelope;
use crate::error::KeyVaultError;
use dlabs_licensing::store::{
    TYPE_OPERATIONAL_SIGNER, TYPE_RELEASE_SIGNER, TYPE_RESELLER,
};

/// Maps cert_type to the vault location and envelope role matching `App\KeyVault\Support\CertVaultRole`.
pub struct CertVaultRole;

impl CertVaultRole {
    /// Path relative to storage/licensing/keys/.
    pub fn path(cert_type: &str, cert_id: &str) -> Result<String, KeyVaultError> {
        let dir = Self::dir(cert_type)?;
        Ok(format!("{}/{}", dir, cert_id))
    }

    /// Vault directory for this type.
    pub fn dir(cert_type: &str) -> Result<&'static str, KeyVaultError> {
        match cert_type {
            TYPE_OPERATIONAL_SIGNER => Ok("operational-signer"),
            TYPE_RESELLER => Ok("reseller"),
            TYPE_RELEASE_SIGNER => Ok("release-signer"),
            _ => Err(KeyVaultError::Vault(format!(
                "cert_type \"{}\" is unknown.",
                cert_type
            ))),
        }
    }

    /// Envelope role locking the key of this cert type's holder.
    pub fn envelope_role(cert_type: &str) -> Result<&'static str, KeyVaultError> {
        match cert_type {
            TYPE_OPERATIONAL_SIGNER => Ok(envelope::ROLE_OPERATIONAL_ADMIN),
            TYPE_RESELLER => Ok(envelope::ROLE_RESELLER),
            TYPE_RELEASE_SIGNER => Ok(envelope::ROLE_RELEASE_SIGNER),
            _ => Err(KeyVaultError::Vault(format!(
                "cert_type \"{}\" is unknown.",
                cert_type
            ))),
        }
    }
}
