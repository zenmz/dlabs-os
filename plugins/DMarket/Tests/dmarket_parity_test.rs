//! Native ports of the pure upstream DMarket tests: CatalogStructTest, OrderWireObjectsTest, CatalogVerifierTest,
//! ArtifactVerifierTest, package verification and ReleaseSignerSeparationTest.

use std::io::Write;

use dlabs_licensing::canonical::Canonical;
use dlabs_licensing::cert::{OperationalSignerCert, ReleaseSignerCert, ResellerCert, RootKey, RootPolicy, SignatureEntry, SignerEndpointBinding};
use dlabs_licensing::signed_struct::SignedStruct;
use dlabs_licensing::store::StoredCert;
use dmarket::catalog::{CatalogEnvelope, CatalogVerifier, CatalogWireCodec, ProductDefinition, VendorOffer};
use dmarket::order::{BuyerReplyAddress, OrderAccepted, OrderApproved, OrderRequest, PaymentReported, transition_allowed};
use dmarket::package::{ArtifactInspector, ArtifactVerifier, PackageEnvelope, PackageRelease, PackageVerifier, PackageWireCodec, PackageWithdrawal};
use dmarket::trust::{MemoryTrust, Trust};
use serde_json::json;

const NETWORK: &str = "dlabsos-production-v1";
const ROOT_SEEDS: [u32; 3] = [1, 2, 3];

fn seed_hex(n: u32) -> String {
    format!("{n:064x}")
}

fn pubkey(n: u32) -> String {
    Canonical::keypair_from_seed(&seed_hex(n)).unwrap().0
}

fn root_policy() -> RootPolicy {
    RootPolicy {
        network_id: NETWORK.into(),
        epoch: 1,
        root_keys: ROOT_SEEDS.iter().map(|n| RootKey { key_id: format!("r{n}"), pubkey: pubkey(*n) }).collect(),
        threshold: 2,
        valid_from: 1000,
        valid_until: None,
        schema_version: 1,
    }
}

fn root_sign(bytes: &[u8]) -> Vec<SignatureEntry> {
    ROOT_SEEDS
        .iter()
        .map(|n| SignatureEntry { key_id: format!("r{n}"), signature: Canonical::sign(bytes, &seed_hex(*n)).unwrap() })
        .collect()
}

fn operational(cert_id: &str, holder: u32, capabilities: &[&str], scope: &[&str]) -> StoredCert {
    let mut cert = OperationalSignerCert {
        network_id: NETWORK.into(),
        cert_id: cert_id.into(),
        holder_pubkey: pubkey(holder),
        capabilities: capabilities.iter().map(|c| c.to_string()).collect(),
        product_scope: scope.iter().map(|c| c.to_string()).collect(),
        quota: None,
        not_before: 1000,
        not_after: 999_999_999,
        root_epoch: 1,
        root_signatures: vec![],
        schema_version: 1,
    };
    cert.root_signatures = root_sign(&cert.signing_bytes().unwrap());
    StoredCert::Operational(cert)
}

fn reseller(cert_id: &str, holder: u32) -> StoredCert {
    let mut cert = ResellerCert {
        network_id: NETWORK.into(),
        cert_id: cert_id.into(),
        reseller_pubkey: pubkey(holder),
        display_name_hash: None,
        product_scope: vec!["*".into()],
        allowed_kinds: vec!["lifetime".into()],
        max_subscription_days: Some(365),
        base_quota: 5,
        reseller_agreement_hash: "ab".repeat(32),
        not_before: 1000,
        not_after: 999_999_999,
        root_epoch: 1,
        root_signatures: vec![],
        schema_version: 1,
    };
    cert.root_signatures = root_sign(&cert.signing_bytes().unwrap());
    StoredCert::Reseller(cert)
}

fn release_signer(cert_id: &str, holder: u32, scope: &[&str]) -> StoredCert {
    let mut cert = ReleaseSignerCert {
        network_id: NETWORK.into(),
        cert_id: cert_id.into(),
        holder_pubkey: pubkey(holder),
        product_scope: scope.iter().map(|c| c.to_string()).collect(),
        not_before: 1000,
        not_after: 999_999_999,
        root_epoch: 1,
        root_signatures: vec![],
        schema_version: 1,
    };
    cert.root_signatures = root_sign(&cert.signing_bytes().unwrap());
    StoredCert::ReleaseSigner(cert)
}

fn trust(certs: Vec<StoredCert>) -> MemoryTrust {
    MemoryTrust { certs, revoked: vec![], policies: vec![root_policy()] }
}

