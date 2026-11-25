use dlabs_licensing::canonical::Canonical;
use dmarket::catalog::{ProductDefinition, VendorOffer};
use dmarket::order::{BuyerReplyAddress, OrderAccepted, OrderApproved, OrderRequest, PaymentReported};
use dmarket::package::{ArtifactVerifier, PackageRelease, PackageWithdrawal};
use sha2::Digest;

fn seed_hex(n: u64) -> String {
    format!("{:064x}", n)
}

#[test]
fn test_product_definition_sign_verify_roundtrip() {
    let seed = seed_hex(1);
    let (pubkey, _) = Canonical::keypair_from_seed(&seed).unwrap();

    let mut prod = ProductDefinition {
        network_id: "dlabsos-production-v1".to_string(),
        product_id: "dlabsos-core".to_string(),
        display_name: "DLabsOS Core".to_string(),
        description: Some("Core OS Activation".to_string()),
        available_kinds: vec!["lifetime".to_string(), "subscription".to_string()],
        allowed_terms_days: Some(vec![30, 365]),
        min_kernel: "0.0.0".to_string(),
        max_kernel: None,
        terms_version: "v1".to_string(),
        terms_hash: "aa".repeat(32),
        status: "active".to_string(),
        catalog_version: 1,
        published_at: 1000,
        publisher_cert_id: "publisher-1".to_string(),
        signature: String::new(),
        schema_version: 1,
    };

    let hash_before = prod.content_hash().unwrap();
    prod.sign(&seed).unwrap();
    assert!(!prod.signature.is_empty());
    assert_eq!(prod.content_hash().unwrap(), hash_before);

    // Verify valid signature
    assert!(prod.verify_signature(&pubkey));

    // Forged signature check
    let (other_pubkey, _) = Canonical::keypair_from_seed(&seed_hex(2)).unwrap();
    assert!(!prod.verify_signature(&other_pubkey));
}

#[test]
fn test_vendor_offer_sign_verify_roundtrip() {
    let seed = seed_hex(10);
    let (seller_pubkey, _) = Canonical::keypair_from_seed(&seed).unwrap();

    let mut offer = VendorOffer {
        network_id: "dlabsos-production-v1".to_string(),
        offer_id: "offer-1".to_string(),
        seller_signer_pubkey: seller_pubkey.clone(),
        seller_cert_id: "cert-reseller-1".to_string(),
        signer_endpoint_binding_hash: "bb".repeat(32),
        seller_endpoint_id: "endpoint-seller-1".to_string(),
        seller_encryption_pubkey: "cc".repeat(32),
        product_id: "dlabsos-core".to_string(),
        kind: "lifetime".to_string(),
        term_days: None,
        currency: "idr".to_string(),
        amount_minor: 50000000,
        valid_from: 1000,
        valid_until: 5000,
        note: Some("Introductory lifetime pricing".to_string()),
        signature: String::new(),
        schema_version: 1,
    };

    offer.sign(&seed).unwrap();
    assert!(offer.verify_signature());

    // Validity window check
    assert!(offer.is_valid_at(1000));
    assert!(offer.is_valid_at(3000));
    assert!(offer.is_valid_at(5000));
    assert!(!offer.is_valid_at(999));
    assert!(!offer.is_valid_at(5001));
}

#[test]
fn test_order_request_sign_verify_roundtrip() {
    let buyer_seed = seed_hex(20);
    let (buyer_pubkey, _) = Canonical::keypair_from_seed(&buyer_seed).unwrap();

    let mut req = OrderRequest {
        network_id: "dlabsos-production-v1".to_string(),
        order_id: "order-100".to_string(),
        offer_hash: "dd".repeat(32),
        seller_endpoint_id: "endpoint-seller-1".to_string(),
        signer_endpoint_binding_hash: None,
        buyer_node_pubkey: buyer_pubkey.clone(),
        requested_product_id: "dlabsos-core".to_string(),
        requested_kind: "lifetime".to_string(),
        requested_term_days: None,
        accepted_terms_hash: "ee".repeat(32),
        buyer_reply_address: BuyerReplyAddress::new("endpoint-buyer-1", "ff".repeat(32), 10000),
        buyer_note: Some("Urgent deployment".to_string()),
        created_at: 1500,
        nonce: "nonce-100".to_string(),
        signature: String::new(),
        schema_version: 1,
    };

    req.sign(&buyer_seed).unwrap();
    assert!(req.verify_signature(&buyer_pubkey));

    let (other_pubkey, _) = Canonical::keypair_from_seed(&seed_hex(99)).unwrap();
    assert!(!req.verify_signature(&other_pubkey));
}

