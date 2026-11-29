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

#[tokio::test]
async fn a_role_key_is_created_once_and_exists_answers_before_it_does() {
    use dlabs_plugin_host::capabilities::keyvault::{keyvault_exists, keyvault_generate};

    let dir = tempdir().unwrap();
    let storage = dir.path();
    assert!(!keyvault_exists(storage, "buyer"));

    keyvault_generate(storage, "buyer", "correct horse battery staple 6")
        .await
        .expect("create the buyer key");
    assert!(keyvault_exists(storage, "buyer"));

    // Second create is refused: a wallet must never be replaced by accident.
    let error = keyvault_generate(storage, "buyer", "another passphrase")
        .await
        .expect_err("generating over an existing key fails");
    assert!(error.contains("already has a key"), "{error}");

    // The key it created is usable, and a short passphrase is the caller's problem to validate.
    let unlocked = keyvault_unlock_ok(storage, "buyer", "correct horse battery staple 6").await;
    assert!(unlocked);
}

async fn keyvault_unlock_ok(storage: &std::path::Path, role: &str, passphrase: &str) -> bool {
    dlabs_plugin_host::capabilities::keyvault::keyvault_unlock(storage, role, passphrase)
        .await
        .expect("unlock")
        .is_some()
}