fn product(product_id: &str, publisher: &str, holder: u32, kinds: &[&str], terms: Option<Vec<i64>>) -> ProductDefinition {
    let mut product = ProductDefinition {
        network_id: NETWORK.into(),
        product_id: product_id.into(),
        display_name: "Produk Uji".into(),
        description: "deskripsi uji".into(),
        available_kinds: kinds.iter().map(|k| k.to_string()).collect(),
        allowed_terms_days: terms,
        min_kernel: "0.0.0".into(),
        max_kernel: None,
        terms_version: "v1".into(),
        terms_hash: "te".repeat(32),
        status: "active".into(),
        catalog_version: 1,
        published_at: 1000,
        publisher_cert_id: publisher.into(),
        signature: String::new(),
        schema_version: 1,
        category: None,
        tagline: None,
        icon: None,
        bundle_items: None,
        screenshots: None,
        assets: None,
    };
    product.signature = product.sign_with(&seed_hex(holder)).unwrap();
    product
}

fn binding(cert_id: &str, signer: u32, endpoint: u32) -> SignerEndpointBinding {
    let mut binding = SignerEndpointBinding {
        network_id: NETWORK.into(),
        binding_id: "binding-1".into(),
        signer_cert_id: cert_id.into(),
        signer_pubkey: pubkey(signer),
        endpoint_id: pubkey(endpoint),
        encryption_pubkey: "ee".repeat(32),
        binding_sequence: 1,
        not_before: 1000,
        not_after: 999_999_999,
        signature_by_signer_key: String::new(),
        signature_by_endpoint_key: None,
        schema_version: 1,
    };
    binding.signature_by_signer_key = binding.sign_with(&seed_hex(signer)).unwrap();
    binding
}

#[allow(clippy::too_many_arguments)]
fn offer(offer_id: &str, cert_id: &str, holder: u32, binding: &SignerEndpointBinding, product_id: &str, kind: &str, term: Option<i64>, window: (i64, i64)) -> VendorOffer {
    let mut offer = VendorOffer {
        network_id: NETWORK.into(),
        offer_id: offer_id.into(),
        seller_signer_pubkey: pubkey(holder),
        seller_cert_id: cert_id.into(),
        signer_endpoint_binding_hash: binding.content_hash().unwrap(),
        seller_endpoint_id: binding.endpoint_id.clone(),
        seller_encryption_pubkey: binding.encryption_pubkey.clone(),
        product_id: product_id.into(),
        kind: kind.into(),
        term_days: term,
        currency: "idr".into(),
        amount_minor: 10_000,
        valid_from: window.0,
        valid_until: window.1,
        note: None,
        original_amount_minor: None,
        payment_channels: None,
        signature: String::new(),
        schema_version: 1,
    };
    offer.signature = offer.sign_with(&seed_hex(holder)).unwrap();
    offer
}

// ---------------- CatalogStructTest ----------------

#[test]
fn product_definition_sign_verify_round_trip_and_rejects_forgery() {
    let product = product("dlabsos-core", "publisher-1", 10, &["lifetime"], None);
    assert!(product.signature_valid_for(&product.signature, &pubkey(10)));
    assert!(!product.signature_valid_for(&product.signature, &pubkey(999)));

    let decoded = ProductDefinition::from_array(&product.to_array()).unwrap();
    assert_eq!(decoded, product);
}

#[test]
fn content_hash_is_canonical_and_stable_without_signature() {
    let a = product("dlabsos-core", "publisher-1", 10, &["lifetime"], None);
    let mut b = a.clone();
    b.signature = "00".repeat(64);
    assert_eq!(a.content_hash().unwrap(), b.content_hash().unwrap(), "signature is not part of the content hash");
    let mut c = a.clone();
    c.catalog_version = 2;
    assert_ne!(a.content_hash().unwrap(), c.content_hash().unwrap());
    assert_eq!(a.to_array()["compatibility"], json!({ "min_kernel": "0.0.0", "max_kernel": null }));
}

#[test]
fn vendor_offer_round_trip_and_validity_window() {
    let b = binding("seller-1", 20, 21);
    let offer = offer("offer-1", "seller-1", 20, &b, "dlabsos-core", "lifetime", None, (1000, 2000));
    assert!(offer.signature_valid_for(&offer.signature, &offer.seller_signer_pubkey));
    assert_eq!(VendorOffer::from_array(&offer.to_array()).unwrap(), offer);
    assert!(offer.is_valid_at(1000) && offer.is_valid_at(2000));
    assert!(!offer.is_valid_at(999) && !offer.is_valid_at(2001));

    match CatalogWireCodec::decode_envelope(&CatalogWireCodec::encode_offer(&offer, &b)) {
        Some(CatalogEnvelope::Offer { offer: decoded, binding: decoded_binding }) => {
            assert_eq!(decoded, offer);
            assert_eq!(decoded_binding, b);
        }
        other => panic!("unexpected envelope {other:?}"),
    }
    assert!(CatalogWireCodec::decode_envelope(&json!({ "kind": "vendor-offer", "data": offer.to_array() })).is_none(), "an offer needs its binding");
}

// ---------------- OrderWireObjectsTest ----------------

