#![allow(clippy::unwrap_used, clippy::expect_used)]

use dlabs_commerce::order::wire::{OrderAccepted, OrderApproved, OrderRequest, PaymentReported};
use dlabs_commerce::order::BuyerReplyAddress;
use dlabs_licensing::signed_struct::SignedStruct;
use dlabs_licensing::Canonical;

#[test]
fn test_order_request_signing_and_verification() {
    let seed = "11".repeat(32);
    let (pubkey, _) = Canonical::keypair_from_seed(&seed).unwrap();

    let mut req = OrderRequest {
        network_id: "testnet".to_string(),
        order_id: "ord-001".to_string(),
        offer_hash: "offer-hash-abc".to_string(),
        seller_endpoint_id: "ep-seller-123".to_string(),
        signer_endpoint_binding_hash: None,
        buyer_node_pubkey: pubkey.clone(),
        requested_product_id: "prod-dtabula".to_string(),
        requested_kind: "commercial".to_string(),
        requested_term_days: Some(365),
        accepted_terms_hash: "terms-hash-xyz".to_string(),
        buyer_reply_address: BuyerReplyAddress::new("ep-buyer-456", "enc-pubkey-789", 1700000000),
        buyer_note: Some("Urgent deployment".to_string()),
        created_at: 1690000000,
        nonce: "unique-nonce-001".to_string(),
        signature: String::new(),
        schema_version: 1,
    };

    // Test SignedStruct content_hash and object_type
    assert_eq!(req.object_type(), "order-request");
    let hash = req.content_hash().unwrap();
    assert!(!hash.is_empty());

    // Sign
    let sig = req.sign(&seed).unwrap();
    assert_eq!(sig, req.signature);

    // Verify valid signature
    assert!(req.verify_signature(&pubkey));

    // Serialize to value and check JSON roundtrip
    let val = req.to_value().unwrap();
    assert_eq!(val["order_id"], "ord-001");
    assert_eq!(val["buyer_reply_address"]["endpoint_id"], "ep-buyer-456");

    // Tampered payload fails verification
    let mut tampered = req.clone();
    tampered.requested_product_id = "prod-tampered".to_string();
    assert!(!tampered.verify_signature(&pubkey));

    // Wrong pubkey fails verification
    let other_seed = "22".repeat(32);
    let (other_pubkey, _) = Canonical::keypair_from_seed(&other_seed).unwrap();
    assert!(!req.verify_signature(&other_pubkey));
}

#[test]
fn test_order_accepted_signing_and_verification() {
    let seed = "33".repeat(32);
    let (pubkey, _) = Canonical::keypair_from_seed(&seed).unwrap();

    let mut accepted = OrderAccepted {
        network_id: "testnet".to_string(),
        order_id: "ord-001".to_string(),
        accepted_offer_hash: "offer-hash-abc".to_string(),
        amount_minor: 50000,
        currency: "IDR".to_string(),
        payment_deadline: 1700000000,
        payment_instructions: "Bank BCA 123456789 a.n. DLabs".to_string(),
        signature: String::new(),
        schema_version: 1,
    };

    assert_eq!(accepted.object_type(), "order-accepted");
    let hash = accepted.content_hash().unwrap();
    assert!(!hash.is_empty());

    let sig = accepted.sign(&seed).unwrap();
    assert_eq!(sig, accepted.signature);

    assert!(accepted.verify_signature(&pubkey));

    // Tampering amount fails verification
    let mut tampered = accepted.clone();
    tampered.amount_minor = 10000;
    assert!(!tampered.verify_signature(&pubkey));
}

#[test]
fn test_payment_reported_signing_and_verification() {
    let seed = "44".repeat(32);
    let (pubkey, _) = Canonical::keypair_from_seed(&seed).unwrap();

    let mut payment = PaymentReported {
        network_id: "testnet".to_string(),
        order_id: "ord-001".to_string(),
        transfer_reference: "TRF-998877".to_string(),
        transfer_time_claimed: 1690005000,
        amount_claimed: 50000,
        proof_blob_id: Some("blob-receipt-123".to_string()),
        payment_channel: None,
        signature: String::new(),
        schema_version: 1,
    };

    assert_eq!(payment.object_type(), "payment-reported");
    // A v1 report has no channel key at all: adding one when the field is None would change every hash.
    assert!(payment.payload().unwrap().get("payment_channel").is_none());
    let v1_hash = payment.content_hash().unwrap();
    payment.payment_channel = Some(serde_json::json!({ "kind": "qris", "label": "QRIS" }));
    assert_ne!(payment.content_hash().unwrap(), v1_hash, "the chosen channel is signed");
    payment.payment_channel = None;
    assert_eq!(payment.content_hash().unwrap(), v1_hash, "and leaving it out restores the v1 hash");
    let hash = payment.content_hash().unwrap();
    assert!(!hash.is_empty());

    let sig = payment.sign(&seed).unwrap();
    assert_eq!(sig, payment.signature);

    assert!(payment.verify_signature(&pubkey));

    // Tampering transfer reference fails
    let mut tampered = payment.clone();
    tampered.transfer_reference = "TRF-FORGED".to_string();
    assert!(!tampered.verify_signature(&pubkey));
}

#[test]
fn test_order_approved_signing_and_verification() {
    let seed = "55".repeat(32);
    let (pubkey, _) = Canonical::keypair_from_seed(&seed).unwrap();

    let mut approved = OrderApproved {
        network_id: "testnet".to_string(),
        order_id: "ord-001".to_string(),
        approval_id: "appr-001".to_string(),
        license_id: "lic-prod-001".to_string(),
        license_event_hash: "hash-event-001".to_string(),
        approved_at: 1690010000,
        signature: String::new(),
        schema_version: 1,
    };

    assert_eq!(approved.object_type(), "order-approved");
    let hash = approved.content_hash().unwrap();
    assert!(!hash.is_empty());

    let sig = approved.sign(&seed).unwrap();
    assert_eq!(sig, approved.signature);

    assert!(approved.verify_signature(&pubkey));

    // Tampering license_id fails
    let mut tampered = approved.clone();
    tampered.license_id = "lic-forged-002".to_string();
    assert!(!tampered.verify_signature(&pubkey));
}
