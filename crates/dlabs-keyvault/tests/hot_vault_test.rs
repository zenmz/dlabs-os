#![allow(clippy::unwrap_used, clippy::expect_used)]

use dlabs_keyvault::failed_attempts::FailedAttemptTracker;
use dlabs_keyvault::hot_vault::HotKeyVault;
use dlabs_keyvault::machine_id::{MachineIdResolver, MockMachineId};
use dlabs_keyvault::support::{CertVaultRole, KeyVaultPaths};
use dlabs_licensing::Canonical;
use dlabs_licensing::store::{TYPE_OPERATIONAL_SIGNER, TYPE_RELEASE_SIGNER, TYPE_RESELLER};
use std::sync::Arc;
use tempfile::tempdir;

#[test]
fn test_hot_key_vault_lifecycle_generate_unlock_rewrap() {
    let dir = tempdir().unwrap();
    let envelope_path = dir.path().join("admin.envelope.json");
    let attempts_path = dir.path().join("admin.attempts.json");

    let machine_adapter = Arc::new(MockMachineId::new("darwin", "test-mac-1234"));
    let attempts = FailedAttemptTracker::new(&attempts_path);

    let vault = HotKeyVault::new(
        "operational-admin",
        "dlabsos-production-v1",
        &envelope_path,
        machine_adapter.clone(),
        attempts.clone(),
    );

    assert!(!vault.exists());

    // 1. Generate
    let passphrase = "correct horse battery staple 1";
    let envelope = vault.generate(passphrase).expect("Generate succeeds");
    assert!(vault.exists());
    assert_eq!(envelope.key_role, "operational-admin");

    // Cannot generate again over existing envelope
    assert!(vault.generate(passphrase).is_err());

    // 2. Unlock
    let now = 1000;
    let unlocked = vault.unlock(passphrase, now).expect("Unlock succeeds");
    assert_eq!(unlocked.public_key_hex, envelope.public_key);
    assert_eq!(unlocked.unlocked_at, now);

    // Test signing with unlocked key
    let message = b"Data to sign by keyvault custody";
    let signature = unlocked.sign(message).expect("Sign succeeds");
    assert!(Canonical::verify(message, &signature, &unlocked.public_key_hex));

    // Idle lock check
    assert!(!HotKeyVault::is_idle_locked(now, now + 100, None));
    assert!(HotKeyVault::is_idle_locked(now, now + 901, None));

    // 3. Rewrap with new passphrase
    let new_passphrase = "new correct horse battery staple 2";
    let rewrapped = vault
        .rewrap(passphrase, new_passphrase, now + 200)
        .expect("Rewrap succeeds");

    // Public key must be identical
    assert_eq!(rewrapped.public_key, envelope.public_key);

    // Old passphrase fails
    assert!(vault.unlock(passphrase, now + 300).is_err());

    // New passphrase succeeds
    let unlocked_new = vault.unlock(new_passphrase, now + 300).expect("Unlock with new passphrase succeeds");
    assert_eq!(unlocked_new.public_key_hex, envelope.public_key);
}

#[test]
fn test_failed_attempt_tracker_exponential_backoff() {
    let dir = tempdir().unwrap();
    let state_path = dir.path().join("attempts.json");
    let tracker = FailedAttemptTracker::new(&state_path);

    assert_eq!(tracker.delay_seconds_remaining(1000), 0);

    // Failures 1 through 4: no backoff yet
    for i in 1..=4 {
        tracker.record_failure(1000 + i).unwrap();
        assert_eq!(tracker.delay_seconds_remaining(1000 + i), 0);
    }

    // 5th failure: threshold reached (exp = 5 - 5 + 1 = 1 -> delay = 2s)
    tracker.record_failure(2000).unwrap();
    assert_eq!(tracker.delay_seconds_remaining(2000), 2);
    assert_eq!(tracker.delay_seconds_remaining(2001), 1);
    assert_eq!(tracker.delay_seconds_remaining(2002), 0);

    // 6th failure: delay = 4s
    tracker.record_failure(2010).unwrap();
    assert_eq!(tracker.delay_seconds_remaining(2010), 4);
    assert_eq!(tracker.delay_seconds_remaining(2012), 2);
    assert_eq!(tracker.delay_seconds_remaining(2014), 0);

    // Success resets count
    tracker.record_success().unwrap();
    assert_eq!(tracker.delay_seconds_remaining(2015), 0);
    assert_eq!(tracker.state().count, 0);
}