#[test]
fn order_request_sign_verify_round_trip_and_rejects_forgery() {
    let request = OrderRequest {
        network_id: NETWORK.into(),
        order_id: "order-1".into(),
        offer_hash: "aa".repeat(32),
        seller_endpoint_id: "seller-endpoint".into(),
        signer_endpoint_binding_hash: "bb".repeat(32),
        buyer_node_pubkey: pubkey(40),
        requested_product_id: "dlabsos-core".into(),
        requested_kind: "lifetime".into(),
        requested_term_days: None,
        accepted_terms_hash: "cc".repeat(32),
        buyer_reply_address: BuyerReplyAddress { endpoint_id: "buyer-endpoint".into(), encryption_pubkey: "dd".repeat(32), valid_until: 9999 },
        buyer_note: Some("tolong cepat".into()),
        created_at: 1500,
        nonce: "ff".repeat(16),
        signature: String::new(),
        schema_version: 1,
    }
    .signed_with(&seed_hex(40))
    .unwrap();

    assert!(request.signature_valid_for(&request.signature, &pubkey(40)));
    assert!(!request.signature_valid_for(&request.signature, &pubkey(41)));
    let decoded = OrderRequest::from_array(&request.to_array()).unwrap();
    assert_eq!(decoded, request);
    assert_eq!(request.to_array()["buyer_reply_address"]["endpoint_id"], "buyer-endpoint");
}

#[test]
fn accepted_payment_and_approved_round_trip() {
    let accepted = OrderAccepted {
        network_id: NETWORK.into(),
        order_id: "order-1".into(),
        accepted_offer_hash: "aa".repeat(32),
        amount_minor: 150_000,
        currency: "idr".into(),
        payment_deadline: 9999,
        payment_instructions: "BCA 123".into(),
        signature: String::new(),
        schema_version: 1,
    }
    .signed_with(&seed_hex(50))
    .unwrap();
    assert!(accepted.signature_valid_for(&accepted.signature, &pubkey(50)));
    assert_eq!(OrderAccepted::from_array(&accepted.to_array()).unwrap(), accepted);

    let reported = PaymentReported {
        network_id: NETWORK.into(),
        order_id: "order-1".into(),
        transfer_reference: "TRX-1".into(),
        transfer_time_claimed: 1600,
        amount_claimed: 150_000,
        proof_blob_id: None,
        payment_channel: None,
        signature: String::new(),
        schema_version: 1,
    }
    .signed_with(&seed_hex(40))
    .unwrap();
    assert!(reported.signature_valid_for(&reported.signature, &pubkey(40)));
    assert_eq!(PaymentReported::from_array(&reported.to_array()).unwrap(), reported);
    assert!(reported.to_array().get("reported_at").is_none(), "upstream payload has no reported_at");
    assert!(reported.to_array().get("payment_channel").is_none(), "a v1 report keeps its hash");

    // The chosen channel is signed with the report and round-trips.
    let mut channelled = reported.clone();
    channelled.payment_channel = Some(json!({ "kind": "bank_transfer", "label": "BCA" }));
    let channelled = channelled.signed_with(&seed_hex(40)).unwrap();
    assert_ne!(channelled.content_hash().unwrap(), reported.content_hash().unwrap());
    assert_eq!(PaymentReported::from_array(&channelled.to_array()).unwrap(), channelled);

    let approved = OrderApproved {
        network_id: NETWORK.into(),
        order_id: "order-1".into(),
        approval_id: "appr-1".into(),
        license_id: "lic-1".into(),
        license_event_hash: "ee".repeat(32),
        approved_at: 1700,
        signature: String::new(),
        schema_version: 1,
    }
    .signed_with(&seed_hex(50))
    .unwrap();
    assert!(approved.signature_valid_for(&approved.signature, &pubkey(50)));
    assert_eq!(OrderApproved::from_array(&approved.to_array()).unwrap(), approved);
}

#[test]
fn order_state_machine_matches_upstream_verticals() {
    assert!(transition_allowed("license", "submitted", "accepted"));
    assert!(transition_allowed("license", "submitted", "cancelled"));
    assert!(transition_allowed("license", "submitted", "approved"), "a free offer is approved without accept or payment");
    assert!(transition_allowed("license", "payment_reported", "approved"));
    assert!(transition_allowed("license", "approved", "delivered"));
    assert!(!transition_allowed("license", "payment_reported", "shipped"));
    assert!(!transition_allowed("marketplace", "payment_reported", "approved"), "physical goods never reach approved");
    assert!(!transition_allowed("marketplace", "submitted", "approved"), "physical goods have no free-offer shortcut");
    assert!(!transition_allowed("license", "accepted", "cancelled"));
}

// ---------------- CatalogVerifierTest ----------------

