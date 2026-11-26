#![allow(clippy::unwrap_used, clippy::expect_used)]

use dlabs_licensing::cert::{
    OperationalSignerCert, ReleaseSignerCert, ResellerCert, RootPolicy, SignerEndpointBinding,
};
use dlabs_licensing::governance::{AuthorityEvent, CascadeRevoke, QuotaTopup};
use dlabs_licensing::license::{IssuerEvent, LicensePayload};
use dlabs_licensing::{Canonical, SignedStruct};
use serde_json::Value;

#[test]
fn test_cross_verification_with_php_vectors() {
    let fixture_str = include_str!("fixtures/php_vectors.json");
    let vectors: Value = serde_json::from_str(fixture_str).expect("Valid JSON fixture");

    // 1. RootPolicy
    let root_policy_val = &vectors["root_policy"];
    let root_policy: RootPolicy =
        serde_json::from_value(root_policy_val["payload"].clone()).expect("Deserializable RootPolicy");
    let rp_canonical = Canonical::encode(&root_policy.payload().unwrap()).unwrap();
    assert_eq!(rp_canonical, root_policy_val["canonical"].as_str().unwrap());
    assert_eq!(
        root_policy.content_hash().unwrap(),
        root_policy_val["content_hash"].as_str().unwrap()
    );
    assert_eq!(
        hex::encode(root_policy.signing_bytes().unwrap()),
        root_policy_val["signing_bytes_hex"].as_str().unwrap()
    );

    // 2. OperationalSignerCert
    let op_val = &vectors["operational_signer_cert"];
    let mut op_cert: OperationalSignerCert =
        serde_json::from_value(op_val["payload"].clone()).expect("Deserializable OperationalSignerCert");
    let op_canonical = Canonical::encode(&op_cert.payload().unwrap()).unwrap();
    assert_eq!(op_canonical, op_val["canonical"].as_str().unwrap());
    assert_eq!(
        op_cert.content_hash().unwrap(),
        op_val["content_hash"].as_str().unwrap()
    );
    assert_eq!(
        hex::encode(op_cert.signing_bytes().unwrap()),
        op_val["signing_bytes_hex"].as_str().unwrap()
    );

    // Populate signatures from vector
    op_cert.root_signatures = serde_json::from_value(op_val["signatures"].clone()).unwrap();
    // Verify threshold signatures against root policy
    assert!(root_policy.verify_threshold_signatures(
        &op_cert.root_signatures,
        &op_cert.signing_bytes().unwrap()
    ));

    // 3. ResellerCert
    let reseller_val = &vectors["reseller_cert"];
    let mut reseller_cert: ResellerCert =
        serde_json::from_value(reseller_val["payload"].clone()).expect("Deserializable ResellerCert");
    let res_canonical = Canonical::encode(&reseller_cert.payload().unwrap()).unwrap();
    assert_eq!(res_canonical, reseller_val["canonical"].as_str().unwrap());
    assert_eq!(
        reseller_cert.content_hash().unwrap(),
        reseller_val["content_hash"].as_str().unwrap()
    );
    assert_eq!(
        hex::encode(reseller_cert.signing_bytes().unwrap()),
        reseller_val["signing_bytes_hex"].as_str().unwrap()
    );

    reseller_cert.root_signatures = serde_json::from_value(reseller_val["signatures"].clone()).unwrap();
    assert!(root_policy.verify_threshold_signatures(
        &reseller_cert.root_signatures,
        &reseller_cert.signing_bytes().unwrap(),
    ));

    // 4. ReleaseSignerCert
    let release_val = &vectors["release_signer_cert"];
    let mut release_cert: ReleaseSignerCert =
        serde_json::from_value(release_val["payload"].clone()).expect("Deserializable ReleaseSignerCert");
    let rel_canonical = Canonical::encode(&release_cert.payload().unwrap()).unwrap();
    assert_eq!(rel_canonical, release_val["canonical"].as_str().unwrap());
    assert_eq!(
        release_cert.content_hash().unwrap(),
        release_val["content_hash"].as_str().unwrap()
    );
    assert_eq!(
        hex::encode(release_cert.signing_bytes().unwrap()),
        release_val["signing_bytes_hex"].as_str().unwrap()
    );

    release_cert.root_signatures = serde_json::from_value(release_val["signatures"].clone()).unwrap();
    assert!(root_policy.verify_threshold_signatures(
        &release_cert.root_signatures,
        &release_cert.signing_bytes().unwrap(),
    ));

    // 5. SignerEndpointBinding
    let binding_val = &vectors["signer_endpoint_binding"];
    let mut binding: SignerEndpointBinding =
        serde_json::from_value(binding_val["payload"].clone()).expect("Deserializable SignerEndpointBinding");
    binding.signature_by_signer_key = binding_val["signature"].as_str().unwrap().to_string();
    let bind_canonical = Canonical::encode(&binding.payload().unwrap()).unwrap();
    assert_eq!(bind_canonical, binding_val["canonical"].as_str().unwrap());
    assert_eq!(
        binding.content_hash().unwrap(),
        binding_val["content_hash"].as_str().unwrap()
    );
    assert_eq!(
        hex::encode(binding.signing_bytes().unwrap()),
        binding_val["signing_bytes_hex"].as_str().unwrap()
    );
    assert!(binding.is_fully_valid());

    // 6. QuotaTopup
    let topup_val = &vectors["quota_topup"];
    let topup: QuotaTopup =
        serde_json::from_value(topup_val["payload"].clone()).expect("Deserializable QuotaTopup");
    let topup_canonical = Canonical::encode(&topup.to_value()).unwrap();
    assert_eq!(topup_canonical, topup_val["canonical"].as_str().unwrap());
    assert_eq!(
        Canonical::sha256_hex(topup_canonical.as_bytes()),
        topup_val["content_hash"].as_str().unwrap()
    );

    // 7. CascadeRevoke
    let cascade_val = &vectors["cascade_revoke"];
    let cascade: CascadeRevoke =
        serde_json::from_value(cascade_val["payload"].clone()).expect("Deserializable CascadeRevoke");
    let cascade_canonical = Canonical::encode(&cascade.to_value()).unwrap();
    assert_eq!(cascade_canonical, cascade_val["canonical"].as_str().unwrap());
    assert_eq!(
        Canonical::sha256_hex(cascade_canonical.as_bytes()),
        cascade_val["content_hash"].as_str().unwrap()
    );

    // 8. AuthorityEvent
    let auth_val = &vectors["authority_event"];
    let mut auth_event: AuthorityEvent =
        serde_json::from_value(auth_val["payload"].clone()).expect("Deserializable AuthorityEvent");
    auth_event.signature = Some(auth_val["signature"].as_str().unwrap().to_string());
    let auth_canonical = Canonical::encode(&auth_event.payload().unwrap()).unwrap();
    assert_eq!(auth_canonical, auth_val["canonical"].as_str().unwrap());
    assert_eq!(
        auth_event.content_hash().unwrap(),
        auth_val["content_hash"].as_str().unwrap()
    );
    assert_eq!(
        hex::encode(auth_event.signing_bytes().unwrap()),
        auth_val["signing_bytes_hex"].as_str().unwrap()
    );
    // Authority pubkey is root_1
    let auth_pub = auth_event.authority_pubkey.as_ref().unwrap();
    assert!(auth_event.signature_valid_for(auth_event.signature.as_ref().unwrap(), auth_pub));

    // 9. LicensePayload
    let lic_val = &vectors["license_payload"];
    let lic_payload: LicensePayload =
        serde_json::from_value(lic_val["payload"].clone()).expect("Deserializable LicensePayload");
    let lic_canonical = Canonical::encode(&lic_payload.to_value()).unwrap();
    assert_eq!(lic_canonical, lic_val["canonical"].as_str().unwrap());
    assert_eq!(
        lic_payload.commitment().unwrap(),
        lic_val["commitment"].as_str().unwrap()
    );

    // 10. IssuerEvent
    let issue_val = &vectors["issuer_event"];
    let mut issue_event: IssuerEvent =
        serde_json::from_value(issue_val["payload"].clone()).expect("Deserializable IssuerEvent");
    issue_event.signature = Some(issue_val["signature"].as_str().unwrap().to_string());
    let iss_canonical = Canonical::encode(&issue_event.payload().unwrap()).unwrap();
    assert_eq!(iss_canonical, issue_val["canonical"].as_str().unwrap());
    assert_eq!(
        issue_event.content_hash().unwrap(),
        issue_val["content_hash"].as_str().unwrap()
    );
    assert_eq!(
        hex::encode(issue_event.signing_bytes().unwrap()),
        issue_val["signing_bytes_hex"].as_str().unwrap()
    );
    let op_10_pub = vectors["keys"]["op_10"]["public_hex"].as_str().unwrap();
    assert!(issue_event.signature_valid_for(issue_event.signature.as_ref().unwrap(), op_10_pub));
}