#[test]
fn test_machine_id_normalized_id() {
    let adapter = MockMachineId::new("DARWIN", "  ABC-DEF-1234  ");
    let norm = MachineIdResolver::normalized_id(&adapter).unwrap();
    assert_eq!(norm, "DARWIN:abc-def-1234");
}

#[test]
fn test_cert_vault_role_mapping_and_paths() {
    assert_eq!(
        CertVaultRole::dir(TYPE_OPERATIONAL_SIGNER).unwrap(),
        "operational-signer"
    );
    assert_eq!(
        CertVaultRole::envelope_role(TYPE_OPERATIONAL_SIGNER).unwrap(),
        "operational-admin"
    );

    assert_eq!(CertVaultRole::dir(TYPE_RESELLER).unwrap(), "reseller");
    assert_eq!(
        CertVaultRole::envelope_role(TYPE_RESELLER).unwrap(),
        "reseller"
    );

    assert_eq!(
        CertVaultRole::dir(TYPE_RELEASE_SIGNER).unwrap(),
        "release-signer"
    );
    assert_eq!(
        CertVaultRole::envelope_role(TYPE_RELEASE_SIGNER).unwrap(),
        "release-signer"
    );

    assert!(CertVaultRole::dir("unknown-role").is_err());

    let base = std::path::Path::new("/storage");
    assert_eq!(
        KeyVaultPaths::envelope(base, "admin"),
        std::path::PathBuf::from("/storage/licensing/keys/admin.envelope.json")
    );
    assert_eq!(
        KeyVaultPaths::attempts(base, "admin"),
        std::path::PathBuf::from("/storage/licensing/keys/admin.attempts.json")
    );
}

fn throttle_vault(dir: &std::path::Path) -> HotKeyVault {
    HotKeyVault::new(
        "operational-admin",
        "dlabsos-production-v1",
        &dir.join("throttle.envelope.json"),
        Arc::new(MockMachineId::new("darwin", "test-mac-1234")),
        FailedAttemptTracker::new(&dir.join("throttle.attempts.json")),
    )
}

#[test]
fn test_backoff_after_5_consecutive_failures_is_a_typed_error() {
    let dir = tempdir().unwrap();
    let vault = throttle_vault(dir.path());
    let passphrase = "correct horse battery staple 3";
    vault.generate(passphrase).expect("generate");

    for second in 1001..=1005 {
        let error = vault.unlock("wrong passphrase", second).expect_err("wrong passphrase fails");
        assert!(matches!(error, dlabs_keyvault::KeyVaultError::DecryptionFailed), "{error:?}");
    }

    // The back-off answers a throttle, not a decryption failure: a caller must be able to tell them apart.
    let throttled = vault.unlock(passphrase, 1006).expect_err("back-off refuses even the right passphrase");
    assert!(matches!(throttled, dlabs_keyvault::KeyVaultError::Throttled { .. }), "{throttled:?}");
    assert!(throttled.to_string().starts_with("Too many failed attempts"));
}

#[test]
fn test_backoff_resets_after_a_successful_unlock() {
    let dir = tempdir().unwrap();
    let vault = throttle_vault(dir.path());
    let passphrase = "correct horse battery staple 4";
    vault.generate(passphrase).expect("generate");

    for second in 1001..=1004 {
        vault.unlock("wrong passphrase", second).expect_err("wrong passphrase fails");
    }
    vault.unlock(passphrase, 1005).expect("four failures do not throttle a correct passphrase");

    // The counter cleared, so the next wrong attempt is the first one again.
    let error = vault.unlock("wrong passphrase", 1006).expect_err("wrong passphrase fails");
    assert!(matches!(error, dlabs_keyvault::KeyVaultError::DecryptionFailed));
}