#[test]
fn verify_product_valid_missing_capability_revoked_and_forged() {
    let t = trust(vec![operational("publisher-1", 10, &["catalog.publish"], &["*"]), operational("publisher-2", 11, &["license.issue"], &["*"])]);
    let verifier = CatalogVerifier::new(&t);

    let ok = verifier.verify_product(&product("dlabsos-core", "publisher-1", 10, &["lifetime"], None), 1500).unwrap();
    assert!(ok.valid, "{:?}", ok.reason);

    let missing = verifier.verify_product(&product("dlabsos-core", "cert-belum-ada", 10, &["lifetime"], None), 1500).unwrap();
    assert!(!missing.valid && missing.is_missing());

    let no_cap = verifier.verify_product(&product("dlabsos-core", "publisher-2", 11, &["lifetime"], None), 1500).unwrap();
    assert!(!no_cap.valid && !no_cap.is_missing());
    assert!(no_cap.reason.unwrap().contains("catalog.publish"));

    let mut forged = product("dlabsos-core", "publisher-1", 10, &["lifetime"], None);
    forged.signature = forged.sign_with(&seed_hex(999)).unwrap();
    assert!(verifier.verify_product(&forged, 1500).unwrap().reason.unwrap().contains("signature"));

    let mut revoked = t.clone();
    revoked.revoked.push("publisher-1".into());
    let result = CatalogVerifier::new(&revoked).verify_product(&product("dlabsos-core", "publisher-1", 10, &["lifetime"], None), 1500).unwrap();
    assert!(!result.valid && !result.is_missing(), "revoked = rejected, not quarantined");
    assert!(result.reason.unwrap().contains("revoked"));
}

fn offer_fixture(scope: &[&str]) -> (MemoryTrust, ProductDefinition, SignerEndpointBinding) {
    let t = trust(vec![operational("seller-1", 20, &["catalog.publish"], scope)]);
    let p = product("dlabsos-core", "seller-1", 20, &["lifetime", "subscription"], Some(vec![30, 365]));
    (t, p, binding("seller-1", 20, 21))
}

#[test]
fn verify_offer_valid_and_each_rejection_reason() {
    let (t, p, b) = offer_fixture(&["*"]);
    let v = CatalogVerifier::new(&t);
    let reason = |o: &VendorOffer, b: &SignerEndpointBinding, p: &ProductDefinition, now: i64| {
        let r = v.verify_offer(o, b, p, now).unwrap();
        assert!(!r.valid);
        r.reason.unwrap()
    };

    let valid = offer("offer-1", "seller-1", 20, &b, "dlabsos-core", "lifetime", None, (1000, 999_999_999));
    let ok = v.verify_offer(&valid, &b, &p, 1500).unwrap();
    assert!(ok.valid, "{:?}", ok.reason);
    assert!(b.signature_by_endpoint_key.is_none() && b.is_fully_valid(), "no endpoint-key signature is still fully valid");

    let lifetime_only = product("produk-lifetime-saja", "seller-1", 20, &["lifetime"], None);
    let sub = offer("offer-2", "seller-1", 20, &b, "produk-lifetime-saja", "subscription", Some(30), (1000, 999_999_999));
    assert!(reason(&sub, &b, &lifetime_only, 1500).contains("available_kinds"));

    let bad_term = offer("offer-3", "seller-1", 20, &b, "dlabsos-core", "subscription", Some(999), (1000, 999_999_999));
    assert!(reason(&bad_term, &b, &p, 1500).contains("allowed_terms_days"));

    // Expiry is a sale window, not a forgery: an old version still verifies, and only "not yet
    // started" is refused (the version rules live in the store, not the verifier).
    let expired = offer("offer-4", "seller-1", 20, &b, "dlabsos-core", "lifetime", None, (1000, 2000));
    assert!(v.verify_offer(&expired, &b, &p, 5000).unwrap().valid, "an expired version still verifies");
    let not_started = offer("offer-5", "seller-1", 20, &b, "dlabsos-core", "lifetime", None, (4000, 9_999_999_999));
    assert!(reason(&not_started, &b, &p, 1500).contains("not yet started"));

    let other = product("produk-lain", "seller-1", 20, &["lifetime"], None);
    assert!(reason(&valid, &b, &other, 1500).contains("product_id"));

    let mut tampered = b.clone();
    tampered.signature_by_signer_key = "00".repeat(64);
    let tampered_offer = offer("offer-6", "seller-1", 20, &tampered, "dlabsos-core", "lifetime", None, (1000, 999_999_999));
    assert!(reason(&tampered_offer, &tampered, &p, 1500).contains("SignerEndpointBinding"));

    let mut revoked = t.clone();
    revoked.revoked.push("seller-1".into());
    let r = CatalogVerifier::new(&revoked).verify_offer(&valid, &b, &p, 1500).unwrap();
    assert!(!r.is_missing() && r.reason.unwrap().contains("revoked"));
}

