use std::path::Path;
use std::sync::Arc;

use dlabs_keyvault::{FailedAttemptTracker, HotKeyVault, KeyVaultError, KeyVaultPaths, MachineIdResolver};
use dlabs_licensing::domain_separation::NETWORK_ID;

use crate::capabilities::bindings::dlabsos::plugin::keyvault::UnlockedKey;

/// Upstream `HotKeyVault::exists()`: an envelope file for the role, whether or not it can be unlocked.
pub fn keyvault_exists(storage: &Path, role: &str) -> bool {
    KeyVaultPaths::envelope(storage, role).is_file()
}

/// Creates a fresh role key wrapped by `passphrase`; refuses to overwrite an existing envelope.
pub async fn keyvault_generate(storage: &Path, role: &str, passphrase: &str) -> Result<(), String> {
    let envelope = KeyVaultPaths::envelope(storage, role);
    let attempts = KeyVaultPaths::attempts(storage, role);
    let role = role.to_string();
    let passphrase = passphrase.to_string();
    // Argon2id sealing is CPU-bound; keep it off the async workers.
    tokio::task::spawn_blocking(move || {
        let vault = HotKeyVault::new(
            role,
            NETWORK_ID,
            envelope,
            Arc::from(MachineIdResolver::detect()),
            FailedAttemptTracker::new(attempts),
        );
        if vault.exists() {
            return Err("This node already has a key for this role.".to_string());
        }
        vault.generate(&passphrase).map(|_| ()).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("keyvault-generate-failed: {error}"))?
}

/// `UnlocksRoleKey::unlockRoleKey()`: `None` when the envelope is missing or the passphrase is wrong (deliberately indistinguishable).
pub async fn keyvault_unlock(storage: &Path, role: &str, passphrase: &str) -> Result<Option<UnlockedKey>, String> {
    let envelope = KeyVaultPaths::envelope(storage, role);
    let attempts = KeyVaultPaths::attempts(storage, role);
    let role = role.to_string();
    let passphrase = passphrase.to_string();
    // Argon2id unwrapping is CPU-bound; keep it off the async workers.
    tokio::task::spawn_blocking(move || {
        let vault = HotKeyVault::new(
            role,
            NETWORK_ID,
            envelope,
            Arc::from(MachineIdResolver::detect()),
            FailedAttemptTracker::new(attempts),
        );
        if !vault.exists() {
            return Ok(None);
        }
        match vault.unlock(&passphrase, chrono::Utc::now().timestamp()) {
            Ok(key) => Ok(Some(UnlockedKey { public_key: key.public_key().to_string(), seed_hex: key.seed_hex().to_string() })),
            // A wrong passphrase and a mismatched public key look the same to the caller, as upstream's
            // `EnvelopeDecryptionException` does; the throttle is the one failure worth naming.
            Err(KeyVaultError::DecryptionFailed | KeyVaultError::PublicKeyMismatch) => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    })
    .await
    .map_err(|error| format!("keyvault-unlock-failed: {error}"))?
}
