#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::field_reassign_with_default
)]

use ed25519_dalek::{Signer, SigningKey};
use std::collections::HashSet;
use std::sync::Arc;

use dlabs_plugin_host::capabilities::licensing::{license_status, licensing_verify_signature};
use dlabs_plugin_host::capabilities::p2p::{
    p2p_blob_get, p2p_doc_get, p2p_identity, p2p_mailbox_send,
};
use dlabs_plugin_host::capabilities::packages::PackageCaller;
use dlabs_plugin_host::permissions::PackagePermissions;

#[tokio::test]
async fn test_p2p_permission_policy_and_fallbacks() {
    let perms_denied = PackagePermissions::default();
    assert_eq!(
        perms_denied.check_p2p().unwrap_err(),
        "permission-denied: p2p"
    );

    let mut perms_granted = PackagePermissions::default();
    perms_granted.p2p = true;
    assert!(perms_granted.check_p2p().is_ok());

    // Without an active P2P daemon, host functions provide safe mock defaults
    assert_eq!(p2p_identity(None), "");
    assert!(
        p2p_mailbox_send(None, "my-pkg", "peer-1", "chat", b"hello")
            .await
            .is_ok()
    );
    assert!(p2p_doc_get(None, "doc-1").await.is_none());
    assert!(p2p_blob_get(None, "hash-1").await.is_none());
}

#[test]
fn test_licensing_policy_and_signature_verification() {
    let mut perms = PackagePermissions::default();
    perms.licensing = false;

    // A package can always query its own license status even if general licensing permission is false
    assert!(perms.check_licensing("my-pkg", "my-pkg").is_ok());

    // Querying another package without permission is denied
    let denied = perms.check_licensing("my-pkg", "other-pkg").unwrap_err();
    assert_eq!(denied, "permission-denied: licensing:other-pkg");

    // With permission granted, querying any package succeeds
    perms.licensing = true;
    assert!(perms.check_licensing("my-pkg", "other-pkg").is_ok());

    let unlicensed = license_status(None);
    assert!(unlicensed.valid);
    assert_eq!(unlicensed.tier, "free");

    let mut decision = dlabs_licensing::LicenseDecision::absent("plugin:foo".to_string());
    decision.status = "trial".to_string();
    decision.allowed = true;
    decision.effective_expiry = Some(0);
    let trial = license_status(Some(&decision));
    assert!(trial.valid);
    assert_eq!(trial.tier, "trial");
    assert_eq!(trial.expires_at.as_deref(), Some("1970-01-01T00:00:00+00:00"));

    // Ed25519 signature verification test
    let signing_key = SigningKey::from_bytes(&[0x42u8; 32]);
    let verifying_key = signing_key.verifying_key();
    let pubkey_hex = hex::encode(verifying_key.to_bytes());

    let message = b"canonical DLabsOS license payload";
    let signature = signing_key.sign(message);
    let sig_bytes = signature.to_bytes();

    // 1. Valid signature
    assert!(licensing_verify_signature(message, &sig_bytes, &pubkey_hex));

    // 2. Tampered message
    assert!(!licensing_verify_signature(
        b"tampered payload",
        &sig_bytes,
        &pubkey_hex
    ));

    // 3. Hex signature input
    let sig_hex = hex::encode(sig_bytes);
    assert!(licensing_verify_signature(
        message,
        sig_hex.as_bytes(),
        &pubkey_hex
    ));

    // 4. Invalid key / signature format
    assert!(!licensing_verify_signature(
        message,
        &sig_bytes,
        "invalid-key"
    ));
    assert!(!licensing_verify_signature(
        message,
        &[0u8; 10],
        &pubkey_hex
    ));
}

#[test]
fn test_core_permission_policy() {
    let perms_denied = PackagePermissions::default();
    assert_eq!(
        perms_denied.check_core().unwrap_err(),
        "permission-denied: core"
    );

    let mut perms_granted = PackagePermissions::default();
    perms_granted.core = true;
    assert!(perms_granted.check_core().is_ok());
}

struct MockPackageCaller;

#[async_trait::async_trait]
impl PackageCaller for MockPackageCaller {
    async fn call_package(
        &self,
        target_package: &str,
        point: &str,
        method: &str,
        input_json: &str,
    ) -> Result<String, String> {
        Ok(format!(
            "{{\"target\":\"{target_package}\",\"point\":\"{point}\",\"method\":\"{method}\",\"input\":{input_json}}}"
        ))
    }
}

#[tokio::test]
async fn test_packages_permission_policy_and_caller() {
    let mut perms = PackagePermissions::default();
    perms.packages = HashSet::from(["allowed-pkg".to_string()]);

    assert!(perms.check_packages("allowed-pkg").is_ok());
    assert_eq!(
        perms.check_packages("evil-pkg").unwrap_err(),
        "permission-denied: packages:evil-pkg"
    );

    let mut wildcard_perms = PackagePermissions::default();
    wildcard_perms.packages = HashSet::from(["*".to_string()]);
    assert!(wildcard_perms.check_packages("any-pkg").is_ok());

    let caller: Arc<dyn PackageCaller> = Arc::new(MockPackageCaller);
    let res = caller
        .call_package("remote-pkg", "ext.point", "calc", "{\"val\":42}")
        .await
        .unwrap();
    assert!(res.contains("\"target\":\"remote-pkg\""));
    assert!(res.contains("\"val\":42"));
}