#[test]
fn verify_offer_rejects_bad_root_signature_and_out_of_scope_cert() {
    let (t, p, b) = offer_fixture(&["produk-lain"]);
    let o = offer("offer-1", "seller-1", 20, &b, "dlabsos-core", "lifetime", None, (1000, 999_999_999));
    assert!(CatalogVerifier::new(&t).verify_offer(&o, &b, &p, 1500).unwrap().reason.unwrap().contains("product_scope"));

    let (mut t, p, b) = offer_fixture(&["*"]);
    if let StoredCert::Operational(cert) = &mut t.certs[0] {
        cert.root_signatures = vec![SignatureEntry { key_id: "r1".into(), signature: "00".repeat(64) }];
    }
    let o = offer("offer-1", "seller-1", 20, &b, "dlabsos-core", "lifetime", None, (1000, 999_999_999));
    assert!(CatalogVerifier::new(&t).verify_offer(&o, &b, &p, 1500).unwrap().reason.unwrap().contains("root-signed"));
}

#[test]
fn reseller_offer_bounded_by_its_cert_kinds() {
    let t = trust(vec![reseller("reseller-1", 30)]);
    let b = binding("reseller-1", 30, 31);
    let p = product("dlabsos-core", "admin", 1, &["lifetime", "subscription"], Some(vec![30]));
    let ok = offer("offer-r", "reseller-1", 30, &b, "dlabsos-core", "lifetime", None, (1000, 999_999_999));
    assert!(CatalogVerifier::new(&t).verify_offer(&ok, &b, &p, 1500).unwrap().valid);
    let sub = offer("offer-r2", "reseller-1", 30, &b, "dlabsos-core", "subscription", Some(30), (1000, 999_999_999));
    assert!(CatalogVerifier::new(&t).verify_offer(&sub, &b, &p, 1500).unwrap().reason.unwrap().contains("allowed_kinds"));
}

// ---------------- ReleaseSignerSeparationTest ----------------

#[test]
fn release_signer_never_resolves_on_the_catalog_path() {
    let t = trust(vec![release_signer("rel-signer", 60, &["*"])]);
    assert!(t.resolve("rel-signer").unwrap().is_none());
    assert!(matches!(t.resolve_release_signer("rel-signer").unwrap(), Some(StoredCert::ReleaseSigner(_))));

    let as_publisher = CatalogVerifier::new(&t).verify_product(&product("dlabsos-core", "rel-signer", 60, &["lifetime"], None), 1500).unwrap();
    assert!(as_publisher.is_missing(), "a release signer is not a catalog publisher");

    let b = binding("rel-signer", 60, 61);
    let p = product("dlabsos-core", "admin", 1, &["lifetime"], None);
    let o = offer("offer-x", "rel-signer", 60, &b, "dlabsos-core", "lifetime", None, (1000, 999_999_999));
    assert!(!CatalogVerifier::new(&t).verify_offer(&o, &b, &p, 1500).unwrap().valid);
}

// ---------------- Package verification ----------------

fn release(release_id: &str, product_id: &str, cert_id: &str, holder: u32, platform: &str, format: &str) -> PackageRelease {
    let mut release = PackageRelease {
        network_id: NETWORK.into(),
        release_id: release_id.into(),
        product_id: product_id.into(),
        version: "1.0.0".into(),
        artifact_hash: "ab".repeat(32),
        artifact_size: 4096,
        artifact_format: format.into(),
        platform: platform.into(),
        min_kernel: "0.0.0".into(),
        max_kernel: None,
        manifest_hash: "cd".repeat(32),
        source_protection: "none".into(),
        release_signer_cert_id: cert_id.into(),
        issued_at: 1500,
        signature: String::new(),
        schema_version: 1,
    };
    release.signature = release.sign_with(&seed_hex(holder)).unwrap();
    release
}