#[test]
fn test_order_accepted_and_approved_roundtrip() {
    let seller_seed = seed_hex(30);
    let (seller_pubkey, _) = Canonical::keypair_from_seed(&seller_seed).unwrap();

    // 1. OrderAccepted
    let mut accepted = OrderAccepted {
        network_id: "dlabsos-production-v1".to_string(),
        order_id: "order-100".to_string(),
        offer_hash: "dd".repeat(32),
        payment_amount_minor: 50000000,
        payment_currency: "idr".to_string(),
        payment_due_at: 3600,
        payment_instructions: "Transfer to Bank BCA 123456789".to_string(),
        signature: String::new(),
        schema_version: 1,
    };
    accepted.sign(&seller_seed).unwrap();
    assert!(accepted.verify_signature(&seller_pubkey));

    // 2. PaymentReported
    let buyer_seed = seed_hex(20);
    let (buyer_pubkey, _) = Canonical::keypair_from_seed(&buyer_seed).unwrap();
    let mut payment = PaymentReported {
        network_id: "dlabsos-production-v1".to_string(),
        order_id: "order-100".to_string(),
        transfer_reference: "TRF-2026-999".to_string(),
        transfer_time_claimed: 2000,
        amount_claimed: 50000000,
        proof_blob_id: None,
        reported_at: 2005,
        signature: String::new(),
        schema_version: 1,
    };
    payment.sign(&buyer_seed).unwrap();
    assert!(payment.verify_signature(&buyer_pubkey));

    // 3. OrderApproved
    let mut approved = OrderApproved {
        network_id: "dlabsos-production-v1".to_string(),
        order_id: "order-100".to_string(),
        license_id: "license-001".to_string(),
        license_event_hash: "11".repeat(32),
        approved_at: 2500,
        signature: String::new(),
        schema_version: 1,
    };
    approved.sign(&seller_seed).unwrap();
    assert!(approved.verify_signature(&seller_pubkey));
}

#[test]
fn test_package_release_and_artifact_verification() {
    let release_signer_seed = seed_hex(40);
    let (signer_pubkey, _) = Canonical::keypair_from_seed(&release_signer_seed).unwrap();

    let dummy_artifact = b"PK\x03\x04fake-zip-payload-for-release-test";
    let mut hasher = sha2::Sha256::new();
    sha2::Digest::update(&mut hasher, dummy_artifact);
    let artifact_hash = hex::encode(sha2::Digest::finalize(hasher));

    let mut release = PackageRelease {
        network_id: "dlabsos-production-v1".to_string(),
        release_id: "release-core-1.0.0".to_string(),
        product_id: "dlabsos-core".to_string(),
        version: "1.0.0".to_string(),
        artifact_hash: artifact_hash.clone(),
        artifact_size: dummy_artifact.len() as u64,
        artifact_format: "dlabsos-package-v2".to_string(),
        platform: "any".to_string(),
        min_kernel: "1.0.0".to_string(),
        max_kernel: None,
        manifest_hash: "22".repeat(32),
        source_protection: "none".to_string(),
        release_signer_cert_id: "cert-release-1".to_string(),
        issued_at: 1000,
        signature: String::new(),
        schema_version: 1,
    };

    release.sign(&release_signer_seed).unwrap();
    assert!(release.verify_signature(&signer_pubkey));

    // Artifact verification matches
    assert!(ArtifactVerifier::verify_bytes(dummy_artifact, &release).is_ok());

    // Tampered artifact bytes fail
    let tampered_bytes = b"PK\x03\x04tampered-payload";
    assert!(ArtifactVerifier::verify_bytes(tampered_bytes, &release).is_err());

    // PackageWithdrawal
    let mut withdrawal = PackageWithdrawal {
        network_id: "dlabsos-production-v1".to_string(),
        withdrawal_id: "withdrawal-1".to_string(),
        release_id: "release-core-1.0.0".to_string(),
        reason_code: "security-patch-superseded".to_string(),
        issued_at: 2000,
        release_signer_cert_id: "cert-release-1".to_string(),
        signature: String::new(),
        schema_version: 1,
    };
    withdrawal.sign(&release_signer_seed).unwrap();
    assert!(withdrawal.verify_signature(&signer_pubkey));
}