/// Verifies Rust Ed25519 key derivation, signing, and verification match recorded vectors
/// generated by upstream `App\Licensing\Canonical` (`../core-ori/core/app/Licensing/Canonical.php`)
/// without invoking PHP at test runtime.
///
/// Generator command (run from a tree with `app/Licensing/Canonical.php` and `vendor/`):
/// `php -r "require 'vendor/autoload.php'; $seed = str_pad('deadbeef1234', 64, '0', STR_PAD_LEFT); $msg = 'Hello DLabsOS Canonical Cryptography Bridge!'; $kp = App\\Licensing\\Canonical::keypairFromSeed($seed); $sig = App\\Licensing\\Canonical::sign($msg, $seed); echo json_encode(['seed_hex' => $seed, 'public_hex' => $kp['public_hex'], 'message' => $msg, 'php_signature' => $sig], JSON_PRETTY_PRINT) . PHP_EOL;"`
#[test]
fn test_bidirectional_signature_cross_verification_with_recorded_php_vector() {
    let fixture_str = include_str!("fixtures/php_vectors.json");
    let vectors: Value = serde_json::from_str(fixture_str).expect("Valid JSON fixture");
    let bridge = &vectors["bidirectional_bridge"];

    let seed_hex = bridge["seed_hex"].as_str().unwrap();
    let expected_public_hex = bridge["public_hex"].as_str().unwrap();
    let message = bridge["message"].as_str().unwrap().as_bytes();
    let php_signature = bridge["php_signature"].as_str().unwrap();

    let (public_hex, _) = Canonical::keypair_from_seed(seed_hex).expect("Keypair generation succeeds");
    assert_eq!(public_hex, expected_public_hex);

    let rust_sig = Canonical::sign(message, seed_hex).expect("Rust signing succeeds");
    assert_eq!(rust_sig, php_signature, "Rust Ed25519 signature must match upstream PHP output");
    assert!(Canonical::verify(message, &rust_sig, &public_hex));
    assert!(Canonical::verify(message, php_signature, expected_public_hex));
}