#[test]
fn package_release_verification_rules() {
    let t = trust(vec![release_signer("rsc-1", 70, &["plugin:foo"]), operational("op-1", 71, &["catalog.publish"], &["*"])]);
    let p = product("plugin:foo", "op-1", 71, &["lifetime"], None);
    let v = PackageVerifier::new(&t);

    let ok = release("rel-1", "plugin:foo", "rsc-1", 70, "any", "dlabsos-plugin-zip");
    assert!(v.verify_release(&ok, &p, 1600).unwrap().valid);
    assert_eq!(PackageRelease::from_array(&ok.to_array()).unwrap(), ok);
    assert!(matches!(PackageWireCodec::decode_envelope(&PackageWireCodec::encode_release(&ok)), Some(PackageEnvelope::Release(_))));

    let by_operational = release("rel-2", "plugin:foo", "op-1", 71, "any", "dlabsos-plugin-zip");
    assert!(v.verify_release(&by_operational, &p, 1600).unwrap().is_missing(), "an operational cert is no release signer");

    let mut forged = ok.clone();
    forged.signature = forged.sign_with(&seed_hex(999)).unwrap();
    assert!(v.verify_release(&forged, &p, 1600).unwrap().reason.unwrap().contains("signature"));

    let other_scope = release("rel-3", "plugin:bar", "rsc-1", 70, "any", "dlabsos-plugin-zip");
    let bar = product("plugin:bar", "op-1", 71, &["lifetime"], None);
    assert!(v.verify_release(&other_scope, &bar, 1600).unwrap().reason.unwrap().contains("product_scope"));

    let unknown_format = release("rel-4", "plugin:foo", "rsc-1", 70, "any", "tarball");
    assert!(v.verify_release(&unknown_format, &p, 1600).unwrap().reason.unwrap().contains("artifact_format"));

    let mut revoked = t.clone();
    revoked.revoked.push("rsc-1".into());
    assert!(PackageVerifier::new(&revoked).verify_release(&ok, &p, 1600).unwrap().reason.unwrap().contains("revoked"));

    let mut withdrawal = PackageWithdrawal {
        network_id: NETWORK.into(),
        withdrawal_id: "wd-1".into(),
        release_id: "rel-1".into(),
        reason_code: "security".into(),
        issued_at: 1600,
        release_signer_cert_id: "rsc-1".into(),
        signature: String::new(),
        schema_version: 1,
    };
    withdrawal.signature = withdrawal.sign_with(&seed_hex(70)).unwrap();
    assert!(v.verify_withdrawal(&withdrawal, &ok, 1700).unwrap().valid);

    let foreign = trust(vec![release_signer("rsc-1", 70, &["plugin:foo"]), release_signer("rsc-other", 72, &["plugin:other"])]);
    let mut foreign_withdrawal = withdrawal.clone();
    foreign_withdrawal.release_signer_cert_id = "rsc-other".into();
    foreign_withdrawal.signature = foreign_withdrawal.sign_with(&seed_hex(72)).unwrap();
    assert!(!PackageVerifier::new(&foreign).verify_withdrawal(&foreign_withdrawal, &ok, 1700).unwrap().valid);

    assert!(ok.runs_on("macos") && !release("r", "plugin:foo", "rsc-1", 70, "windows", "dlabsos-plugin-zip").runs_on("linux"));
}

// ---------------- ArtifactVerifierTest ----------------

fn make_zip(manifest: &serde_json::Value, extra: &[(&str, &str)]) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buf);
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("manifest.json", options).unwrap();
        zip.write_all(manifest.to_string().as_bytes()).unwrap();
        for (name, content) in extra {
            zip.start_file(*name, options).unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }
    buf.into_inner()
}

fn release_for(bytes: &[u8]) -> PackageRelease {
    let facts = ArtifactInspector::inspect(bytes).unwrap();
    let mut r = release("rel-1", "plugin:foo", "rsc-1", 70, "any", "dlabsos-plugin-zip");
    r.artifact_hash = facts.artifact_hash;
    r.artifact_size = facts.artifact_size;
    r.manifest_hash = facts.manifest_hash;
    r
}

fn verify(r: &PackageRelease, bytes: &[u8], kernel: &str) -> dmarket::catalog::CatalogVerifyResult {
    ArtifactVerifier::verify(r, bytes, false, "macos", kernel)
}

#[test]
fn artifact_bytes_are_checked_like_upstream() {
    let zip = make_zip(&json!({ "slug": "foo", "name": "Foo" }), &[]);
    let r = release_for(&zip);
    assert!(verify(&r, &zip, "1.9.0").valid, "matching bytes are accepted");

    let tampered = make_zip(&json!({ "slug": "foo", "name": "Foo" }), &[("extra.txt", "payload tambahan")]);
    assert!(verify(&r, &tampered, "1.9.0").reason.unwrap().contains("sha256"));

    let mut swapped = r.clone();
    swapped.manifest_hash = "cd".repeat(32);
    assert!(verify(&swapped, &zip, "1.9.0").reason.unwrap().contains("manifest_hash"));

    let bar = make_zip(&json!({ "slug": "bar" }), &[]);
    assert!(verify(&release_for(&bar), &bar, "1.9.0").reason.unwrap().contains("product_id"));

    let mut size = r.clone();
    size.artifact_size = 999_999;
    assert!(verify(&size, &zip, "1.9.0").reason.unwrap().contains("size"));

    let mut platform = r.clone();
    platform.platform = "windows".into();
    assert!(verify(&platform, &zip, "1.9.0").reason.unwrap().contains("platform"));

    let mut too_old = r.clone();
    too_old.min_kernel = "2.0.0".into();
    assert!(verify(&too_old, &zip, "1.9.0").reason.unwrap().contains(">= 2.0.0"));
    let mut too_new = r.clone();
    too_new.max_kernel = Some("0.9.0".into());
    assert!(verify(&too_new, &zip, "1.9.0").reason.unwrap().contains("<= 0.9.0"));

    assert!(ArtifactVerifier::verify(&r, &zip, true, "macos", "1.9.0").reason.unwrap().contains("withdrawn"));
    assert!(verify(&r, b"ini bukan zip", "1.9.0").reason.unwrap().contains("unreadable"));

    let widget = make_zip(&json!({ "slug": "clock" }), &[]);
    let mut w = release_for(&widget);
    w.artifact_format = "dlabsos-widget-zip".into();
    w.product_id = "widget:clock".into();
    assert!(verify(&w, &widget, "1.9.0").valid, "legacy widget manifests map to widget:{{slug}}");
}

