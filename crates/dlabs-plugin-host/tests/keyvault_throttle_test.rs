#![allow(clippy::unwrap_used)]

//! A wrong passphrase and a back-off answer differently to a guest: `None` keeps the UI retryable, `Err` names the wait.

use dlabs_keyvault::{FailedAttemptTracker, HotKeyVault, KeyVaultPaths, MachineIdResolver};
use dlabs_licensing::domain_separation::NETWORK_ID;
use std::sync::Arc;
use tempfile::tempdir;

fn seed_vault(storage: &std::path::Path, role: &str, passphrase: &str) {
    let vault = HotKeyVault::new(
        role,
        NETWORK_ID,
        KeyVaultPaths::envelope(storage, role),
        Arc::from(MachineIdResolver::detect()),
        FailedAttemptTracker::new(KeyVaultPaths::attempts(storage, role)),
    );
    vault.generate(passphrase).unwrap();
}

#[tokio::test]
async fn a_wrong_passphrase_is_none_and_a_backoff_is_a_named_error() {
    let dir = tempdir().unwrap();
    let storage = dir.path();
    let passphrase = "correct horse battery staple 5";
    seed_vault(storage, "buyer", passphrase);

    let wrong = dlabs_plugin_host::capabilities::keyvault::keyvault_unlock(storage, "buyer", "nope")
        .await
        .expect("a wrong passphrase is not an error");
    assert!(wrong.is_none());

    let right = dlabs_plugin_host::capabilities::keyvault::keyvault_unlock(storage, "buyer", passphrase)
        .await
        .expect("the right passphrase unlocks");
    assert!(right.is_some());

    // Burn the five allowed attempts, then the correct passphrase is refused with the readable message.
    for _ in 0..5 {
        let _ = dlabs_plugin_host::capabilities::keyvault::keyvault_unlock(storage, "buyer", "nope").await;
    }
    let throttled = dlabs_plugin_host::capabilities::keyvault::keyvault_unlock(storage, "buyer", passphrase)
        .await
        .expect_err("the back-off refuses even the right passphrase");
    assert!(throttled.starts_with("Too many failed attempts; try again in "), "{throttled}");
}

#[tokio::test]
async fn a_missing_envelope_is_none_not_an_error() {
    let dir = tempdir().unwrap();
    let missing = dlabs_plugin_host::capabilities::keyvault::keyvault_unlock(dir.path(), "no-such-role", "x")
        .await
        .expect("a missing envelope is not an error");
    assert!(missing.is_none());
}