// ---------------- PaymentChannelsAndAssetsTest ----------------

use dmarket::storefront::{
    normalize_assets, normalize_channels, ASSET_MIMES, CHANNEL_KINDS, MAX_ASSETS, MAX_CHANNELS,
};

#[test]
fn every_channel_kind_normalizes_to_the_same_fixed_shape() {
    let raw = json!([
        { "kind": "bank_transfer", "label": "BCA", "account_name": "PT DLabs", "account_number": "1234567890", "note": "a.n. PT" },
        { "kind": "qris", "label": "QRIS Toko", "qris_blob_id": "ab".repeat(32) },
        { "kind": "ovo", "label": "OVO", "account_number": "0812", "note": "  " },
        { "kind": "gopay", "label": "GoPay", "account_number": "0813", "account_name": "Rani" },
    ]);
    let channels = normalize_channels(raw.as_array().unwrap()).unwrap();
    assert_eq!(channels.len(), 4);
    for channel in &channels {
        let keys: Vec<&str> = channel.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            ["kind", "label", "account_name", "account_number", "qris_blob_id", "note"],
            "fixed keys in fixed order: {channel}"
        );
    }
    assert_eq!(channels[1]["qris_blob_id"], json!("ab".repeat(32)));
    assert!(channels[1]["account_number"].is_null());
    assert!(channels[2]["note"].is_null(), "an all-space note is null");
    assert!(CHANNEL_KINDS.contains(&"gopay"));
}

#[test]
fn malformed_channel_lists_are_rejected_with_a_named_reason() {
    let qris_ok = "ab".repeat(32);
    let bank = json!({ "kind": "bank_transfer", "label": "BCA", "account_number": "1" });
    let cases: Vec<(serde_json::Value, &str)> = vec![
        (json!([]), "must not be empty"),
        (serde_json::Value::Array(vec![bank.clone(); MAX_CHANNELS + 1]), "at most 8"),
        (json!(["bca"]), "must be an object"),
        (json!([{ "kind": "bitcoin", "label": "x", "account_number": "1" }]), "kind is not one of"),
        (json!([{ "kind": "bank_transfer", "account_number": "1" }]), "label is required"),
        (json!([{ "kind": "bank_transfer", "label": "BCA" }]), "account_number is required"),
        (json!([{ "kind": "qris", "label": "QR" }]), "qris_blob_id must be the sha256"),
        (json!([{ "kind": "qris", "label": "QR", "qris_blob_id": "AB".repeat(32) }]), "qris_blob_id"),
        (json!([{ "kind": "ovo", "label": "x".repeat(65), "account_number": "1" }]), "exceeds 64"),
        (json!([{ "kind": "ovo", "label": "x", "account_number": 42 }]), "must be a string"),
        (json!([bank, { "kind": "bank_transfer", "label": "bca", "account_number": "2" }]), "repeats bank_transfer"),
    ];
    for (raw, expected) in cases {
        let error = normalize_channels(raw.as_array().unwrap()).unwrap_err();
        assert!(error.contains(expected), "expected {expected:?} in {error:?}");
    }
    let qris = json!([{ "kind": "qris", "label": "QR", "qris_blob_id": qris_ok }]);
    assert!(normalize_channels(qris.as_array().unwrap()).is_ok());
}

#[test]
fn an_offer_without_the_new_fields_keeps_its_v1_payload_and_hash() {
    let b = binding("seller-1", 20, 21);
    let offer = offer("offer-v1", "seller-1", 20, &b, "dlabsos-core", "lifetime", None, (1000, 999_999_999));
    let array = offer.to_array();
    assert!(array.get("original_amount_minor").is_none(), "absent, not null: {array}");
    assert!(array.get("payment_channels").is_none(), "absent, not null: {array}");
    // Pinned: adding a key when the field is None would change every stored v1 offer's hash.
    assert_eq!(
        offer.offer_hash(),
        "bef2475df1fdaaf0b676cb30bfff21556851b073b2371a412287610ab8497374"
    );
}

#[test]
fn a_signed_offer_with_channels_verifies_and_round_trips() {
    let (t, p, b) = offer_fixture(&["*"]);
    let mut offer = offer("offer-ch", "seller-1", 20, &b, "dlabsos-core", "lifetime", None, (1000, 999_999_999));
    offer.original_amount_minor = Some(15_000);
    offer.payment_channels = Some(
        normalize_channels(
            json!([{ "kind": "qris", "label": "QRIS Utama", "qris_blob_id": "cd".repeat(32) },
                   { "kind": "bank_transfer", "label": "BCA", "account_number": "123" }])
            .as_array()
            .unwrap(),
        )
        .unwrap(),
    );
    offer.signature = offer.sign_with(&seed_hex(20)).unwrap();

    assert!(CatalogVerifier::new(&t).verify_offer(&offer, &b, &p, 1500).unwrap().valid);
    let frame = CatalogWireCodec::encode_offer(&offer, &b);
    let Some(CatalogEnvelope::Offer { offer: decoded, .. }) = CatalogWireCodec::decode_envelope(&frame) else {
        panic!("offer envelope decodes");
    };
    assert_eq!(decoded, offer);
    assert_eq!(decoded.offer_hash(), offer.offer_hash());
    assert_eq!(decoded.to_array()["original_amount_minor"], json!(15_000));
}

#[test]
fn channels_that_are_not_canonical_are_rejected_not_repaired() {
    let (t, _, b) = offer_fixture(&["*"]);
    let p = product("dlabsos-core", "seller-1", 20, &["lifetime"], None);
    let mut v = CatalogVerifier::new(&t);

    let mut missing_key = offer("offer-nc1", "seller-1", 20, &b, "dlabsos-core", "lifetime", None, (1000, 999_999_999));
    missing_key.payment_channels = Some(vec![json!({ "kind": "bank_transfer", "label": "BCA", "account_number": "1" })]);
    missing_key.signature = missing_key.sign_with(&seed_hex(20)).unwrap();
    let reason = v.verify_offer(&missing_key, &b, &p, 1500).unwrap().reason.unwrap();
    assert!(reason.contains("payment_channels are malformed"), "{reason}");

    let mut extra_key = offer("offer-nc2", "seller-1", 20, &b, "dlabsos-core", "lifetime", None, (1000, 999_999_999));
    extra_key.payment_channels = Some(vec![json!({
        "kind": "bank_transfer", "label": "BCA", "account_name": null, "account_number": "1",
        "qris_blob_id": null, "note": null, "holder": "Rani"
    })]);
    extra_key.signature = extra_key.sign_with(&seed_hex(20)).unwrap();
    let reason = v.verify_offer(&extra_key, &b, &p, 1500).unwrap().reason.unwrap();
    assert!(reason.contains("payment_channels are malformed"), "{reason}");
}

#[test]
fn product_assets_must_be_canonical_images() {
    let t = trust(vec![operational("publisher-1", 10, &["catalog.publish"], &["*"])]);
    let mut v = CatalogVerifier::new(&t);
    let icon = json!({ "role": "icon", "blob_id": "ef".repeat(32), "mime": "image/png" });
    let banner = json!({ "role": "banner", "blob_id": "12".repeat(32), "mime": "image/webp" });

    let mut ok = product("dlabsos-core", "publisher-1", 10, &["lifetime"], None);
    ok.assets = Some(normalize_assets(&[icon.clone(), banner.clone()]).unwrap());
    ok.signature = ok.sign_with(&seed_hex(10)).unwrap();
    assert!(v.verify_product(&ok, 1500).unwrap().valid);

    let mut non_canonical = ok.clone();
    non_canonical.assets = Some(vec![json!({
        "role": "icon", "blob_id": "ef".repeat(32), "mime": "image/png", "caption": "logo"
    })]);
    non_canonical.signature = non_canonical.sign_with(&seed_hex(10)).unwrap();
    let reason = v.verify_product(&non_canonical, 1500).unwrap().reason.unwrap();
    assert!(reason.contains("assets are malformed"), "{reason}");

    for bad in [
        json!([{ "role": "poster", "blob_id": "ef".repeat(32), "mime": "image/png" }]),
        json!([{ "role": "icon", "blob_id": "EF".repeat(32), "mime": "image/png" }]),
        json!([{ "role": "icon", "blob_id": "ef".repeat(32), "mime": "image/gif" }]),
        serde_json::Value::Array(vec![
            json!({ "role": "icon", "blob_id": "ef".repeat(32), "mime": "image/png" });
            MAX_ASSETS + 1
        ]),
    ] {
        assert!(normalize_assets(bad.as_array().unwrap()).is_err(), "{bad}");
    }
    assert!(ASSET_MIMES.contains(&"image/svg+xml"));
    assert_eq!(dmarket::storefront::mime_for_filename("Logo.PNG"), Some("image/png"));
    assert_eq!(dmarket::storefront::mime_for_filename("readme.txt"), None);
}
