#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{Cursor, Write};
use std::path::Path;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use base64::Engine;
use dlabs_config::Config;
use dlabs_db::DbPool;
use dlabs_jobs::JobQueue;
use dlabs_keyvault::{FailedAttemptTracker, HotKeyVault, KeyVaultPaths, MachineIdResolver};
use dlabs_licensing::canonical::Canonical;
use dlabs_licensing::capability::Capability;
use dlabs_licensing::cert::{
    OperationalSignerCert, ReleaseSignerCert, ResellerCert, RootKey, SignatureEntry, SignerEndpointBinding,
};
use dlabs_licensing::domain_separation::{
    NETWORK_ID, OBJECT_ORDER_ACCEPTED, OBJECT_ORDER_APPROVED, OBJECT_PACKAGE_RELEASE, OBJECT_PACKAGE_WITHDRAWAL,
    OBJECT_PRODUCT_DEFINITION, OBJECT_VENDOR_OFFER, SCHEMA_VERSION, TAG,
};
use dlabs_licensing::store::StoredCert;
use dlabs_licensing::{
    AuthorityEvent, AuthorityIngestPipeline, IngestOutcome, IssuerEvent, IssuerEventFields, LicenseBundle,
    LicensePayload, RootPolicyStore, SignedStruct,
};
use dlabs_p2p::{P2pConfig, P2pHandle, P2pNode};
use dlabs_plugin_host::permissions::PackagePermissions;
use dlabs_plugin_host::{CompileCache, HostEngine, PackageLimits, PluginHostManager};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tokio::sync::RwLock;
use tower::ServiceExt;

const DMARKET_WASM: &[u8] = include_bytes!("../../../plugins/DMarket/server/backend.wasm");
const BUYER_PASSPHRASE: &str = "very-secure-passphrase-buyer-1234";

const ROOT_SEEDS: [u32; 3] = [1, 2, 3];
const RESELLER_SEED: u32 = 13;
const SELLER_SEED: u32 = 40;
const SELLER_CERT_ID: &str = "seller-cert-1";
const RESELLER_CERT_ID: &str = "reseller-1";
const RELEASE_SIGNER_SEED: u32 = 50;
const RELEASE_SIGNER_CERT_ID: &str = "release-signer-1";

fn seed_hex(n: u32) -> String {
    format!("{n:064x}")
}

fn pubkey(n: u32) -> String {
    Canonical::keypair_from_seed(&seed_hex(n)).unwrap().0
}

fn root_keys() -> Vec<RootKey> {
    ROOT_SEEDS
        .iter()
        .map(|n| RootKey {
            key_id: format!("r{n}"),
            pubkey: pubkey(*n),
        })
        .collect()
}

fn root_sign(bytes: &[u8]) -> Vec<SignatureEntry> {
    ROOT_SEEDS
        .iter()
        .map(|n| SignatureEntry {
            key_id: format!("r{n}"),
            signature: Canonical::sign(bytes, &seed_hex(*n)).unwrap(),
        })
        .collect()
}

fn sign_struct(object_type: &str, payload: &Value, signer_seed: u32) -> String {
    let bytes = Canonical::signing_bytes(TAG, object_type, payload).unwrap();
    Canonical::sign(&bytes, &seed_hex(signer_seed)).unwrap()
}

fn cert_issue_event(event_id: &str, sequence: u64, prev: Option<String>, cert: &StoredCert) -> AuthorityEvent {
    let mut event = AuthorityEvent {
        network_id: NETWORK_ID.into(),
        event_id: event_id.into(),
        action: "cert-issue".into(),
        authority_id: "root:epoch1".into(),
        authority_pubkey: None,
        authority_sequence: sequence,
        prev_authority_hash: prev,
        payload: cert.to_value(),
        root_epoch: 1,
        signature: None,
        root_signatures: Some(vec![]),
        schema_version: SCHEMA_VERSION,
    };
    event.root_signatures = Some(root_sign(&event.signing_bytes().unwrap()));
    event
}

fn operational_cert() -> StoredCert {
    let mut cert = OperationalSignerCert {
        network_id: NETWORK_ID.into(),
        cert_id: SELLER_CERT_ID.into(),
        holder_pubkey: pubkey(SELLER_SEED),
        capabilities: vec![
            Capability::CatalogPublish.as_str().into(),
            Capability::LicenseIssue.as_str().into(),
            Capability::LicenseRenew.as_str().into(),
        ],
        product_scope: vec!["*".into()],
        quota: None,
        not_before: 1000,
        not_after: 9_999_999_999,
        root_epoch: 1,
        root_signatures: vec![],
        schema_version: SCHEMA_VERSION,
    };
    cert.root_signatures = root_sign(&cert.signing_bytes().unwrap());
    StoredCert::Operational(cert)
}

fn reseller_cert() -> StoredCert {
    let mut cert = ResellerCert {
        network_id: NETWORK_ID.into(),
        cert_id: RESELLER_CERT_ID.into(),
        reseller_pubkey: pubkey(RESELLER_SEED),
        display_name_hash: None,
        product_scope: vec!["*".into()],
        allowed_kinds: vec!["lifetime".into(), "subscription".into()],
        max_subscription_days: Some(365),
        base_quota: 10,
        reseller_agreement_hash: "ab".repeat(32),
        not_before: 1000,
        not_after: 9_999_999_999,
        root_epoch: 1,
        root_signatures: vec![],
        schema_version: SCHEMA_VERSION,
    };
    cert.root_signatures = root_sign(&cert.signing_bytes().unwrap());
    StoredCert::Reseller(cert)
}

fn release_signer_cert() -> StoredCert {
    let mut cert = ReleaseSignerCert {
        network_id: NETWORK_ID.into(),
        cert_id: RELEASE_SIGNER_CERT_ID.into(),
        holder_pubkey: pubkey(RELEASE_SIGNER_SEED),
        product_scope: vec!["*".into()],
        not_before: 1000,
        not_after: 9_999_999_999,
        root_epoch: 1,
        root_signatures: vec![],
        schema_version: SCHEMA_VERSION,
    };
    cert.root_signatures = root_sign(&cert.signing_bytes().unwrap());
    StoredCert::ReleaseSigner(cert)
}

fn signed_product_envelope(product_id: &str, publisher_cert_id: &str, signer_seed: u32) -> Value {
    let payload = json!({
        "schema_version": SCHEMA_VERSION,
        "network_id": NETWORK_ID,
        "product_id": product_id,
        "display_name": format!("Product {product_id}"),
        "description": format!("Description for {product_id}"),
        "available_kinds": ["lifetime", "subscription"],
        "allowed_terms_days": [30, 365],
        "compatibility": { "min_kernel": "0.0.0", "max_kernel": null },
        "terms_version": "v1",
        "terms_hash": "te".repeat(32),
        "status": "active",
        "catalog_version": 1,
        "published_at": 1000,
        "publisher_cert_id": publisher_cert_id,
    });
    let mut data = payload.clone();
    data["signature"] = json!(sign_struct(OBJECT_PRODUCT_DEFINITION, &payload, signer_seed));
    json!({
        "kind": "product-definition",
        "data": data,
    })
}

fn signed_offer_envelope(
    offer_id: &str,
    product_id: &str,
    seller_endpoint_id: &str,
) -> (Value, String) {
    let mut binding = SignerEndpointBinding {
        network_id: NETWORK_ID.into(),
        binding_id: format!("binding-{offer_id}"),
        signer_cert_id: SELLER_CERT_ID.into(),
        signer_pubkey: pubkey(SELLER_SEED),
        endpoint_id: seller_endpoint_id.into(),
        encryption_pubkey: "ee".repeat(32),
        binding_sequence: 1,
        not_before: 1000,
        not_after: 9_999_999_999,
        signature_by_signer_key: String::new(),
        signature_by_endpoint_key: None,
        schema_version: SCHEMA_VERSION,
    };
    binding.signature_by_signer_key = binding.sign_with(&seed_hex(SELLER_SEED)).unwrap();

    let payload = json!({
        "schema_version": SCHEMA_VERSION,
        "network_id": NETWORK_ID,
        "offer_id": offer_id,
        "seller_signer_pubkey": pubkey(SELLER_SEED),
        "seller_cert_id": SELLER_CERT_ID,
        "signer_endpoint_binding_hash": binding.content_hash().unwrap(),
        "seller_endpoint_id": seller_endpoint_id,
        "seller_encryption_pubkey": binding.encryption_pubkey,
        "product_id": product_id,
        "kind": "lifetime",
        "term_days": null,
        "currency": "IDR",
        "amount_minor": 15_000_000,
        "valid_from": 1000,
        "valid_until": 9_999_999_999i64,
        "note": "Official offer",
    });
    let canonical_offer = Canonical::encode(&payload).unwrap();
    let offer_hash = Canonical::sha256_hex(canonical_offer.as_bytes());
    let mut offer_data = payload.clone();
    offer_data["signature"] = json!(sign_struct(OBJECT_VENDOR_OFFER, &payload, SELLER_SEED));

    let envelope = json!({
        "kind": "vendor-offer",
        "data": offer_data,
        "signer_endpoint_binding": serde_json::to_value(&binding).unwrap(),
    });
    (envelope, offer_hash)
}

/// The same signed product with storefront metadata merged into the payload (assets are hashed when present).
fn signed_product_envelope_with(product_id: &str, publisher_cert_id: &str, signer_seed: u32, extra: Value) -> Value {
    let mut payload = json!({
        "schema_version": SCHEMA_VERSION,
        "network_id": NETWORK_ID,
        "product_id": product_id,
        "display_name": format!("Product {product_id}"),
        "description": format!("Description for {product_id}"),
        "available_kinds": ["lifetime", "subscription"],
        "allowed_terms_days": [30, 365],
        "compatibility": { "min_kernel": "0.0.0", "max_kernel": null },
        "terms_version": "v1",
        "terms_hash": "te".repeat(32),
        "status": "active",
        "catalog_version": 1,
        "published_at": 1000,
        "publisher_cert_id": publisher_cert_id,
    });
    if let Some(fields) = extra.as_object() {
        for (key, value) in fields {
            payload[key] = value.clone();
        }
    }
    let mut data = payload.clone();
    data["signature"] = json!(sign_struct(OBJECT_PRODUCT_DEFINITION, &payload, signer_seed));
    json!({ "kind": "product-definition", "data": data })
}

/// The same signed offer with payment channels merged into the payload.
fn signed_offer_envelope_with(
    offer_id: &str,
    product_id: &str,
    seller_endpoint_id: &str,
    extra: Value,
) -> (Value, String) {
    let mut binding = SignerEndpointBinding {
        network_id: NETWORK_ID.into(),
        binding_id: format!("binding-{offer_id}"),
        signer_cert_id: SELLER_CERT_ID.into(),
        signer_pubkey: pubkey(SELLER_SEED),
        endpoint_id: seller_endpoint_id.into(),
        encryption_pubkey: "ee".repeat(32),
        binding_sequence: 1,
        not_before: 1000,
        not_after: 9_999_999_999,
        signature_by_signer_key: String::new(),
        signature_by_endpoint_key: None,
        schema_version: SCHEMA_VERSION,
    };
    binding.signature_by_signer_key = binding.sign_with(&seed_hex(SELLER_SEED)).unwrap();

    let mut payload = json!({
        "schema_version": SCHEMA_VERSION,
        "network_id": NETWORK_ID,
        "offer_id": offer_id,
        "seller_signer_pubkey": pubkey(SELLER_SEED),
        "seller_cert_id": SELLER_CERT_ID,
        "signer_endpoint_binding_hash": binding.content_hash().unwrap(),
        "seller_endpoint_id": seller_endpoint_id,
        "seller_encryption_pubkey": binding.encryption_pubkey,
        "product_id": product_id,
        "kind": "lifetime",
        "term_days": null,
        "currency": "IDR",
        "amount_minor": 15_000_000,
        "valid_from": 1000,
        "valid_until": 9_999_999_999i64,
        "note": "Official offer",
    });
    if let Some(fields) = extra.as_object() {
        for (key, value) in fields {
            payload[key] = value.clone();
        }
    }
    let canonical_offer = Canonical::encode(&payload).unwrap();
    let offer_hash = Canonical::sha256_hex(canonical_offer.as_bytes());
    let mut offer_data = payload.clone();
    offer_data["signature"] = json!(sign_struct(OBJECT_VENDOR_OFFER, &payload, SELLER_SEED));
    let envelope = json!({
        "kind": "vendor-offer",
        "data": offer_data,
        "signer_endpoint_binding": serde_json::to_value(&binding).unwrap(),
    });
    (envelope, offer_hash)
}

fn build_package_zip(slug: &str, name: &str, product_id: Option<&str>) -> (Vec<u8>, String, String) {
    let mut manifest = json!({
        "slug": slug,
        "name": name,
        "version": "1.0.0",
        "description": format!("Test plugin {slug}"),
        "compat": { "min_kernel": "0.1.0" },
        "frontend": { "dist": "frontend/dist/main.js" }
    });
    if let Some(pid) = product_id {
        manifest["product_id"] = json!(pid);
    }
    let manifest_bytes = serde_json::to_vec(&manifest).unwrap();
    let manifest_hash = Canonical::sha256_hex(&manifest_bytes);

    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut cursor);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        writer.start_file("manifest.json", opts).unwrap();
        writer.write_all(&manifest_bytes).unwrap();
        writer.start_file("frontend/dist/main.js", opts).unwrap();
        writer.write_all(b"export function mount() { return null; }\n").unwrap();
        writer.finish().unwrap();
    }
    let zip_bytes = cursor.into_inner();
    let artifact_hash = Canonical::sha256_hex(&zip_bytes);
    (zip_bytes, artifact_hash, manifest_hash)
}

fn signed_release_envelope(
    release_id: &str,
    product_id: &str,
    version: &str,
    artifact_hash: &str,
    artifact_size: usize,
    manifest_hash: &str,
    issued_at: i64,
) -> Value {
    let payload = json!({
        "schema_version": SCHEMA_VERSION,
        "network_id": NETWORK_ID,
        "release_id": release_id,
        "product_id": product_id,
        "version": version,
        "artifact_hash": artifact_hash,
        "artifact_size": artifact_size as i64,
        "artifact_format": "dlabsos-plugin-zip",
        "platform": "any",
        "compatibility": { "min_kernel": "0.0.0", "max_kernel": null },
        "manifest_hash": manifest_hash,
        "source_protection": "none",
        "release_signer_cert_id": RELEASE_SIGNER_CERT_ID,
        "issued_at": issued_at,
    });
    let mut data = payload.clone();
    data["signature"] = json!(sign_struct(OBJECT_PACKAGE_RELEASE, &payload, RELEASE_SIGNER_SEED));
    json!({
        "kind": "package-release",
        "data": data,
    })
}

fn signed_withdrawal_envelope(withdrawal_id: &str, release_id: &str, reason_code: &str, issued_at: i64) -> Value {
    let payload = json!({
        "schema_version": SCHEMA_VERSION,
        "network_id": NETWORK_ID,
        "withdrawal_id": withdrawal_id,
        "release_id": release_id,
        "reason_code": reason_code,
        "issued_at": issued_at,
        "release_signer_cert_id": RELEASE_SIGNER_CERT_ID,
    });
    let mut data = payload.clone();
    data["signature"] = json!(sign_struct(OBJECT_PACKAGE_WITHDRAWAL, &payload, RELEASE_SIGNER_SEED));
    json!({
        "kind": "package-withdrawal",
        "data": data,
    })
}

fn signed_order_accepted_frame(order_id: &str, offer_hash: &str, sender: &str) -> Value {
    let payload = json!({
        "schema_version": SCHEMA_VERSION,
        "network_id": NETWORK_ID,
        "order_id": order_id,
        "accepted_offer_hash": offer_hash,
        "amount_minor": 15_000_000,
        "currency": "IDR",
        "payment_deadline": 9_999_999_999i64,
        "payment_instructions": "Transfer IDR 15,000,000 to BCA 1234567890",
    });
    let mut body = payload.clone();
    body["signature"] = json!(sign_struct(OBJECT_ORDER_ACCEPTED, &payload, SELLER_SEED));
    json!({
        "type": "mailbox",
        "app": "dmarket-order",
        "msg_type": "order-accepted",
        "id": format!("{order_id}:accepted"),
        "sender": sender,
        "payload": body.to_string(),
    })
}

fn signed_order_approved_frame(order_id: &str, license_id: &str, event_hash: &str, sender: &str) -> Value {
    let payload = json!({
        "schema_version": SCHEMA_VERSION,
        "network_id": NETWORK_ID,
        "order_id": order_id,
        "approval_id": format!("apr-{order_id}"),
        "license_id": license_id,
        "license_event_hash": event_hash,
        "approved_at": 1_700_000_000i64,
    });
    let mut body = payload.clone();
    body["signature"] = json!(sign_struct(OBJECT_ORDER_APPROVED, &payload, SELLER_SEED));
    json!({
        "type": "mailbox",
        "app": "dmarket-order",
        "msg_type": "order-approved",
        "id": format!("{order_id}:approved"),
        "sender": sender,
        "payload": body.to_string(),
    })
}

fn build_issuer_event(
    sequence: i64,
    prev_hash: Option<String>,
    action: &str,
    issue_counter: i64,
    payload: &LicensePayload,
    replaces: Option<String>,
) -> IssuerEvent {
    let event = IssuerEvent::new(IssuerEventFields {
        network_id: NETWORK_ID.into(),
        event_id: format!("ev-{sequence}-{}", payload.license_id),
        issuer_pubkey: pubkey(RESELLER_SEED),
        issuer_cert_id: RESELLER_CERT_ID.into(),
        sequence,
        prev_event_hash: prev_hash,
        issue_counter,
        action: action.into(),
        license_commitment: payload.commitment().unwrap(),
        replaces_commitment: replaces,
        issued_at: 2000 + sequence,
        authorization_refs: vec![],
        signature: None,
        schema_version: i64::from(SCHEMA_VERSION),
    })
    .unwrap();
    let sig = event.sign_with(&seed_hex(RESELLER_SEED)).unwrap();
    event.with_signature(sig)
}

struct TestFixture {
    app: axum::Router,
    state: dlabs_http::router::AppState,
    manager: Arc<PluginHostManager>,
    p2p_node: Option<Arc<P2pHandle>>,
    core_pool: sqlx::SqlitePool,
    dmarket_pool: sqlx::SqlitePool,
    seller_endpoint_id: String,
    authority_head: std::sync::Mutex<Option<String>>,
    authority_sequence: std::sync::Mutex<u64>,
    /// Holds one of the four wasm slots; 33 concurrent engines make the host trap a guest ("Guest plugin execution failed").
    _permit: tokio::sync::OwnedSemaphorePermit,
    _temp: tempfile::TempDir,
}

impl TestFixture {
    async fn seed_root_and_certs(&self) {
        let pool = self.core_pool.clone();
        let roots = RootPolicyStore::new(pool.clone());
        roots
            .save(root_keys(), 2, Some(1), Some(1000), Some(None))
            .await
            .expect("save test root policy");
        let authority = AuthorityIngestPipeline::new(pool, roots);

        let e1 = cert_issue_event("ae-seller", 1, None, &operational_cert());
        let h1 = e1.event_hash().unwrap();
        assert_eq!(authority.ingest(&e1).await.unwrap().outcome, IngestOutcome::Valid);

        let e2 = cert_issue_event("ae-reseller", 2, Some(h1), &reseller_cert());
        let h2 = e2.event_hash().unwrap();
        assert_eq!(authority.ingest(&e2).await.unwrap().outcome, IngestOutcome::Valid);

        let e3 = cert_issue_event("ae-release-signer", 3, Some(h2), &release_signer_cert());
        let h3 = e3.event_hash().unwrap();
        assert_eq!(authority.ingest(&e3).await.unwrap().outcome, IngestOutcome::Valid);
        *self.authority_head.lock().unwrap() = Some(h3);
    }

    async fn post_inbound(&self, envelope: Value) -> (StatusCode, Value) {
        let req = Request::builder()
            .uri("/api/plugins/dmarket/inbound")
            .method("POST")
            .header("content-type", "application/json")
            .body(Body::from(envelope.to_string()))
            .unwrap();
        let resp = self.app.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        let val: Value = serde_json::from_slice(&bytes).unwrap_or(json!({}));
        (status, val)
    }

    /// Issues a release-signer cert for a pubkey this node generated.
    async fn issue_release_signer_cert(&self, cert_id: &str, holder_pubkey: &str) {
        let pool = self.core_pool.clone();
        let roots = RootPolicyStore::new(pool.clone());
        let authority = AuthorityIngestPipeline::new(pool, roots);
        let head = self.authority_head.lock().unwrap().clone();
        let mut cert = match release_signer_cert() {
            StoredCert::ReleaseSigner(cert) => cert,
            _ => unreachable!(),
        };
        cert.cert_id = cert_id.to_string();
        cert.holder_pubkey = holder_pubkey.to_string();
        cert.product_scope = vec!["*".into()];
        cert.root_signatures = root_sign(&cert.signing_bytes().unwrap());
        let sequence = {
            let mut next = self.authority_sequence.lock().unwrap();
            *next += 1;
            *next
        };
        let event = cert_issue_event(&format!("ae-{cert_id}"), sequence, head, &StoredCert::ReleaseSigner(cert));
        let hash = event.event_hash().unwrap();
        let result = authority.ingest(&event).await.unwrap();
        assert_eq!(result.outcome, IngestOutcome::Valid, "{:?}", result.reason);
        *self.authority_head.lock().unwrap() = Some(hash.clone());
    }

    /// Issues an operational cert for a pubkey this node generated (the seller flow's missing half until governance ports).
    async fn issue_operational_cert(&self, cert_id: &str, holder_pubkey: &str) {
        let pool = self.core_pool.clone();
        let roots = RootPolicyStore::new(pool.clone());
        let authority = AuthorityIngestPipeline::new(pool, roots);
        let head = self.authority_head.lock().unwrap().clone();
        let mut cert = match operational_cert() {
            StoredCert::Operational(cert) => cert,
            _ => unreachable!(),
        };
        cert.cert_id = cert_id.to_string();
        cert.holder_pubkey = holder_pubkey.to_string();
        cert.root_signatures = root_sign(&cert.signing_bytes().unwrap());
        let sequence = {
            let mut next = self.authority_sequence.lock().unwrap();
            *next += 1;
            *next
        };
        let event = cert_issue_event(&format!("ae-{cert_id}"), sequence, head, &StoredCert::Operational(cert));
        let hash = event.event_hash().unwrap();
        let result = authority.ingest(&event).await.unwrap();
        assert_eq!(result.outcome, IngestOutcome::Valid, "{:?}", result.reason);
        *self.authority_head.lock().unwrap() = Some(hash.clone());
        *self.authority_head.lock().unwrap() = Some(hash);
    }

    async fn ingest_valid_product(&self, product_id: &str) {
        let (status, val) = self
            .post_inbound(signed_product_envelope(product_id, SELLER_CERT_ID, SELLER_SEED))
            .await;
        assert_eq!(status, StatusCode::OK, "product ingest failed: {val}");
        assert!(
            matches!(val["outcome"].as_str(), Some("valid" | "duplicate")),
            "unexpected product ingest outcome: {val}"
        );
    }

    async fn ingest_valid_offer(&self, offer_id: &str, product_id: &str) -> String {
        let (envelope, offer_hash) = signed_offer_envelope(offer_id, product_id, &self.seller_endpoint_id);
        let (status, val) = self.post_inbound(envelope).await;
        assert_eq!(status, StatusCode::OK, "offer ingest failed: {val}");
        assert_eq!(val["outcome"], "valid", "unexpected offer ingest outcome: {val}");
        offer_hash
    }
}

async fn start_test_p2p(dir: &Path) -> Arc<P2pHandle> {
    std::fs::create_dir_all(dir).unwrap();
    let config_path = dir.join("config.json");
    if !config_path.exists() {
        std::fs::write(&config_path, br#"{"relay_mode":"disabled"}"#).unwrap();
    }
    let config = P2pConfig::new(
        "127.0.0.1:0".parse().unwrap(),
        dir.join("identity.key"),
        config_path,
    );
    Arc::new(P2pNode::start(config).await.expect("start embedded p2p node"))
}

async fn setup_dmarket_fixture(with_p2p: bool) -> TestFixture {
    static WASM_SLOTS: std::sync::OnceLock<Arc<tokio::sync::Semaphore>> = std::sync::OnceLock::new();
    let slots = WASM_SLOTS.get_or_init(|| Arc::new(tokio::sync::Semaphore::new(4))).clone();
    let permit = slots.acquire_owned().await.expect("wasm slot");
    let temp_dir = tempfile::tempdir().expect("create tempdir");
    let workspace_root = temp_dir.path().to_path_buf();
    let storage_dir = workspace_root.join("storage");
    let packages_dir = workspace_root.join("packages");

    std::fs::create_dir_all(storage_dir.join("dlabs-os")).expect("create storage dir");
    std::fs::create_dir_all(packages_dir.join("dmarket")).expect("create package dir");
    std::fs::create_dir_all(workspace_root.join("plugins")).expect("create plugins dir");
    std::fs::create_dir_all(workspace_root.join("widgets")).expect("create widgets dir");

    // Seed the buyer key in KeyVault
    let envelope_path = KeyVaultPaths::envelope(&storage_dir, "buyer");
    let attempts_path = KeyVaultPaths::attempts(&storage_dir, "buyer");
    std::fs::create_dir_all(envelope_path.parent().unwrap()).unwrap();
    let vault = HotKeyVault::new(
        "buyer",
        NETWORK_ID,
        envelope_path,
        Arc::from(MachineIdResolver::detect()),
        FailedAttemptTracker::new(attempts_path),
    );
    vault.generate(BUYER_PASSPHRASE).expect("generate buyer key");

    // Initialize core database and run migrations
    let core_db_path = temp_dir.path().join("core.sqlite");
    let core_db_pool = DbPool::connect(&core_db_path).await.expect("connect core db");
    dlabs_db::migrate(&core_db_pool).await.expect("migrate core db");
    dlabs_jobs::init_jobs_table(&core_db_pool).await.expect("init core jobs table");

    let job_queue = Arc::new(JobQueue::new(core_db_pool.clone()));
    let engine = Arc::new(HostEngine::new().expect("create host engine"));
    let cache = Arc::new(CompileCache::new(workspace_root.join("cache")));

    let config = Arc::new(Config::for_data_dir(workspace_root.clone()));
    let license_resolver = Arc::new(RwLock::new(Some(
        dlabs_http::licensing_routes::package_license_resolver(core_db_pool.clone(), config.package_roots()),
    )));

    let mut p2p_handle_opt = None;
    let mut seller_endpoint_id = "11".repeat(32);
    if with_p2p {
        let node = start_test_p2p(&workspace_root.join("p2p")).await;
        seller_endpoint_id = node.endpoint_id().to_string();
        p2p_handle_opt = Some(node);
    }

    let services = dlabs_plugin_host::PluginHostServices {
        base_packages_dir: packages_dir,
        keyvault_storage: Some(storage_dir),
        license_resolver,
        p2p: p2p_handle_opt.clone(),
        event_bus: Arc::new(dlabs_events::EventBus::new(1024)),
        job_queue: Some(job_queue),
        ..Default::default()
    };
    let manager = Arc::new(PluginHostManager::with_services(
        engine,
        cache,
        Arc::new(services),
    ));

    let manifest: Value = serde_json::from_str(include_str!("../../../plugins/DMarket/manifest.json")).unwrap();
    let perms = PackagePermissions::from_manifest_value(&manifest).expect("parse dmarket manifest permissions");
    assert!(perms.feeds.contains("dmarket-catalog"));
    assert!(!perms.mailboxes.contains("dmarket-catalog"));
    assert!(!perms.kv);
    assert!(perms.files.is_empty());
    assert_eq!(perms.settings.len(), 1);
    assert!(perms.settings.contains("dmarket_mirror_enabled"));

    manager
        .load_package_with_options(
            "dmarket",
            "0.1.0",
            DMARKET_WASM,
            Some(PackageLimits::default()),
            Some(perms),
            None,
        )
        .await
        .expect("load dmarket package");

    // Every migration in filename order, the way the host applies them to an installed package.
    let migrations = [
        include_str!("../../../plugins/DMarket/server/migrations/0001_baseline.sql"),
        include_str!("../../../plugins/DMarket/server/migrations/0002_storefront_meta_assets_payment_channels.sql"),
        include_str!("../../../plugins/DMarket/server/migrations/0003_outbound_submissions.sql"),
        include_str!("../../../plugins/DMarket/server/migrations/0004_store_profiles_and_trust.sql"),
        include_str!("../../../plugins/DMarket/server/migrations/0005_issuance.sql"),
        include_str!("../../../plugins/DMarket/server/migrations/0006_telemetry_and_ratings.sql"),
        include_str!("../../../plugins/DMarket/server/migrations/0007_license_migrations.sql"),
        include_str!("../../../plugins/DMarket/server/migrations/0008_order_payments.sql"),
        include_str!("../../../plugins/DMarket/server/migrations/0009_org_client.sql"),
        include_str!("../../../plugins/DMarket/server/migrations/0010_reseller.sql"),
    ];
    let package_opt = manager.get_package("dmarket").await;
    let dmarket_pool = package_opt
        .as_ref()
        .and_then(|pkg| pkg.db_pool.clone())
        .expect("dmarket db pool");

    for migration in migrations {
        sqlx::raw_sql(migration)
            .execute(&dmarket_pool)
            .await
            .expect("run dmarket migration");
    }

    let mut state = dlabs_http::router::AppState::new()
        .with_config(config)
        .with_plugin_manager(manager.clone())
        .with_db_pool(core_db_pool.clone());

    if let Some(ref p2p_node) = p2p_handle_opt {
        state = state.with_p2p_node(p2p_node.clone());
    }

    let app = dlabs_http::router::create_app(state.clone());
    dlabs_http::package_admin::attach(&state).await;
    TestFixture {
        app,
        state,
        manager,
        p2p_node: p2p_handle_opt,
        core_pool: core_db_pool.inner().clone(),
        dmarket_pool,
        seller_endpoint_id,
        authority_head: std::sync::Mutex::new(None),
        authority_sequence: std::sync::Mutex::new(3),
        _permit: permit,
        _temp: temp_dir,
    }
}

#[tokio::test]
async fn test_node_without_enc_pubkey_returns_409() {
    let f = setup_dmarket_fixture(false).await;
    f.seed_root_and_certs().await;
    f.ingest_valid_product("dlabsos-core").await;
    f.ingest_valid_offer("offer-no-p2p", "dlabsos-core").await;

    let req = Request::builder()
        .uri("/api/plugins/dmarket/orders")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "offer_id": "offer-no-p2p",
                "passphrase": BUYER_PASSPHRASE
            })
            .to_string(),
        ))
        .unwrap();
    let resp = f.app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["key"], "dmarket::errors.identity_not_ready");
}

#[tokio::test]
async fn test_orders_passphrase_validation_and_lifecycle() {
    let f = setup_dmarket_fixture(true).await;
    f.seed_root_and_certs().await;
    f.ingest_valid_product("dlabsos-core").await;
    let offer_hash = f.ingest_valid_offer("offer-order-test", "dlabsos-core").await;
    let _second_offer_hash = f.ingest_valid_offer("offer-order-cancel", "dlabsos-core").await;

    // 1. Unknown offer_id -> 422
    let req = Request::builder()
        .uri("/api/plugins/dmarket/orders")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "offer_id": "offer-never-published",
                "passphrase": BUYER_PASSPHRASE
            })
            .to_string(),
        ))
        .unwrap();
    let resp = f.app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 2. Order with short passphrase -> 422
    let req = Request::builder()
        .uri("/api/plugins/dmarket/orders")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "offer_id": "offer-order-test",
                "passphrase": "short"
            })
            .to_string(),
        ))
        .unwrap();
    let resp = f.app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 3. Order with wrong passphrase -> 422
    let req = Request::builder()
        .uri("/api/plugins/dmarket/orders")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "offer_id": "offer-order-test",
                "passphrase": "wrong-horse-battery-staple-wrong"
            })
            .to_string(),
        ))
        .unwrap();
    let resp = f.app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["key"], "dmarket::errors.buyer_key");

    // 4. Order with valid passphrase -> 201 Created
    let submit_order = |offer_id: &str| {
        Request::builder()
            .uri("/api/plugins/dmarket/orders")
            .method("POST")
            .header("content-type", "application/json")
            .body(Body::from(
                json!({
                    "offer_id": offer_id,
                    "buyer_note": "Please expedite",
                    "passphrase": BUYER_PASSPHRASE
                })
                .to_string(),
            ))
            .unwrap()
    };
    let resp = f.app.clone().oneshot(submit_order("offer-order-test")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["role"], "buyer");
    assert_eq!(val["status"], "submitted");
    assert_eq!(val["request_json"]["offer_hash"], offer_hash);
    assert_eq!(val["request_json"]["requested_product_id"], "dlabsos-core");
    let order_id = val["order_id"].as_str().unwrap().to_string();

    // Double-submit within the dedup window must return the same order and not create a duplicate.
    let resp_dup = f.app.clone().oneshot(submit_order("offer-order-test")).await.unwrap();
    let dup_val: Value = serde_json::from_slice(&resp_dup.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(dup_val["order_id"], order_id);
    let buyer_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM dmarket_orders WHERE role = 'buyer'")
        .fetch_one(&f.dmarket_pool)
        .await
        .unwrap();
    assert_eq!(buyer_count, 1);

    // 5. Seller acceptance arrives via real `order-accepted` mailbox frame (no direct SQL status flip).
    let accepted_frame = signed_order_accepted_frame(&order_id, &offer_hash, &f.seller_endpoint_id);
    assert_eq!(f.manager.dispatch_p2p_frame(&accepted_frame).await.unwrap(), 1);

    let req = Request::builder()
        .uri("/api/plugins/dmarket/orders")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = f.app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let orders_val: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(orders_val["orders"].as_array().unwrap()[0]["status"], "accepted");

    // 6. Report payment with wrong passphrase -> 422
    let req = Request::builder()
        .uri(format!("/api/plugins/dmarket/orders/{order_id}/report-payment"))
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "transfer_reference": "TRF-12345",
                "amount_claimed": 15_000_000,
                "passphrase": "wrong-horse-battery-staple-wrong"
            })
            .to_string(),
        ))
        .unwrap();
    let resp = f.app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 7. Report payment with valid passphrase -> 200 OK
    let req = Request::builder()
        .uri(format!("/api/plugins/dmarket/orders/{order_id}/report-payment"))
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "transfer_reference": "TRF-987654321",
                "amount_claimed": 15_000_000,
                "passphrase": BUYER_PASSPHRASE
            })
            .to_string(),
        ))
        .unwrap();
    let resp = f.app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let val: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(val["status"], "payment_reported");

    // 8. Signed `order-approved` mailbox frame marks order approved AND queues `dmarket.fetch-artifact` job.
    let approved_frame = signed_order_approved_frame(&order_id, "lic-approved-1", "evhash-1", &f.seller_endpoint_id);
    assert_eq!(f.manager.dispatch_p2p_frame(&approved_frame).await.unwrap(), 1);
    let jobs: Vec<(String, String)> = sqlx::query_as("SELECT job_type, payload FROM core_jobs")
        .fetch_all(&f.core_pool)
        .await
        .unwrap();
    assert!(
        jobs.iter()
            .any(|(jt, payload)| jt == "dmarket.fetch-artifact" && payload.contains(&order_id)),
        "order-approved must queue fetch-artifact job, got {jobs:?}"
    );

    // 9. Submit distinct offer order and cancel it
    let resp = f.app.clone().oneshot(submit_order("offer-order-cancel")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let val: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let order_id_2 = val["order_id"].as_str().unwrap().to_string();

    let req = Request::builder()
        .uri(format!("/api/plugins/dmarket/orders/{order_id_2}/cancel"))
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "reason_code": "buyer_cancelled",
                "note": "Changed my mind"
            })
            .to_string(),
        ))
        .unwrap();
    let resp = f.app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let val: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(val["status"], "cancelled");
}

/// An order request as the buyer's node would send it, signed and addressed to a seller.
fn order_request_frame(order_id: &str, sender: &str, reply_endpoint: &str) -> Value {
    let payload = json!({
        "schema_version": SCHEMA_VERSION,
        "network_id": NETWORK_ID,
        "order_id": order_id,
        "offer_hash": "ff".repeat(32),
        "seller_endpoint_id": reply_endpoint,
        "requested_product_id": "plugin:gated",
        "requested_kind": "lifetime",
        "requested_term_days": null,
        "terms_hash": "bb".repeat(32),
        "buyer_reply_address": {
            "endpoint_id": reply_endpoint,
            "encryption_pubkey": "cc".repeat(32),
            "valid_until": 9_999_999_999i64
        },
        "buyer_note": null,
        "created_at": 1000,
        "nonce": format!("nonce-{order_id}"),
        "signature": "deadbeef"
    });
    json!({
        "type": "mailbox",
        "app": "dmarket-order",
        "msg_type": "order-request",
        "id": format!("{order_id}:req"),
        "sender": sender,
        "payload": payload.to_string(),
    })
}

fn status_notice_frame(order_id: &str, status: &str, sender: &str) -> Value {
    json!({
        "type": "mailbox",
        "app": "dmarket-order",
        "msg_type": "order-status",
        "id": format!("{order_id}:status:{status}"),
        "sender": sender,
        "payload": json!({ "order_id": order_id, "status": status, "reason_code": "expired" }).to_string(),
    })
}

/// The frame a publisher sends to a signer's review inbox.
fn review_frame(submission_id: &str, sender: &str) -> Value {
    json!({
        "type": "mailbox",
        "app": "dmarket-ops",
        "msg_type": "app-submission",
        "id": format!("{submission_id}:review"),
        "sender": sender,
        "payload": json!({ "submission_id": submission_id, "product_id": "plugin:kasir-desa" }).to_string(),
    })
}

/// A package zip with a root manifest, as `plugin:pack` produces it.
fn submission_zip(slug: &str, name: &str, with_manifest: bool) -> Vec<u8> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut cursor);
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        if with_manifest {
            writer.start_file("manifest.json", opts).unwrap();
            writer
                .write_all(format!("{{\"slug\":\"{slug}\",\"name\":\"{name}\",\"description\":\"A tool\",\"compat\":{{\"min_kernel\":\"1.4.0\"}}}}").as_bytes())
                .unwrap();
        }
        writer.start_file("frontend/dist/main.js", opts).unwrap();
        writer.write_all(b"export function mount() {}").unwrap();
        writer.finish().unwrap();
    }
    cursor.into_inner()
}

fn submission_form(boundary: &str, zip_bytes: &[u8], fields: &[(&str, &str)]) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, value) in fields {
        body.extend_from_slice(
            format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes(),
        );
    }
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"artifact\"; filename=\"app.zip\"\r\nContent-Type: application/zip\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(zip_bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

#[tokio::test]
async fn a_locally_installed_plugin_is_packed_for_submission_without_a_zip_upload() {
    let f = setup_dmarket_fixture(true).await;
    // A real package folder the host can pack (manifest + frontend dist, nothing protected).
    let dir = f.state.workspace_root.join("plugins/LocalApp");
    std::fs::create_dir_all(dir.join("frontend/dist")).unwrap();
    std::fs::write(
        dir.join("manifest.json"),
        json!({
            "slug": "localapp",
            "name": "Local App",
            "version": "1.0.0",
            "description": "An app installed on this node",
            "frontend": { "dist": "frontend/dist/main.js" }
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(dir.join("frontend/dist/main.js"), "export function mount() {}").unwrap();

    let boundary = "----dlabsos-local";
    let mut body = Vec::new();
    for (name, value) in [
        ("local_plugin_slug", "localapp"),
        ("publisher_name", "Arta Studio"),
        ("price_annual_idr", "0"),
    ] {
        body.extend_from_slice(
            format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes(),
        );
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    let resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/plugins/dmarket/submissions")
                .header("x-dlabsos-request", "true")
                .header("content-type", format!("multipart/form-data; boundary={boundary}"))
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = resp.status();
    let row: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(status, StatusCode::CREATED, "local submission failed: {row}");
    assert_eq!(row["product_id"], "plugin:localapp");
    assert_eq!(row["delivery"], "local");
    assert!(row["artifact_sha256"].as_str().is_some_and(|hash| hash.len() == 64));

    // An unknown slug is refused, not packed as something else.
    let mut body = Vec::new();
    for (name, value) in [("local_plugin_slug", "nope"), ("publisher_name", "Arta Studio"), ("price_annual_idr", "0")] {
        body.extend_from_slice(
            format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes(),
        );
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    let resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/plugins/dmarket/submissions")
                .header("x-dlabsos-request", "true")
                .header("content-type", format!("multipart/form-data; boundary={boundary}"))
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn a_submission_defaults_the_publisher_name_to_the_own_store_profile() {
    let f = setup_dmarket_fixture(true).await;
    let boundary = "----dlabsos-profile";
    let fields = [("product_id", "plugin:kasir-desa"), ("display_name", "Kasir Desa"), ("price_annual_idr", "0")];
    let post = |fields: Vec<(&'static str, &'static str)>, zip: Vec<u8>, boundary: &'static str| {
        let app = f.app.clone();
        async move {
            app.oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/plugins/dmarket/submissions")
                    .header("x-dlabsos-request", "true")
                    .header("content-type", format!("multipart/form-data; boundary={boundary}"))
                    .body(Body::from(submission_form(boundary, &zip, &fields)))
                    .unwrap(),
            )
            .await
            .unwrap()
        }
    };

    // No profile and no publisher name: the form is refused before anything is stored.
    let resp = post(fields.to_vec(), submission_zip("kasir-desa", "Kasir Desa", true), boundary).await;
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(
        body["message"].as_str().unwrap_or_default().contains("Store profile must be created"),
        "{body}"
    );

    // A signed profile supplies the publisher name.
    let passphrase = "correct horse battery staple";
    let resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/plugins/dmarket/store-key")
                .header("x-dlabsos-request", "true")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "passphrase": passphrase }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let store_key_status = resp.status();
    let store_key_body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(store_key_status, StatusCode::CREATED, "{store_key_body}");
    let resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/plugins/dmarket/store-profile")
                .header("x-dlabsos-request", "true")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "display_name": "DLabs Studio", "passphrase": passphrase }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    let resp = post(fields.to_vec(), submission_zip("kasir-desa", "Kasir Desa", true), boundary).await;
    assert_eq!(resp.status(), StatusCode::CREATED);
    let row: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(row["publisher_name"], "DLabs Studio");

    // A locally installed plugin is packed here and uses the same profile, with no publisher field at all.
    let dir = f.state.workspace_root.join("plugins/Dkit");
    std::fs::create_dir_all(dir.join("frontend/dist")).unwrap();
    std::fs::write(
        dir.join("manifest.json"),
        json!({
            "slug": "dkit",
            "name": "DKit",
            "version": "1.0.0",
            "description": "A local toolkit",
            "frontend": { "dist": "frontend/dist/main.js" }
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(dir.join("frontend/dist/main.js"), "export function mount() {}").unwrap();
    let boundary = "----dlabsos-profile-pack";
    let mut body = Vec::new();
    for (name, value) in [("local_plugin_slug", "dkit"), ("price_annual_idr", "0")] {
        body.extend_from_slice(
            format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes(),
        );
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    let resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/plugins/dmarket/submissions")
                .header("x-dlabsos-request", "true")
                .header("content-type", format!("multipart/form-data; boundary={boundary}"))
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = resp.status();
    let row: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(status, StatusCode::CREATED, "{row}");
    assert_eq!(row["product_id"], "plugin:dkit");
    assert_eq!(row["publisher_name"], "DLabs Studio");
}

#[tokio::test]
async fn a_paid_order_is_approved_only_when_the_transfers_cover_the_offer() {
    let f = setup_dmarket_fixture(true).await;
    f.seed_root_and_certs().await;
    let passphrase = "correct horse battery staple";
    let key_resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/plugins/dmarket/seller/key")
                .header("x-dlabsos-request", "true")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "passphrase": passphrase }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let key: Value = serde_json::from_slice(&key_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    f.issue_operational_cert("cert-paid", key["public_key"].as_str().unwrap()).await;
    let post = |uri: &str, body: Value| {
        let app = f.app.clone();
        let uri = format!("http://x{uri}");
        async move {
            app.oneshot(
                Request::builder()
                    .method("POST")
                    .uri(uri)
                    .header("x-dlabsos-request", "true")
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap()
        }
    };
    assert_eq!(
        post(
            "/api/plugins/dmarket/seller/products",
            json!({ "product_id": "plugin:paid-app", "display_name": "Paid App", "available_kinds": ["lifetime"], "cert_id": "cert-paid", "passphrase": passphrase }),
        )
        .await
        .status(),
        StatusCode::CREATED
    );
    let buyer_peer = "a7".repeat(32);
    f.p2p_node.as_ref().unwrap().contact_add(&buyer_peer, false, None).await.unwrap();
    assert_eq!(
        post(
            "/api/plugins/dmarket/seller/offers",
            json!({
                "offer_id": "offer-paid",
                "product_id": "plugin:paid-app",
                "kind": "lifetime",
                "currency": "idr",
                "amount_minor": 100_000,
                "valid_from": 1000,
                "valid_until": 9_999_999_999i64,
                "endpoint_id": f.seller_endpoint_id,
                "encryption_pubkey": "ee".repeat(32),
                "cert_id": "cert-paid",
                "passphrase": passphrase
            }),
        )
        .await
        .status(),
        StatusCode::CREATED
    );
    let offer_hash: String = sqlx::query_scalar("SELECT content_hash FROM dmarket_catalog_offers WHERE offer_id = 'offer-paid'")
        .fetch_one(&f.dmarket_pool)
        .await
        .unwrap();
    let request = json!({
        "network_id": NETWORK_ID,
        "order_id": "ord-paid-1",
        "offer_hash": offer_hash,
        "requested_product_id": "plugin:paid-app",
        "requested_kind": "lifetime",
        "requested_term_days": null,
        "terms_hash": "bb".repeat(32),
        "buyer_reply_address": { "endpoint_id": buyer_peer },
        "created_at": 1000
    });
    sqlx::query(
        "INSERT INTO dmarket_orders (order_id, role, vertical, counterparty_endpoint_id, status, request_json, created_at, updated_at) \
         VALUES ('ord-paid-1', 'seller', 'license', ?, 'payment_reported', ?, 'now', 'now')",
    )
    .bind(&buyer_peer)
    .bind(request.to_string())
    .execute(&f.dmarket_pool)
    .await
    .unwrap();

    // No transfer recorded: approval is refused with the arithmetic.
    let resp = post(
        "/api/plugins/dmarket/seller/orders/ord-paid-1/approve",
        json!({ "cert_id": "cert-paid", "passphrase": passphrase }),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(body["message"].as_str().unwrap_or_default().contains("do not cover"), "{body}");

    // Two partial transfers that add up to the offer.
    for (index, amount) in [40_000, 60_000].iter().enumerate() {
        sqlx::query(
            "INSERT INTO dmarket_order_payments (order_id, amount_minor, transfer_reference, reported_at, created_at) VALUES ('ord-paid-1', ?, ?, 2000, 'now')",
        )
        .bind(amount)
        .bind(format!("TRF-{index}"))
        .execute(&f.dmarket_pool)
        .await
        .unwrap();
    }
    let resp = post(
        "/api/plugins/dmarket/seller/orders/ord-paid-1/approve",
        json!({ "cert_id": "cert-paid", "passphrase": passphrase }),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["order"]["status"], "approved");
}

#[tokio::test]
async fn a_license_moves_to_a_new_device_only_by_its_old_key_or_a_three_day_wait() {
    let f = setup_dmarket_fixture(true).await;
    f.seed_root_and_certs().await;

    let post = |uri: String, body: Value| {
        let app = f.app.clone();
        let uri = if uri.starts_with("http") { uri } else { format!("http://x{uri}") };
        async move {
            app.oneshot(
                Request::builder()
                    .method("POST")
                    .uri(uri)
                    .header("x-dlabsos-request", "true")
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap()
        }
    };

    // The new device signs its own request through the guest, which holds its buyer key.
    let body = json!({
        "license_id": "lic-1",
        "product_id": "plugin:moving",
        "store_pubkey": "aa".repeat(32),
        "old_node_pubkey": "bb".repeat(32),
        "reason": "new laptop",
        "passphrase": BUYER_PASSPHRASE
    });
    let resp = post("/api/plugins/dmarket/migrations".to_string(), body).await;
    let status = resp.status();
    let row: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(status, StatusCode::CREATED, "request failed: {row}");
    assert_eq!(row["status"], "pending");
    assert_eq!(row["old_node_pubkey"], "bb".repeat(32));
    let migration_id = row["migration_id"].as_str().unwrap().to_string();

    // The old device key here is not the buyer key, so an answer is refused.
    let resp = post(
        format!("http://x/api/plugins/dmarket/migrations/{migration_id}/accept"),
        json!({ "passphrase": BUYER_PASSPHRASE }),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(body["message"].as_str().unwrap_or_default().contains("old device key"), "{body}");

    // Claiming before the wait is refused with the remaining time.
    let resp = post(format!("http://x/api/plugins/dmarket/migrations/{migration_id}/claim"), json!({})).await;
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(body["message"].as_str().unwrap_or_default().contains("3-day wait"), "{body}");

    // A request older than the wait may be claimed.
    sqlx::query("UPDATE dmarket_license_migrations SET claimable_after = 1000 WHERE migration_id = ?")
        .bind(&migration_id)
        .execute(&f.dmarket_pool)
        .await
        .unwrap();
    let resp = post(format!("http://x/api/plugins/dmarket/migrations/{migration_id}/claim"), json!({})).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let row: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(row["status"], "claimed");

    // Resolved migrations are not reopened.
    let resp = post(format!("http://x/api/plugins/dmarket/migrations/{migration_id}/claim"), json!({})).await;
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn a_store_keeps_signed_install_and_error_reports_and_only_licensed_ratings() {
    let f = setup_dmarket_fixture(true).await;
    f.seed_root_and_certs().await;
    let passphrase = "correct horse battery staple";

    // The store's own profile decides which reports it may keep.
    let resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/plugins/dmarket/store-key")
                .header("x-dlabsos-request", "true")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "passphrase": passphrase }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/plugins/dmarket/store-profile")
                .header("x-dlabsos-request", "true")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({ "display_name": "Arta Studio", "passphrase": passphrase }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let profile: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let store_pubkey = profile["profile"]["store_pubkey"].as_str().unwrap().to_string();

    let post = |uri: &str, body: Value| {
        let app = f.app.clone();
        let uri = format!("http://x{uri}");
        async move {
            app.oneshot(
                Request::builder()
                    .method("POST")
                    .uri(uri)
                    .header("x-dlabsos-request", "true")
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap()
        }
    };

    // The buyer node signs an install report with its own key; the frame reaches the store.
    let resp = post(
        "/api/plugins/dmarket/telemetry/report-install",
        json!({
            "store_pubkey": store_pubkey,
            "product_id": "plugin:reported",
            "version": "1.0.0",
            "status": "installed",
            "os": "darwin",
            "passphrase": BUYER_PASSPHRASE
        }),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::CREATED);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let buyer_pubkey = body["report"]["buyer_node_pubkey"].as_str().unwrap().to_string();
    let frame = json!({
        "type": "mailbox", "app": "dmarket-telemetry", "msg_type": "install-report",
        "id": format!("{}:install", body["report"]["report_id"].as_str().unwrap()),
        "sender": buyer_pubkey,
        "payload": body["report"].to_string(),
    });
    assert_eq!(f.manager.dispatch_p2p_frame(&frame).await.unwrap(), 1);
    let summary: String = sqlx::query_scalar("SELECT status FROM dmarket_install_reports WHERE product_id = 'plugin:reported'")
        .fetch_one(&f.dmarket_pool)
        .await
        .unwrap();
    assert_eq!(summary, "installed");

    // Two error bursts of the same shape inside five minutes: only the first is kept.
    let mut frames = 0;
    for _ in 0..2 {
        let resp = post(
            "/api/plugins/dmarket/telemetry/report-error",
            json!({
                "store_pubkey": store_pubkey,
                "product_id": "plugin:reported",
                "version": "1.0.0",
                "runtime": "php",
                "error_class": "RuntimeException",
                "message": "boom in /Users/bob/site/app.php: APP_KEY=secret123",
                "sanitized_stack_trace": ["/Users/bob/site/index.php:10"],
                "occurred_at": 2000 + frames * 60,
                "passphrase": BUYER_PASSPHRASE
            }),
        )
        .await;
        let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
        let frame = json!({
            "type": "mailbox", "app": "dmarket-telemetry", "msg_type": "error-report",
            "id": format!("err-{frames}"),
            "sender": buyer_pubkey,
            "payload": body["report"].to_string(),
        });
        assert_eq!(f.manager.dispatch_p2p_frame(&frame).await.unwrap(), 1);
        frames += 1;
    }
    let stored: Vec<(String, String)> = sqlx::query_as("SELECT message, sanitized_stack_trace FROM dmarket_error_reports")
        .fetch_all(&f.dmarket_pool)
        .await
        .unwrap();
    assert_eq!(stored.len(), 1, "one burst per fingerprint per window");
    assert!(!stored[0].0.contains("bob"), "the path is scrubbed: {}", stored[0].0);
    assert!(!stored[0].0.contains("secret123"), "{}", stored[0].0);

    // A rating for a license this node does not know is refused; with one it is kept and averaged.
    let resp = post(
        "/api/plugins/dmarket/ratings/publish",
        json!({
            "product_id": "plugin:reported",
            "store_pubkey": store_pubkey,
            "license_id": "lic-made-up",
            "stars": 5,
            "comment": "Bagus",
            "passphrase": BUYER_PASSPHRASE
        }),
    )
    .await;
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    // The signed object goes back verbatim: any changed field would break its signature.
    let resp = post("/api/plugins/dmarket/ratings", body["rating"].clone()).await;
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(body["message"].as_str().unwrap_or_default().contains("license"), "{body}");
}

#[tokio::test]
async fn approving_a_free_order_issues_a_license_the_buyer_can_import() {
    let f = setup_dmarket_fixture(true).await;
    f.seed_root_and_certs().await;
    let passphrase = "correct horse battery staple";
    let key_resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/plugins/dmarket/seller/key")
                .header("x-dlabsos-request", "true")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "passphrase": passphrase }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let key: Value = serde_json::from_slice(&key_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    f.issue_operational_cert("cert-issuer", key["public_key"].as_str().unwrap()).await;

    let post = |uri: &str, body: Value| {
        let app = f.app.clone();
        let uri = format!("http://x{uri}");
        async move {
            app.oneshot(
                Request::builder()
                    .method("POST")
                    .uri(uri)
                    .header("x-dlabsos-request", "true")
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap()
        }
    };

    // A product and a free offer, published by this node's issuer key.
    assert_eq!(
        post(
            "/api/plugins/dmarket/seller/products",
            json!({
                "product_id": "plugin:license-app",
                "display_name": "License App",
                "available_kinds": ["lifetime", "subscription"],
                "allowed_terms_days": [365],
                "cert_id": "cert-issuer",
                "passphrase": passphrase
            }),
        )
        .await
        .status(),
        StatusCode::CREATED
    );
    let buyer_peer = "b8".repeat(32);
    let seller_endpoint = f.seller_endpoint_id.clone();
    f.p2p_node.as_ref().unwrap().contact_add(&buyer_peer, false, None).await.unwrap();
    let offer = post(
        "/api/plugins/dmarket/seller/offers",
        json!({
            "offer_id": "offer-license-app",
            "product_id": "plugin:license-app",
            "kind": "lifetime",
            "currency": "idr",
            "amount_minor": 0,
            "valid_from": 1000,
            "valid_until": 9_999_999_999i64,
            "endpoint_id": seller_endpoint,
            "encryption_pubkey": "ee".repeat(32),
            "cert_id": "cert-issuer",
            "passphrase": passphrase
        }),
    )
    .await;
    assert_eq!(offer.status(), StatusCode::CREATED);
    let offer_body: Value = serde_json::from_slice(&offer.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let offer_hash = offer_body["offer_hash"].as_str().unwrap().to_string();

    // The seller row that the buyer's request produced (a real two-node run creates it over the mailbox).
    let request = json!({
        "schema_version": SCHEMA_VERSION,
        "network_id": NETWORK_ID,
        "order_id": "ord-license-1",
        "offer_hash": offer_hash,
        "seller_endpoint_id": seller_endpoint,
        "signer_endpoint_binding_hash": "ab".repeat(32),
        "buyer_node_pubkey": pubkey(SELLER_SEED),
        "requested_product_id": "plugin:license-app",
        "requested_kind": "lifetime",
        "requested_term_days": null,
        "terms_hash": "bb".repeat(32),
        "buyer_reply_address": { "endpoint_id": buyer_peer, "encryption_pubkey": "cc".repeat(32), "valid_until": 9_999_999_999i64 },
        "buyer_note": null,
        "created_at": 1000,
        "nonce": "nonce-license-1",
        "signature": "deadbeef"
    });
    sqlx::query(
        "INSERT INTO dmarket_orders (order_id, role, vertical, counterparty_endpoint_id, status, request_json, created_at, updated_at) \
         VALUES ('ord-license-1', 'seller', 'license', ?, 'submitted', ?, 'now', 'now')",
    )
    .bind(&buyer_peer)
    .bind(request.to_string())
    .execute(&f.dmarket_pool)
    .await
    .unwrap();

    let resp = post(
        "/api/plugins/dmarket/seller/orders/ord-license-1/approve",
        json!({ "cert_id": "cert-issuer", "passphrase": passphrase }),
    )
    .await;
    let status = resp.status();
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(status, StatusCode::OK, "approve failed: {body}");
    assert_eq!(body["order"]["status"], "approved");
    let license_id = body["order"]["license_id"].as_str().expect("license id").to_string();
    assert!(!license_id.is_empty());
    assert_eq!(body["bundle"]["payload"]["license_id"], license_id);
    assert_eq!(body["bundle"]["payload"]["order_ref_hash"], "ord-license-1");

    // The core accepted the issuer event, and the private payload is in this node's vault.
    let stored: String = sqlx::query_scalar("SELECT status FROM license_issuer_events WHERE issuer_cert_id = 'cert-issuer'")
        .fetch_one(&f.core_pool)
        .await
        .unwrap();
    assert_eq!(stored, "valid");
    let payloads: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM dmarket_license_payloads WHERE license_id = ?")
        .bind(&license_id)
        .fetch_one(&f.dmarket_pool)
        .await
        .unwrap();
    assert_eq!(payloads, 1);

    // Approving again is a no-op: same license, no second event.
    let resp = post(
        "/api/plugins/dmarket/seller/orders/ord-license-1/approve",
        json!({ "cert_id": "cert-issuer", "passphrase": passphrase }),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let events: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM license_issuer_events").fetch_one(&f.core_pool).await.unwrap();
    assert_eq!(events, 1, "one license, one event");

    // The buyer half: the same node holds the buyer order and imports the bundle the seller produced.
    let buyer_request = json!({ "offer_hash": offer_hash, "requested_product_id": "plugin:license-app" });
    sqlx::query(
        "INSERT INTO dmarket_orders (order_id, role, vertical, counterparty_endpoint_id, status, request_json, created_at, updated_at) \
         VALUES ('ord-license-1', 'buyer', 'license', ?, 'approved', ?, 'now', 'now')",
    )
    .bind(&seller_endpoint)
    .bind(buyer_request.to_string())
    .execute(&f.dmarket_pool)
    .await
    .unwrap();
    let bundle = body["bundle"].clone();
    let frame = json!({
        "type": "mailbox", "app": "dmarket-license", "msg_type": "license-bundle",
        "id": format!("{license_id}:bundle"), "sender": seller_endpoint,
        "payload": bundle.to_string(),
    });
    assert_eq!(f.manager.dispatch_p2p_frame(&frame).await.unwrap(), 1);
    let entitlement: (String, String) = sqlx::query_as("SELECT product_id, state FROM license_entitlement_cache WHERE license_id = ?")
        .bind(&license_id)
        .fetch_one(&f.core_pool)
        .await
        .expect("buyer entitlement after importing the bundle");
    assert_eq!(entitlement.0, "plugin:license-app");
    assert_eq!(entitlement.1, "active");
    let buyer_status: String = sqlx::query_scalar("SELECT status FROM dmarket_orders WHERE order_id = 'ord-license-1' AND role = 'buyer'")
        .fetch_one(&f.dmarket_pool)
        .await
        .unwrap();
    assert_eq!(buyer_status, "delivered", "the bundle closes the order");
}

#[tokio::test]
async fn a_seller_publishes_a_release_for_its_product_and_can_withdraw_it() {
    let f = setup_dmarket_fixture(true).await;
    f.seed_root_and_certs().await;
    let passphrase = "correct horse battery staple";

    // A product to hang the release on: publish it with the seller key, exactly as the UI does.
    let key_resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/plugins/dmarket/seller/key")
                .header("x-dlabsos-request", "true")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "passphrase": passphrase }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let key: Value = serde_json::from_slice(&key_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    f.issue_operational_cert("cert-rel-seller", key["public_key"].as_str().unwrap()).await;
    let resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/plugins/dmarket/seller/products")
                .header("x-dlabsos-request", "true")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "product_id": "plugin:rel-app",
                        "display_name": "Rel App",
                        "available_kinds": ["lifetime"],
                        "cert_id": "cert-rel-seller",
                        "passphrase": passphrase
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);

    // The release signer generates its own key and cert, then publishes the zip.
    let resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/plugins/dmarket/seller/key")
                .header("x-dlabsos-request", "true")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "passphrase": passphrase }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CONFLICT, "still one seller key; the release key is separate");
    let release_key_pubkey = {
        // A second role is created through the same route family in the real UI; here the envelope
        // for `release-signer` is created directly through the keyvault capability.
        let dir = f.state.config.storage_dir();
        let role = "release-signer";
        assert!(!dlabs_keyvault::KeyVaultPaths::envelope(&dir, role).is_file());
        let vault = dlabs_keyvault::HotKeyVault::new(
            role,
            dlabs_licensing::domain_separation::NETWORK_ID,
            dlabs_keyvault::KeyVaultPaths::envelope(&dir, role),
            std::sync::Arc::from(dlabs_keyvault::MachineIdResolver::detect()),
            dlabs_keyvault::FailedAttemptTracker::new(dlabs_keyvault::KeyVaultPaths::attempts(&dir, role)),
        );
        vault.generate(passphrase).unwrap().public_key
    };
    f.issue_release_signer_cert("cert-rel-signer", &release_key_pubkey).await;

    let boundary = "----dlabsos-release";
    let zip_bytes = submission_zip("rel-app", "Rel App", true);
    let body = submission_form(
        boundary,
        &zip_bytes,
        &[
            ("product_id", "plugin:rel-app"),
            ("version", "1.0.0"),
            ("platform", "any"),
            ("cert_id", "cert-rel-signer"),
            ("passphrase", passphrase),
        ],
    );
    let resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/plugins/dmarket/seller/releases")
                .header("x-dlabsos-request", "true")
                .header("content-type", format!("multipart/form-data; boundary={boundary}"))
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = resp.status();
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(status, StatusCode::CREATED, "release publish failed: {body}");
    let release_id = body["release"]["release_id"].as_str().unwrap().to_string();
    assert_eq!(body["release"]["product_id"], "plugin:rel-app");
    let artifact_hash = body["release"]["artifact_hash"].as_str().unwrap().to_string();
    assert!(f.p2p_node.as_ref().unwrap().blob_has(&artifact_hash), "the bytes are shared as a blob");

    // The catalog lists the release for its product.
    let packages = f
        .app
        .clone()
        .oneshot(Request::builder().uri("/api/plugins/dmarket/seller/releases").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let listed: Value = serde_json::from_slice(&packages.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(listed["releases"].as_array().unwrap().iter().any(|r| r["release"]["release_id"] == json!(release_id)));
    assert_eq!(listed["releases"].as_array().unwrap().iter().find(|r| r["release"]["release_id"] == json!(release_id)).unwrap()["withdrawn"], false);

    // Withdrawing needs the signing cert that published it.
    let resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/plugins/dmarket/seller/releases/{release_id}/withdraw"))
                .header("x-dlabsos-request", "true")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "cert_id": "cert-rel-signer", "passphrase": passphrase }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let status: String = sqlx::query_scalar(
        "SELECT verify_status FROM dmarket_package_withdrawals WHERE release_id = ?",
    )
    .bind(&release_id)
    .fetch_one(&f.dmarket_pool)
    .await
    .unwrap();
    assert_eq!(status, "valid");
}

#[tokio::test]
async fn a_seller_accepts_or_closes_an_order_only_when_the_buyer_can_be_told() {
    let f = setup_dmarket_fixture(true).await;
    f.seed_root_and_certs().await;
    let passphrase = "correct horse battery staple";
    let resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/plugins/dmarket/seller/key")
                .header("x-dlabsos-request", "true")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "passphrase": passphrase }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    f.issue_operational_cert("cert-seller-orders", body["public_key"].as_str().unwrap()).await;

    // A seller row whose buyer is a contact without an encryption key: the notice cannot leave.
    let counterparty = "d9".repeat(32);
    f.p2p_node.as_ref().unwrap().contact_add(&counterparty, false, None).await.unwrap();
    sqlx::query(
        "INSERT INTO dmarket_orders (order_id, role, vertical, counterparty_endpoint_id, status, request_json, created_at, updated_at) \
         VALUES ('ord-seller-1', 'seller', 'license', ?, 'submitted', ?, 'now', 'now')",
    )
    .bind(&counterparty)
    .bind(json!({ "order_id": "ord-seller-1", "buyer_reply_address": { "endpoint_id": counterparty } }).to_string())
    .execute(&f.dmarket_pool)
    .await
    .unwrap();

    let post = |uri: &str, body: Value| {
        let app = f.app.clone();
        let uri = format!("http://x{uri}");
        async move {
            app.oneshot(
                Request::builder()
                    .method("POST")
                    .uri(uri)
                    .header("x-dlabsos-request", "true")
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap()
        }
    };

    let resp = post(
        "/api/plugins/dmarket/seller/orders/ord-seller-1/accept",
        json!({ "payment_instructions": "Transfer ke BCA 9", "passphrase": passphrase }),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(body["message"].as_str().unwrap_or_default().contains("mailbox"), "{body}");
    let status: String = sqlx::query_scalar("SELECT status FROM dmarket_orders WHERE order_id = 'ord-seller-1'")
        .fetch_one(&f.dmarket_pool)
        .await
        .unwrap();
    assert_eq!(status, "submitted", "an untold acceptance is not an acceptance");

    // The seller sees the row in its inbox, and rejecting needs no key.
    let inbox = f
        .app
        .clone()
        .oneshot(Request::builder().uri("/api/plugins/dmarket/seller/orders").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let body: Value = serde_json::from_slice(&inbox.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["orders"][0]["order_id"], "ord-seller-1");

    let resp = post("/api/plugins/dmarket/seller/orders/ord-seller-1/reject", json!({ "reason_code": "no-stock" })).await;
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(body["message"].as_str().unwrap_or_default().contains("mailbox"), "{body}");

    // A transition the state machine does not allow is refused before any send.
    sqlx::query("UPDATE dmarket_orders SET status = 'delivered' WHERE order_id = 'ord-seller-1'")
        .execute(&f.dmarket_pool)
        .await
        .unwrap();
    let resp = post("/api/plugins/dmarket/seller/orders/ord-seller-1/expire", json!({})).await;
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(body["message"].as_str().unwrap_or_default().contains("Illegal order transition"), "{body}");
}

#[tokio::test]
async fn a_seller_publishes_a_signed_product_and_offer_that_a_buyer_can_order() {
    let f = setup_dmarket_fixture(true).await;
    f.seed_root_and_certs().await;
    let passphrase = "correct horse battery staple";

    // 1. The node creates its one seller key and asks for a cert over that pubkey.
    let resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/plugins/dmarket/seller/key")
                .header("x-dlabsos-request", "true")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "passphrase": passphrase }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let seller_pubkey = body["public_key"].as_str().expect("seller pubkey").to_string();
    f.issue_operational_cert("cert-seller-issued", &seller_pubkey).await;

    let post = |uri: &str, body: Value| {
        let app = f.app.clone();
        let uri = format!("http://x{uri}");
        async move {
            app.oneshot(
                Request::builder()
                    .method("POST")
                    .uri(uri)
                    .header("x-dlabsos-request", "true")
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap()
        }
    };

    // 2. The product is signed, verified locally and broadcast.
    let resp = post(
        "/api/plugins/dmarket/seller/products",
        json!({
            "product_id": "plugin:kasir-publish",
            "display_name": "Kasir Publikasi",
            "description": "Kasir yang diterbitkan dari node penjual",
            "available_kinds": ["lifetime"],
            "min_kernel": "1.3.0",
            "terms_version": "v1",
            "terms_hash": "te".repeat(32),
            "status": "active",
            "category": "operations",
            "tagline": "Diterbitkan oleh penjual sendiri",
            "cert_id": "cert-seller-issued",
            "passphrase": passphrase
        }),
    )
    .await;
    let status = resp.status();
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(status, StatusCode::CREATED, "publish failed: {body}");
    let product_hash = body["content_hash"].as_str().expect("product hash").to_string();
    assert_eq!(body["product"]["publisher_cert_id"], "cert-seller-issued");

    // 3. The free offer is built with the same key, including its signed endpoint binding. The seller
    // endpoint is a known contact here because ordering refuses an unknown one (the real flow is two nodes).
    let seller_peer = "c3".repeat(32);
    f.p2p_node.as_ref().unwrap().contact_add(&seller_peer, false, None).await.expect("add seller contact");
    let _ = &f.seller_endpoint_id;
    let resp = post(
        "/api/plugins/dmarket/seller/offers",
        json!({
            "offer_id": "offer-kasir-publish",
            "product_id": "plugin:kasir-publish",
            "kind": "lifetime",
            "currency": "idr",
            "amount_minor": 0,
            "valid_from": 1000,
            "valid_until": 9_999_999_999i64,
            "payment_channels": [
                { "kind": "bank_transfer", "label": "BCA", "account_name": null, "account_number": "9", "qris_blob_id": null, "note": null }
            ],
            "endpoint_id": seller_peer,
            "encryption_pubkey": "ee".repeat(32),
            "cert_id": "cert-seller-issued",
            "passphrase": passphrase
        }),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::CREATED);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let offer_hash = body["offer_hash"].as_str().expect("offer hash").to_string();

    // 4. The buyer sees the store as a whole and can order the free offer by its hash.
    let catalog = f
        .app
        .clone()
        .oneshot(Request::builder().uri("/api/plugins/dmarket/catalog").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let cat: Value = serde_json::from_slice(&catalog.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let entry = cat["products"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["product"]["product_id"] == "plugin:kasir-publish")
        .expect("published product in the catalog");
    assert_eq!(entry["offers"][0]["offer_hash"], offer_hash);
    assert_eq!(entry["offers"][0]["amount_minor"], 0);
    assert_eq!(product_hash.len(), 64);

    let resp = post(
        "/api/plugins/dmarket/orders",
        json!({ "offer_id": "offer-kasir-publish", "offer_hash": offer_hash, "passphrase": BUYER_PASSPHRASE }),
    )
    .await;
    // The order reaches the mailbox step; a fixture peer has no encryption key, so a delivery failure
    // here is the two-node gap, never a catalog one (the real exchange is the two-node acceptance).
    let status = resp.status();
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    if status == StatusCode::CREATED {
        assert_eq!(body["request_json"]["offer_hash"], offer_hash);
    } else {
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(body["message"].as_str().unwrap_or_default().contains("mailbox"), "{body}");
    }

    // A seller without the cert's key cannot publish under it.
    let resp = post(
        "/api/plugins/dmarket/seller/products",
        json!({
            "product_id": "plugin:kasir-hijack",
            "display_name": "Hijack",
            "available_kinds": ["lifetime"],
            "cert_id": "ae-seller",
            "passphrase": passphrase
        }),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["key"], "dmarket::errors.publish");
    assert!(body["message"].as_str().unwrap_or_default().contains("cert"), "{body}");
}

#[tokio::test]
async fn a_node_signs_its_own_store_profile_once_per_version_and_the_buyer_chooses_trust() {
    let f = setup_dmarket_fixture(true).await;
    let send = |method: &'static str, uri: String, body: Option<Value>| {
        let app = f.app.clone();
        async move {
            let mut request = Request::builder()
                .method(method)
                .uri(uri)
                .header("x-dlabsos-request", "true");
            let body = match body {
                Some(value) => {
                    request = request.header("content-type", "application/json");
                    Body::from(value.to_string())
                }
                None => Body::empty(),
            };
            app.oneshot(request.body(body).unwrap()).await.unwrap()
        }
    };

    // No profile and no key yet.
    let resp = send("GET", "http://x/api/plugins/dmarket/store-profile".into(), None).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(body["profile"].is_null());

    // The key is created once; the second attempt is a 409.
    let resp = send(
        "POST",
        "http://x/api/plugins/dmarket/store-key".into(),
        Some(json!({ "passphrase": "correct horse battery staple" })),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::CREATED);
    let resp = send(
        "POST",
        "http://x/api/plugins/dmarket/store-key".into(),
        Some(json!({ "passphrase": "correct horse battery staple" })),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);

    // The profile is signed with that key and its version moves forward.
    let resp = send(
        "PUT",
        "http://x/api/plugins/dmarket/store-profile".into(),
        Some(json!({
            "display_name": "Arta Studio",
            "description": "Aplikasi kasir untuk desa",
            "passphrase": "correct horse battery staple"
        })),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let first: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(first["profile"]["display_name"], "Arta Studio");
    assert_eq!(first["profile"]["store_version"], 1);
    let store_pubkey = first["profile"]["store_pubkey"].as_str().unwrap().to_string();
    assert_eq!(store_pubkey.len(), 64);
    assert!(!first["profile"]["signature"].as_str().unwrap().is_empty());
    assert_eq!(first["tier"], "community");

    let resp = send(
        "PUT",
        "http://x/api/plugins/dmarket/store-profile".into(),
        Some(json!({ "display_name": "Arta Studio ID", "passphrase": "correct horse battery staple" })),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let second: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(second["profile"]["store_version"], 2);
    assert_eq!(second["profile"]["store_pubkey"], store_pubkey, "the same key signs the new version");

    // A wrong passphrase cannot republish.
    let resp = send(
        "PUT",
        "http://x/api/plugins/dmarket/store-profile".into(),
        Some(json!({ "display_name": "Hijack", "passphrase": "not the right passphrase" })),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["key"], "dmarket::errors.store_key");

    // The directory lists the own store first, community and untrusted until the buyer says otherwise.
    let resp = send("GET", "http://x/api/plugins/dmarket/stores".into(), None).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let stores = body["stores"].as_array().unwrap();
    assert_eq!(stores[0]["own"], true);
    assert_eq!(stores[0]["tier"], "community");
    assert_eq!(stores[0]["trusted"], false);

    let resp = send("POST", format!("http://x/api/plugins/dmarket/stores/{store_pubkey}/trust"), Some(json!({}))).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let resp = send("GET", "http://x/api/plugins/dmarket/stores".into(), None).await;
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["stores"][0]["trusted"], true);

    let resp = send("DELETE", format!("http://x/api/plugins/dmarket/stores/{store_pubkey}/trust"), None).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let resp = send("GET", "http://x/api/plugins/dmarket/stores".into(), None).await;
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["stores"][0]["trusted"], false);

    // A malformed store key is a validation error, not a stored trust.
    let resp = send("POST", "http://x/api/plugins/dmarket/stores/nope/trust".into(), Some(json!({}))).await;
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn the_demo_catalog_fills_an_empty_store_and_never_shadows_a_signed_product() {
    let f = setup_dmarket_fixture(true).await;
    let post = |uri: &str, body: Value| {
        let app = f.app.clone();
        let uri = format!("http://x{uri}");
        async move {
            app.oneshot(
                Request::builder()
                    .method("POST")
                    .uri(uri)
                    .header("x-dlabsos-request", "true")
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap()
        }
    };

    // Seeding is a demo action: it needs an explicit force.
    let resp = post("/api/plugins/dmarket/catalog/seed", json!({})).await;
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let resp = post("/api/plugins/dmarket/catalog/seed", json!({ "force": true })).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let report: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(report["products"].as_u64().unwrap() >= 15, "{report}");
    assert!(report["offers"].as_u64().unwrap() >= 15, "{report}");

    let catalog = f
        .app
        .clone()
        .oneshot(Request::builder().uri("/api/plugins/dmarket/catalog").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let cat: Value = serde_json::from_slice(&catalog.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let products = cat["products"].as_array().unwrap();
    assert!(products.iter().any(|p| p["product"]["product_id"] == "bundle:dlabs-pro-suite"));
    let bundle = products.iter().find(|p| p["product"]["product_id"] == "bundle:dlabs-pro-suite").unwrap();
    assert_eq!(bundle["product"]["category"], "system");
    assert_eq!(bundle["offers"][0]["amount_minor"], 1_000_000);
    assert_eq!(bundle["offers"][0]["original_amount_minor"], 2_500_000);

    // A genuinely signed product of a seeded id wins: the demo rows give way on ingest.
    f.seed_root_and_certs().await;
    f.ingest_valid_product("plugin:dspec").await;
    let catalog = f
        .app
        .clone()
        .oneshot(Request::builder().uri("/api/plugins/dmarket/catalog").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let cat: Value = serde_json::from_slice(&catalog.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let dspec = cat["products"].as_array().unwrap().iter().find(|p| p["product"]["product_id"] == "plugin:dspec").unwrap();
    assert_eq!(dspec["product"]["display_name"], "Product plugin:dspec", "the signed row, not the demo one");

    // Purge empties the store again, with the same force guard.
    let resp = post("/api/plugins/dmarket/catalog/purge", json!({ "force": true })).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let catalog = f
        .app
        .clone()
        .oneshot(Request::builder().uri("/api/plugins/dmarket/catalog").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let cat: Value = serde_json::from_slice(&catalog.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(cat["products"].as_array().unwrap().iter().all(|p| p["product"]["signature"].as_str().unwrap_or_default() != "seed-signature-plugin:dspec"));
}

#[tokio::test]
async fn discovery_lists_nothing_when_quiet_and_connect_queues_its_catch_ups() {
    let f = setup_dmarket_fixture(true).await;
    f.seed_root_and_certs().await;

    let nearby = f
        .app
        .clone()
        .oneshot(Request::builder().uri("/api/plugins/dmarket/discovery/nearby").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(nearby.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(&nearby.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(body["reachable_contacts"].is_array());
    assert!(body["nearby_peers"].is_array());

    let peer = "d4".repeat(32);
    let connect = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/plugins/dmarket/discovery/connect")
                .header("x-dlabsos-request", "true")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "endpoint_id": peer }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(connect.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(&connect.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["connected"], true);
    assert_eq!(body["endpoint_id"], peer);

    // Three catch-up attempts: now, 20 s and 90 s, so a store that is still starting is caught.
    let jobs: Vec<(String, String)> = sqlx::query_as("SELECT job_type, payload FROM core_jobs WHERE job_type = 'dmarket.catch-up-peer'")
        .fetch_all(&f.core_pool)
        .await
        .unwrap();
    assert_eq!(jobs.len(), 3, "{jobs:?}");
    assert!(jobs.iter().all(|(_, payload)| payload.contains(&peer)));

    // A malformed endpoint is a validation error, not a silent success.
    let bad = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/plugins/dmarket/discovery/connect")
                .header("x-dlabsos-request", "true")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "endpoint_id": "nope" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn a_submission_to_a_remote_signer_is_pinned_and_only_that_signer_may_review_it() {
    let f = setup_dmarket_fixture(true).await;
    f.seed_root_and_certs().await;
    let node = f.p2p_node.clone().unwrap();
    let signer = "c7".repeat(32);
    // A submission travels over the mailbox, which only talks to known contacts.
    node.contact_add(&signer, false, None).await.expect("add signer contact");
    let boundary = "----dlabsos-submit";
    let fields = [
        ("publisher_name", "Arta Studio"),
        ("product_id", "plugin:kasir-desa"),
        ("display_name", "Kasir Desa"),
        ("category", "operations"),
        ("tagline", "Kasir untuk desa"),
        ("description", "Kasir ringan untuk warung desa."),
        ("price_annual_idr", "150000"),
        ("target_signer_endpoint_id", signer.as_str()),
    ];
    let zip_bytes = submission_zip("kasir-desa", "Kasir Desa", true);
    let post = |form: Vec<u8>| {
        let app = f.app.clone();
        async move {
            app.oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/plugins/dmarket/submissions")
                    .header("x-dlabsos-request", "true")
                    .header("content-type", format!("multipart/form-data; boundary={boundary}"))
                    .body(Body::from(form))
                    .unwrap(),
            )
            .await
            .unwrap()
        }
    };

    let resp = post(submission_form(boundary, &zip_bytes, &fields)).await;
    assert_eq!(resp.status(), StatusCode::CREATED);
    let row: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let submission_id = row["submission_id"].as_str().expect("submission id").to_string();
    // The signer id here has no reachable node behind it, so the mailbox step fails and says why;
    // the zip is pinned first, and a real signer is one contact away (two-node acceptance in W1).
    assert_eq!(row["delivery"], "failed", "a stalled signer is recorded, not hidden");
    assert!(
        row["delivery_error"].as_str().unwrap_or_default().contains("recipient unknown"),
        "{}",
        row["delivery_error"]
    );
    assert_eq!(row["target_signer_endpoint_id"], signer);
    assert_eq!(row["min_kernel"], "1.4.0", "the manifest compat fills in");
    let artifact = row["artifact_sha256"].as_str().unwrap();
    assert!(node.blob_has(artifact), "the zip is a blob the signer can pull");
    assert!(node.blob_pins().contains(&artifact.to_string()));

    // A status frame from anyone but the target signer changes nothing.
    // DMarket may send into the review inbox but ignores what lands there: the queue is DMarket Ops'.
    assert_eq!(f.manager.dispatch_p2p_frame(&review_frame(&submission_id, &signer)).await.unwrap(), 1);
    assert!(sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM dmarket_outbound_submissions")
        .fetch_one(&f.dmarket_pool)
        .await
        .unwrap()
        >= 1);

    let status = |sender: &str, state: &str| {
        json!({
            "type": "mailbox", "app": "dmarket-submissions", "msg_type": "app-submission-status",
            "id": format!("{submission_id}:{state}:{sender}"), "sender": sender,
            "payload": json!({ "submission_id": submission_id, "status": state, "reviewer_note": "fine" }).to_string(),
        })
    };
    assert_eq!(f.manager.dispatch_p2p_frame(&status(&"ab".repeat(32), "rejected")).await.unwrap(), 1);
    let listed: Value = serde_json::from_slice(
        &f.app
            .clone()
            .oneshot(Request::builder().uri("/api/plugins/dmarket/submissions").body(Body::empty()).unwrap())
            .await
            .unwrap()
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes(),
    )
    .unwrap();
    assert_eq!(listed["submissions"][0]["status"], "pending_review");

    assert_eq!(f.manager.dispatch_p2p_frame(&status(&signer, "changes_requested")).await.unwrap(), 1);
    let after: Value = serde_json::from_slice(
        &f.app
            .clone()
            .oneshot(Request::builder().uri("/api/plugins/dmarket/submissions").body(Body::empty()).unwrap())
            .await
            .unwrap()
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes(),
    )
    .unwrap();
    assert_eq!(after["submissions"][0]["status"], "changes_requested");
    assert_eq!(after["submissions"][0]["reviewer_note"], "fine");

    // An archive without a root manifest is refused before anything is stored.
    let bad = submission_zip("kasir-desa", "Kasir Desa", false);
    let resp = post(submission_form(boundary, &bad, &fields)).await;
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(body["message"].as_str().unwrap().contains("no manifest.json"), "{body}");

    // Resending an undeliverable row fails with a 502 and keeps the row.
    let resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/plugins/dmarket/submissions/{submission_id}/resend"))
                .header("x-dlabsos-request", "true")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_GATEWAY);

    // A local submission (no target) has nothing to resend.
    let local_fields = [("publisher_name", "Arta Studio"), ("product_id", "plugin:kasir-kota"), ("display_name", "Kasir Kota"), ("price_annual_idr", "0")];
    let resp = post(submission_form(boundary, &submission_zip("kasir-kota", "Kasir Kota", true), &local_fields)).await;
    assert_eq!(resp.status(), StatusCode::CREATED);
    let local: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(local["delivery"], "local");
    let resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/plugins/dmarket/submissions/{}/resend", local["submission_id"].as_str().unwrap()))
                .header("x-dlabsos-request", "true")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

async fn load_goods(f: &TestFixture) {
    use dlabs_keyvault::{HotKeyVault, KeyVaultPaths};
    let manifest: Value = serde_json::from_str(include_str!("../../../plugins/DMarketGoods/manifest.json")).unwrap();
    let perms = PackagePermissions::from_manifest_value(&manifest).expect("parse dmarket-goods manifest permissions");
    let wasm = include_bytes!("../../../plugins/DMarketGoods/server/backend.wasm");
    f.manager
        .load_package_with_options(
            "dmarket-goods",
            "1.0.0",
            wasm,
            Some(PackageLimits::default()),
            Some(perms),
            None,
        )
        .await
        .expect("load dmarket-goods package");
    let pool = f
        .manager
        .get_package("dmarket-goods")
        .await
        .expect("dmarket-goods package")
        .db_pool
        .clone()
        .expect("dmarket-goods db pool");
    sqlx::raw_sql(include_str!("../../../plugins/DMarketGoods/server/migrations/0001_baseline.sql"))
        .execute(&pool)
        .await
        .expect("run dmarket-goods baseline migration");
    // The merchant key is issued by the CLI in real installs; here it is seeded like the buyer key.
    let storage = f.state.config.storage_dir();
    let envelope = KeyVaultPaths::envelope(&storage, "merchant");
    let attempts = KeyVaultPaths::attempts(&storage, "merchant");
    std::fs::create_dir_all(envelope.parent().unwrap()).unwrap();
    let vault = HotKeyVault::new(
        "merchant",
        dlabs_licensing::domain_separation::NETWORK_ID,
        envelope,
        std::sync::Arc::from(dlabs_keyvault::MachineIdResolver::detect()),
        dlabs_keyvault::FailedAttemptTracker::new(attempts),
    );
    if !vault.exists() {
        vault.generate("uji-merchant-passphrase").expect("generate merchant key");
    }
}

fn goods_frame(app: &str, msg_type: &str, sender: &str, payload: Value) -> Value {
    json!({
        "type": "mailbox",
        "app": app,
        "msg_type": msg_type,
        "id": format!("{msg_type}:{}", payload.get("order_id").and_then(Value::as_str).unwrap_or("x")),
        "sender": sender,
        "payload": payload.to_string(),
    })
}

#[tokio::test]
async fn goods_listings_orders_and_the_contact_exchange_stay_pii_light() {
    let f = setup_dmarket_fixture(true).await;
    load_goods(&f).await;
    let own = f.seller_endpoint_id.clone();
    let send = |method: &'static str, path: String, body: Option<Value>| {
        let app = f.app.clone();
        async move {
            let mut request = Request::builder()
                .method(method)
                .uri(format!("http://x{path}"))
                .header("x-dlabsos-request", "true");
            let body = match body {
                Some(value) => {
                    request = request.header("content-type", "application/json");
                    Body::from(value.to_string())
                }
                None => Body::empty(),
            };
            app.oneshot(request.body(body).unwrap()).await.unwrap()
        }
    };
    let parse = |resp: axum::response::Response<axum::body::Body>| async move {
        let status = resp.status();
        let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
        (status, body)
    };

    let (status, body) = parse(
        send(
            "POST",
            "/api/plugins/dmarket-goods/listings".into(),
            Some(json!({
                "title": "Sepatu bekas",
                "description": "Ukuran 42, masih bagus",
                "category": "fashion",
                "currency": "IDR",
                "amount_minor": 150000,
                "shipping_regions": ["Jawa"],
                "stock_hint": "available",
                "passphrase": "uji-merchant-passphrase"
            })),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["self_signed"], true);
    assert_eq!(body["is_mine"], true);
    assert_eq!(body["following_seller"], true);
    assert_eq!(body["seller_endpoint_id"], own);
    let listing_id = body["listing_id"].as_str().unwrap().to_string();
    let content_hash = body["content_hash"].as_str().unwrap().to_string();

    // The list endpoint only serves sellers this node follows; publishing follows self.
    let (status, body) = parse(send("GET", "/api/plugins/dmarket-goods/listings".into(), None).await).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["listings"].as_array().unwrap().len(), 1);
    assert_eq!(body["following"].as_array().unwrap()[0], own);

    // A buyer order is pinned to the signed listing version.
    let (status, body) = parse(
        send(
            "POST",
            "/api/plugins/dmarket-goods/orders".into(),
            Some(json!({
                "listing_id": listing_id,
                "quantity": 1,
                "shipping_region": "Jawa",
                "passphrase": BUYER_PASSPHRASE
            })),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let order_id = body["order_id"].as_str().unwrap().to_string();
    assert_eq!(body["status"], "submitted");
    assert_eq!(body["request"]["listing_content_hash"], content_hash);
    let request = body["request"].clone();

    // The seller's copy is born from the mailbox frame.
    let order_frame = goods_frame("dmarket-order", "listing-order-request", &own, request);
    assert!(f.manager.dispatch_p2p_frame(&order_frame).await.unwrap() >= 1);

    let (status, body) = parse(
        send(
            "POST",
            format!("/api/plugins/dmarket-goods/orders/{order_id}/accept"),
            Some(json!({
                "item_minor": 150000,
                "shipping_minor": 20000,
                "currency": "IDR",
                "payment_deadline_days": 3,
                "payment_instructions": "Transfer BCA 1234",
                "passphrase": "uji-merchant-passphrase"
            })),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "accepted");
    let accepted = body["accepted"].clone();
    let accepted_frame = goods_frame("dmarket-order", "listing-order-accepted", &own, accepted);
    assert!(f.manager.dispatch_p2p_frame(&accepted_frame).await.unwrap() >= 1);

    // The address is a separate, explicit disclosure — and never appears in a list.
    let contact = json!({
        "recipient_name": "Budi",
        "phone": "081200000000",
        "address_lines": ["Jl. Mawar 1"],
        "postal_code": "40111"
    });
    let (status, body) = parse(
        send(
            "POST",
            format!("/api/plugins/dmarket-goods/orders/{order_id}/contact"),
            Some(contact.clone()),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["contact_hash"].as_str().unwrap().len(), 64);
    assert_eq!(body["order"]["contact"]["present"], true);
    assert!(body["order"]["contact"]["details"].is_null(), "the list/detail path must not leak the address");

    let contact_frame = goods_frame(
        "dmarket-order",
        "order-contact",
        &own,
        json!({ "order_id": order_id, "contact": contact }),
    );
    assert!(f.manager.dispatch_p2p_frame(&contact_frame).await.unwrap() >= 1);

    // Payment reported by the buyer, then shipped by the seller.
    let (status, body) = parse(
        send(
            "POST",
            format!("/api/plugins/dmarket-goods/orders/{order_id}/report-payment"),
            Some(json!({
                "transfer_reference": "TRX-1",
                "amount_claimed": 170000,
                "passphrase": BUYER_PASSPHRASE
            })),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "payment_reported");
    let payment_frame = goods_frame("dmarket-order", "payment-reported", &own, body["payment_reported"].clone());
    assert!(f.manager.dispatch_p2p_frame(&payment_frame).await.unwrap() >= 1);

    let (status, body) = parse(
        send(
            "POST",
            format!("/api/plugins/dmarket-goods/orders/{order_id}/ship"),
            Some(json!({
                "carrier": "JNE",
                "tracking_ref": "JNE-1",
                "passphrase": "uji-merchant-passphrase"
            })),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "shipped");
    let shipment = body["fulfillment"]["shipment"].clone();
    let shipment_frame = goods_frame("dmarket-order", "order-shipped", &own, shipment);
    assert!(f.manager.dispatch_p2p_frame(&shipment_frame).await.unwrap() >= 1);

    let (status, body) = parse(
        send(
            "POST",
            format!("/api/plugins/dmarket-goods/orders/{order_id}/received"),
            Some(json!({ "note": "Sampai dengan baik", "passphrase": BUYER_PASSPHRASE })),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "received");
    let delivery_frame = goods_frame("dmarket-order", "order-received", &own, body["fulfillment"]["delivery"].clone());
    assert!(f.manager.dispatch_p2p_frame(&delivery_frame).await.unwrap() >= 1);

    // The receipt starts as a claim and only counts after the counterparty signs it.
    let (status, body) = parse(
        send(
            "POST",
            "/api/plugins/dmarket-goods/receipts".into(),
            Some(json!({
                "order_id": order_id,
                "outcome": "completed",
                "rating": 5,
                "note": "Penjual responsif",
                "as": "buyer",
                "passphrase": BUYER_PASSPHRASE
            })),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["countersigned"], false);
    let receipt_id = body["receipt_id"].as_str().unwrap().to_string();

    let (_, body) = parse(send("GET", "/api/plugins/dmarket-goods/receipts".into(), None).await).await;
    assert_eq!(body["receipts"][0]["status"], "klaim");
    assert_eq!(body["receipts"][0]["counts_toward_score"], false);

    let (status, body) = parse(
        send(
            "POST",
            format!("/api/plugins/dmarket-goods/receipts/{receipt_id}/countersign"),
            Some(json!({ "as": "seller", "passphrase": "uji-merchant-passphrase" })),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["countersigned"], true);

    let (status, body) = parse(send("GET", format!("/api/plugins/dmarket-goods/reputation/{own}"), None).await).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["has_score"], true);
    assert_eq!(body["full"], 1);

    // A search query is dispatched asynchronously; an answer for it is ranked and stored.
    let (status, body) = parse(
        send(
            "POST",
            "/api/plugins/dmarket-goods/search".into(),
            Some(json!({ "terms": "Sepatu" })),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let query_id = body["query_id"].as_str().unwrap().to_string();
    let answer = goods_frame(
        "dmarket-search",
        "search-answer",
        "peer-endpoint",
        json!({
            "kind": "search-answer",
            "answer": {
                "query_id": query_id,
                "answered_by": "peer-endpoint",
                "hop": 1,
                "listings": [ {
                    "network_id": dlabs_licensing::domain_separation::NETWORK_ID,
                    "listing_id": "lst_peer",
                    "seller_signer_pubkey": "ab".repeat(32),
                    "seller_endpoint_id": "peer-endpoint",
                    "seller_encryption_pubkey": "ee".repeat(32),
                    "title": "Sepatu kulit",
                    "description": "Baru",
                    "category": "fashion",
                    "currency": "IDR",
                    "amount_minor": 200000,
                    "shipping_regions": [],
                    "shipping_note": null,
                    "media": [],
                    "stock_hint": "available",
                    "status": "active",
                    "listing_version": 1,
                    "published_at": 1,
                    "signature": "00",
                    "schema_version": dlabs_licensing::domain_separation::SCHEMA_VERSION
                } ]
            }
        }),
    );
    // An unsigned listing is refused; the answer is stored but contributes nothing.
    assert!(f.manager.dispatch_p2p_frame(&answer).await.unwrap() >= 1);
    let (status, body) = parse(
        send("GET", format!("/api/plugins/dmarket-goods/search/{query_id}"), None).await,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["results"].as_array().unwrap().len(), 0);
    assert_eq!(body["notice"]["incomplete"].as_str().unwrap().contains("TIDAK PERNAH LENGKAP"), true);
}

fn org_frame(msg_type: &str, sender: &str, payload: Value) -> Value {
    json!({
        "type": "mailbox",
        "app": "dlicense-org",
        "msg_type": msg_type,
        "id": format!("{msg_type}:{}", payload.get("request_id").and_then(Value::as_str).or(payload.get("member_id").and_then(Value::as_str)).unwrap_or("x")),
        "sender": sender,
        "payload": payload.to_string(),
    })
}

#[tokio::test]
async fn a_member_joins_an_organization_requests_a_seat_and_loses_it_when_revoked() {
    let f = setup_dmarket_fixture(true).await;
    let send = |method: &'static str, path: &str, body: Option<Value>| {
        let app = f.app.clone();
        let uri = format!("http://x/api/plugins/dmarket{path}");
        async move {
            let mut request = Request::builder().method(method).uri(uri).header("x-dlabsos-request", "true");
            let body = match &body {
                Some(value) => {
                    request = request.header("content-type", "application/json");
                    Body::from(value.to_string())
                }
                None => Body::empty(),
            };
            app.oneshot(request.body(body).unwrap()).await.unwrap()
        }
    };

    let resp = send("GET", "/org/status", None).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(body["membership"].is_null());
    assert_eq!(body["requests"].as_array().unwrap().len(), 0);

    // A join without an organization is a validation error, not a stored row.
    let resp = send("POST", "/org/join", Some(json!({ "display_name": "Budi" }))).await;
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let resp = send(
        "POST",
        "/org/join",
        Some(json!({
            "org_endpoint_id": "org-endpoint",
            "display_name": "Budi",
            "department": "Operasional",
            "invite_token": "ORG-TOKEN"
        })),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["membership"]["status"], "pending");
    let member_id = body["membership"]["member_id"].as_str().unwrap().to_string();

    // A seat request needs an active membership.
    let resp = send("POST", "/org/requests", Some(json!({ "product_id": "plugin:kasir" }))).await;
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // The organization's decision arrives over the mailbox.
    let frame = org_frame(
        "org-join-decision",
        "org-endpoint",
        json!({
            "member_id": member_id,
            "approved": true,
            "org_id": "org_1",
            "org_name": "PT Desa Digital",
            "org_pubkey": "aa".repeat(32)
        }),
    );
    assert_eq!(f.manager.dispatch_p2p_frame(&frame).await.unwrap(), 1);
    let resp = send("GET", "/org/status", None).await;
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["membership"]["status"], "active");
    assert_eq!(body["membership"]["org_name"], "PT Desa Digital");

    // A decision from a different peer is ignored.
    let forged = org_frame(
        "org-join-decision",
        "someone-else",
        json!({ "member_id": member_id, "approved": false }),
    );
    assert_eq!(f.manager.dispatch_p2p_frame(&forged).await.unwrap(), 1);
    let resp = send("GET", "/org/status", None).await;
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["membership"]["status"], "active");

    // The seat request is clamped to a year and answered by the org.
    let resp = send(
        "POST",
        "/org/requests",
        Some(json!({ "product_id": "plugin:kasir", "request_type": "renew", "term_days": 400 })),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["request"]["term_days"], "365");
    assert_eq!(body["request"]["status"], "requested");
    let request_id = body["request"]["request_id"].as_str().unwrap().to_string();

    let frame = org_frame(
        "org-request-decision",
        "org-endpoint",
        json!({ "request_id": request_id, "status": "active", "note": "seat issued" }),
    );
    assert_eq!(f.manager.dispatch_p2p_frame(&frame).await.unwrap(), 1);
    let resp = send("GET", "/org/status", None).await;
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["requests"][0]["status"], "active");
    assert_eq!(body["requests"][0]["review_note"], "seat issued");

    // The org takes the seat back.
    let frame = org_frame(
        "org-seat-revoked",
        "org-endpoint",
        json!({ "product_id": "plugin:kasir", "reason": "employee_offboarded" }),
    );
    assert_eq!(f.manager.dispatch_p2p_frame(&frame).await.unwrap(), 1);
    let resp = send("GET", "/org/status", None).await;
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["requests"][0]["status"], "revoked");
    assert_eq!(body["requests"][0]["review_note"], "employee_offboarded");

    // Leaving keeps the row for history and closes it.
    let resp = send("POST", "/org/leave", None).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let resp = send("GET", "/org/status", None).await;
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(body["membership"].is_null());
}

async fn load_license_org(f: &TestFixture) -> sqlx::SqlitePool {
    let manifest: Value = serde_json::from_str(include_str!("../../../plugins/DLicenseOrg/manifest.json")).unwrap();
    let perms = PackagePermissions::from_manifest_value(&manifest).expect("parse dlicense-org manifest permissions");
    let wasm = include_bytes!("../../../plugins/DLicenseOrg/server/backend.wasm");
    f.manager
        .load_package_with_options(
            "dlicense-org",
            "0.1.0",
            wasm,
            Some(PackageLimits::default()),
            Some(perms),
            None,
        )
        .await
        .expect("load dlicense-org package");
    let pool = f
        .manager
        .get_package("dlicense-org")
        .await
        .expect("dlicense-org package")
        .db_pool
        .clone()
        .expect("dlicense-org db pool");
    sqlx::raw_sql(include_str!("../../../plugins/DLicenseOrg/server/migrations/0001_baseline.sql"))
        .execute(&pool)
        .await
        .expect("run dlicense-org baseline migration");
    pool
}

fn license_org_frame(msg_type: &str, sender: &str, payload: Value) -> Value {
    json!({
        "type": "mailbox",
        "app": "dlicense-org",
        "msg_type": msg_type,
        "id": format!("{msg_type}:{}", payload.get("request_id").and_then(Value::as_str).unwrap_or("x")),
        "sender": sender,
        "payload": payload.to_string(),
    })
}

#[tokio::test]
async fn an_organization_enrolls_a_member_by_invite_and_answers_its_seat_request() {
    let f = setup_dmarket_fixture(true).await;
    load_license_org(&f).await;
    let send = |method: &'static str, path: String, body: Option<Value>| {
        let app = f.app.clone();
        async move {
            let mut request = Request::builder()
                .method(method)
                .uri(format!("http://x{path}"))
                .header("x-dlabsos-request", "true");
            let body = match body {
                Some(value) => {
                    request = request.header("content-type", "application/json");
                    Body::from(value.to_string())
                }
                None => Body::empty(),
            };
            app.oneshot(request.body(body).unwrap()).await.unwrap()
        }
    };
    let json_of = |resp: axum::response::Response<axum::body::Body>| async move {
        let status = resp.status();
        let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
        (status, body)
    };

    let (status, body) = json_of(send("GET", "/api/plugins/dlicense-org/overview".into(), None).await).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["profile"].is_null());
    assert_eq!(body["summary"]["active_members"], 0);

    // Verification needs a DLabs endpoint.
    let (status, _) = json_of(
        send(
            "POST",
            "/api/plugins/dlicense-org/profile".into(),
            Some(json!({ "org_name": "PT Desa Digital" })),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = json_of(send("POST", "/api/plugins/dlicense-org/profile/verify".into(), None).await).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(body["message"].as_str().unwrap().contains("DLabs endpoint"));

    // An invite auto-approves the member that presents it.
    let (status, body) = json_of(
        send(
            "POST",
            "/api/plugins/dlicense-org/invites".into(),
            Some(json!({ "department": "Operasional", "max_uses": 2 })),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let raw_token = body["raw_token"].as_str().unwrap().to_string();
    assert!(raw_token.starts_with("ORG-"));

    // The member node asks to join, and the org receives that frame.
    let (status, body) = json_of(
        send(
            "POST",
            "/api/plugins/dmarket/org/join".into(),
            Some(json!({ "org_endpoint_id": f.seller_endpoint_id, "display_name": "Budi", "invite_token": raw_token })),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let member_id = body["membership"]["member_id"].as_str().unwrap().to_string();
    let join_frame = license_org_frame(
        "org-join-request",
        &f.seller_endpoint_id,
        json!({
            "member_id": member_id,
            "member_node_pubkey": f.seller_endpoint_id,
            "member_endpoint_id": f.seller_endpoint_id,
            "display_name": "Budi",
            "invite_token": raw_token
        }),
    );
    assert!(f.manager.dispatch_p2p_frame(&join_frame).await.unwrap() >= 1);

    let (status, body) = json_of(send("GET", "/api/plugins/dlicense-org/members".into(), None).await).await;
    assert_eq!(status, StatusCode::OK);
    let member = body["members"].as_array().unwrap().first().expect("the enrolled member").clone();
    assert_eq!(member["status"], "active");
    assert_eq!(member["department"], "Operasional");
    assert_eq!(body["invites"][0]["used_count"], "1");

    // The member side learns the decision.
    let decision = org_frame(
        "org-join-decision",
        &f.seller_endpoint_id,
        json!({ "member_id": member_id, "approved": true, "org_id": "org_test", "org_name": "PT Desa Digital" }),
    );
    assert!(f.manager.dispatch_p2p_frame(&decision).await.unwrap() >= 1);
    let (_, body) = json_of(send("GET", "/api/plugins/dmarket/org/status".into(), None).await).await;
    assert_eq!(body["membership"]["status"], "active");

    // A policy with a prepaid pool auto-approves the next seat request.
    let (status, _) = json_of(
        send(
            "POST",
            "/api/plugins/dlicense-org/policies".into(),
            Some(json!({ "product_id": "plugin:kasir", "auto_approve": true, "max_term_days": 365 })),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let grant = license_org_frame(
        "org-pool-grant",
        &f.seller_endpoint_id,
        json!({ "pool_id": "pool_1", "product_id": "plugin:kasir", "total_seats": 5, "term_days": 365 }),
    );
    assert!(f.manager.dispatch_p2p_frame(&grant).await.unwrap() >= 1);

    let (status, body) = json_of(
        send(
            "POST",
            "/api/plugins/dmarket/org/requests".into(),
            Some(json!({ "product_id": "plugin:kasir", "request_type": "issue", "term_days": 365 })),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let request_id = body["request"]["request_id"].as_str().unwrap().to_string();
    let request_frame = license_org_frame(
        "org-license-request",
        &f.seller_endpoint_id,
        json!({
            "request_id": request_id,
            "member_node_pubkey": f.seller_endpoint_id,
            "product_id": "plugin:kasir",
            "request_type": "issue",
            "term_days": 365
        }),
    );
    assert!(f.manager.dispatch_p2p_frame(&request_frame).await.unwrap() >= 1);

    let (status, body) = json_of(send("GET", "/api/plugins/dlicense-org/requests".into(), None).await).await;
    assert_eq!(status, StatusCode::OK);
    let request = body["requests"].as_array().unwrap().first().expect("the seat request").clone();
    assert_eq!(request["status"], "org_approved");
    assert_eq!(request["reviewed_by"], "policy:auto");

    // The seat is issued by DLabs, then reclaimed by the org.
    let receipt = license_org_frame(
        "org-activation-receipt",
        &f.seller_endpoint_id,
        json!({
            "batch_id": "batch_1",
            "seats": [{
                "request_id": request_id,
                "license_id": "lic_1",
                "product_id": "plugin:kasir",
                "member_id": member_id
            }]
        }),
    );
    assert!(f.manager.dispatch_p2p_frame(&receipt).await.unwrap() >= 1);
    let (_, body) = json_of(send("GET", "/api/plugins/dlicense-org/overview".into(), None).await).await;
    assert_eq!(body["summary"]["active_seats"], 1);
    let seat_id = body["seats"][0]["seat_id"].as_str().unwrap().to_string();

    let (status, body) = json_of(
        send(
            "POST",
            format!("/api/plugins/dlicense-org/seats/{seat_id}/reclaim"),
            Some(json!({ "reason": "employee_offboarded" })),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["seat"]["status"], "reclaimed");

    let (status, body) = json_of(send("GET", "/api/plugins/dlicense-org/audit".into(), None).await).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!body["logs"].as_array().unwrap().is_empty());

    // A batch can only be submitted with approved requests, and a payment needs a batch.
    let (status, _) = json_of(
        send(
            "POST",
            "/api/plugins/dlicense-org/batches".into(),
            Some(json!({ "request_ids": [request_id], "billing_mode": "invoice_transfer" })),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "the request is already active, not approved");
    let (status, _) = json_of(
        send(
            "POST",
            "/api/plugins/dlicense-org/batches/batch_missing/report-payment".into(),
            Some(json!({ "transfer_reference": "TRX-1", "amount_claimed": 100 })),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

fn reseller_frame(msg_type: &str, sender: &str, payload: Value) -> Value {
    json!({
        "type": "mailbox",
        "app": "dmarket-reseller",
        "msg_type": msg_type,
        "id": format!("{msg_type}:{}", payload.get("agreement_id").and_then(Value::as_str).unwrap_or("x")),
        "sender": sender,
        "payload": payload.to_string(),
    })
}

#[tokio::test]
async fn a_reseller_applies_gets_a_counter_offer_and_the_store_settles_the_sale() {
    let f = setup_dmarket_fixture(true).await;
    let send = |method: &'static str, path: String, body: Option<Value>| {
        let app = f.app.clone();
        async move {
            let mut request = Request::builder()
                .method(method)
                .uri(format!("http://x/api/plugins/dmarket{path}"))
                .header("x-dlabsos-request", "true");
            let body = match body {
                Some(value) => {
                    request = request.header("content-type", "application/json");
                    Body::from(value.to_string())
                }
                None => Body::empty(),
            };
            app.oneshot(request.body(body).unwrap()).await.unwrap()
        }
    };

    let resp = send("GET", "/reseller/overview".into(), None).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["my_agreements"].as_array().unwrap().len(), 0);
    assert!(body["store_policy"].is_null());

    let resp = send("POST", "/reseller/apply".into(), Some(json!({ "reseller_name": "Rina" }))).await;
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let store_pubkey = "cc".repeat(32);
    let resp = send(
        "POST",
        "/reseller/apply".into(),
        Some(json!({
            "target_store_pubkey": store_pubkey,
            "target_endpoint_id": "store-endpoint",
            "target_name": "Arta Studio",
            "reseller_name": "Rina",
            "commission_value": 20
        })),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["agreement"]["status"], "pending_store");
    let my_agreement = body["agreement"]["agreement_id"].as_str().unwrap().to_string();

    // The store answers with a counter-offer, then the reseller accepts it.
    let frame = reseller_frame(
        "reseller-decision",
        "store-endpoint",
        json!({ "agreement_id": my_agreement, "status": "counter_offered", "commission_value": 25, "proposed_by": "store" }),
    );
    assert_eq!(f.manager.dispatch_p2p_frame(&frame).await.unwrap(), 1);
    let resp = send(
        "POST",
        format!("/reseller/agreements/{my_agreement}/accept-counter"),
        Some(json!({})),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["agreement"]["status"], "active");
    assert_eq!(body["agreement"]["commission_value"], 25);

    // A sale under the agreement splits the gross and consumes the quota.
    let resp = send(
        "POST",
        format!("/reseller/agreements/{my_agreement}/issue"),
        Some(json!({ "buyer_node_pubkey": "dd".repeat(32), "product_id": "plugin:kasir", "gross_amount_minor": 100000 })),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["sale"]["reseller_share_minor"], 25000);
    assert_eq!(body["sale"]["store_share_minor"], 75000);
    let sale_id = body["sale"]["sale_id"].as_str().unwrap().to_string();

    let resp = send("POST", format!("/reseller/store/sales/{sale_id}/settle"), Some(json!({}))).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["sale"]["settlement_status"], "settled");

    // The store side: an application to this node, auto-approved by policy.
    let resp = send(
        "POST",
        "/reseller/store/policy".into(),
        Some(json!({ "open_for_reseller": true, "auto_approve": true, "default_commission_value": 30 })),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["policy"]["auto_approve"], true);

    let peer_agreement = "agr_peer_1";
    let frame = reseller_frame(
        "reseller-apply",
        "peer-endpoint",
        json!({
            "agreement_id": peer_agreement,
            "reseller_node_pubkey": "ee".repeat(32),
            "reseller_endpoint_id": "peer-endpoint",
            "reseller_name": "Peer Reseller",
            "target_store_pubkey": f.seller_endpoint_id,
            "target_endpoint_id": f.seller_endpoint_id,
            "target_name": "DLabsOS Store",
            "commission_value": 10
        }),
    );
    assert_eq!(f.manager.dispatch_p2p_frame(&frame).await.unwrap(), 1);
    let resp = send("GET", "/reseller/overview".into(), None).await;
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let store_agreement = body["store_agreements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["agreement_id"] == peer_agreement)
        .expect("the peer application is stored on the store side")
        .clone();
    assert_eq!(store_agreement["status"], "active", "auto-approve activates the agreement");
    assert_eq!(store_agreement["commission_value"], 30, "the store policy wins over the proposer's terms");

    // The quota is a hard stop, and an unknown agreement is a 422 rather than a 500.
    let resp = send(
        "POST",
        format!("/reseller/store/agreements/{peer_agreement}/quota"),
        Some(json!({ "dynamic_quota": 0 })),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let resp = send(
        "POST",
        format!("/reseller/store/agreements/{peer_agreement}/review"),
        Some(json!({ "decision": "reject" })),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let resp = send("POST", "/reseller/agreements/agr_missing/accept-counter".into(), Some(json!({}))).await;
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn an_offer_version_replaces_the_old_one_and_a_free_order_skips_payment() {
    let f = setup_dmarket_fixture(true).await;
    f.seed_root_and_certs().await;
    f.ingest_valid_product("plugin:versi").await;

    // v1 sells now; v2 is published a moment later as a new object with the same offer_id.
    let (v1, v1_hash) = signed_offer_envelope_with("offer-versioned", "plugin:versi", &f.seller_endpoint_id, json!({}));
    assert_eq!(f.post_inbound(v1).await.0, StatusCode::OK);
    // Published later but already started: it sorts ahead of v1 and becomes the current version.
    let (v2, v2_hash) = signed_offer_envelope_with(
        "offer-versioned",
        "plugin:versi",
        &f.seller_endpoint_id,
        json!({ "valid_from": 1500 }),
    );
    assert_eq!(f.post_inbound(v2).await.0, StatusCode::OK);

    let catalog = |f: &TestFixture| {
        let app = f.app.clone();
        async move {
            let resp = app
                .oneshot(Request::builder().uri("/api/plugins/dmarket/catalog").body(Body::empty()).unwrap())
                .await
                .unwrap();
            let cat: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
            cat["products"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["product"]["product_id"] == "plugin:versi")
                .cloned()
                .unwrap()
        }
    };
    let entry = catalog(&f).await;
    let listed: Vec<&str> = entry["offers"].as_array().unwrap().iter().filter_map(|o| o["offer_hash"].as_str()).collect();
    assert!(listed.contains(&v2_hash.as_str()), "the newer version is on sale: {listed:?}");

    // A buyer who saw the old version cannot buy it once a newer one exists.
    let create = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/plugins/dmarket/orders")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "offer_id": "offer-versioned",
                        "offer_hash": v1_hash,
                        "passphrase": BUYER_PASSPHRASE
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body: Value = serde_json::from_slice(&create.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(body["message"].as_str().unwrap().contains("not on sale now"), "{body}");

    // A free offer's order is approved straight from submitted, without accept or payment.
    let (free, _) = signed_offer_envelope_with(
        "offer-free-approve",
        "plugin:versi",
        &f.seller_endpoint_id,
        json!({ "amount_minor": 0 }),
    );
    assert_eq!(f.post_inbound(free).await.0, StatusCode::OK);
    let create = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/plugins/dmarket/orders")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "offer_id": "offer-free-approve", "passphrase": BUYER_PASSPHRASE }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create.status(), StatusCode::CREATED);
    let order: Value = serde_json::from_slice(&create.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let order_id = order["order_id"].as_str().unwrap().to_string();
    let approved = signed_order_approved_frame(&order_id, "lic-free", "hash-free", &f.seller_endpoint_id);
    assert_eq!(f.manager.dispatch_p2p_frame(&approved).await.unwrap(), 1);
    let status: String = sqlx::query_scalar("SELECT status FROM dmarket_orders WHERE order_id = ? AND role = 'buyer'")
        .bind(&order_id)
        .fetch_one(&f.dmarket_pool)
        .await
        .unwrap();
    assert_eq!(status, "approved", "a free order needs no payment");

    // A genuinely signed product removes the demo rows that shared its product_id.
    sqlx::query(
        "INSERT INTO dmarket_catalog_products \
           (content_hash, schema_version, network_id, product_id, display_name, available_kinds, min_kernel, \
            terms_version, terms_hash, status, catalog_version, published_at, publisher_cert_id, signature, verify_status, created_at, updated_at) \
         VALUES ('seed-demo', 1, ?, 'plugin:versi-2', 'Demo', '[]', '0.0.0', 'v1', 'te', 'active', 1, 1000, 'seed-cert', 'seed-signature-x', 'valid', 'now', 'now')",
    )
    .bind(NETWORK_ID)
    .execute(&f.dmarket_pool)
    .await
    .unwrap();
    f.ingest_valid_product("plugin:versi-2").await;
    let demo: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM dmarket_catalog_products WHERE signature LIKE 'seed-%'")
        .fetch_one(&f.dmarket_pool)
        .await
        .unwrap();
    assert_eq!(demo, 0, "the demo row gives way to the signed product");
}

#[tokio::test]
async fn an_order_is_only_taken_from_the_node_it_names_and_only_its_seller_may_advance_it() {
    let f = setup_dmarket_fixture(true).await;
    f.seed_root_and_certs().await;
    f.ingest_valid_product("dlabsos-core").await;
    let offer_hash = f.ingest_valid_offer("offer-gate", "dlabsos-core").await;

    // A request whose sender is not the reply address it claims is dropped without a row.
    let forged = order_request_frame("ord-forged", &"aa".repeat(32), &"bb".repeat(32));
    assert_eq!(f.manager.dispatch_p2p_frame(&forged).await.unwrap(), 1);
    let forged_row: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM dmarket_orders WHERE order_id = 'ord-forged'")
        .fetch_one(&f.dmarket_pool)
        .await
        .unwrap();
    assert_eq!(forged_row, 0, "a forged reply address is ignored");

    // The buyer's own request is taken.
    let buyer_endpoint = "b1".repeat(32);
    let genuine = order_request_frame("ord-genuine", &buyer_endpoint, &buyer_endpoint);
    assert_eq!(f.manager.dispatch_p2p_frame(&genuine).await.unwrap(), 1);
    let seller_row: String = sqlx::query_scalar("SELECT status FROM dmarket_orders WHERE order_id = 'ord-genuine' AND role = 'seller'")
        .fetch_one(&f.dmarket_pool)
        .await
        .unwrap();
    assert_eq!(seller_row, "submitted");
    assert_eq!(
        f.manager.dispatch_p2p_frame(&genuine).await.unwrap(),
        1,
        "a duplicate is acked but changes nothing"
    );

    // A buyer-side order for the acceptance/approval gate.
    let create = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/plugins/dmarket/orders")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "offer_id": "offer-gate", "passphrase": BUYER_PASSPHRASE }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create.status(), StatusCode::CREATED);
    let order: Value = serde_json::from_slice(&create.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let order_id = order["order_id"].as_str().unwrap().to_string();
    let buyer_status = || {
        let pool = f.dmarket_pool.clone();
        let order_id = order_id.clone();
        async move {
            sqlx::query_scalar::<_, String>("SELECT status FROM dmarket_orders WHERE order_id = ? AND role = 'buyer'")
                .bind(order_id)
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };

    // An acceptance from anyone but the seller is ignored.
    let impostor = signed_order_accepted_frame(&order_id, &offer_hash, &"ee".repeat(32));
    assert_eq!(f.manager.dispatch_p2p_frame(&impostor).await.unwrap(), 1);
    assert_eq!(buyer_status().await, "submitted");

    let accepted = signed_order_accepted_frame(&order_id, &offer_hash, &f.seller_endpoint_id);
    assert_eq!(f.manager.dispatch_p2p_frame(&accepted).await.unwrap(), 1);
    assert_eq!(buyer_status().await, "accepted");

    // A status notice may close an order, never approve it, and only the seller may send it.
    let approve_notice = status_notice_frame(&order_id, "approved", &f.seller_endpoint_id);
    assert_eq!(f.manager.dispatch_p2p_frame(&approve_notice).await.unwrap(), 1);
    assert_eq!(buyer_status().await, "accepted", "approval needs the signed order-approved frame");

    let stranger_close = status_notice_frame(&order_id, "expired", &"ee".repeat(32));
    assert_eq!(f.manager.dispatch_p2p_frame(&stranger_close).await.unwrap(), 1);
    assert_eq!(buyer_status().await, "accepted");

    // An accepted order may only be closed as expired; the seller alone may send it.
    let seller_close = status_notice_frame(&order_id, "expired", &f.seller_endpoint_id);
    assert_eq!(f.manager.dispatch_p2p_frame(&seller_close).await.unwrap(), 1);
    assert_eq!(buyer_status().await, "expired");
}

#[tokio::test]
async fn test_report_payment_uses_only_the_channel_the_offer_lists() {
    let f = setup_dmarket_fixture(true).await;
    f.seed_root_and_certs().await;
    f.ingest_valid_product("plugin:kasir").await;

    let channels = json!([
        { "kind": "bank_transfer", "label": "BCA", "account_name": "PT Kasir", "account_number": "123", "qris_blob_id": null, "note": null },
        { "kind": "qris", "label": "QRIS Toko", "account_name": null, "account_number": null, "qris_blob_id": "ef".repeat(32), "note": null }
    ]);
    let (envelope, offer_hash) = signed_offer_envelope_with(
        "offer-channels-pay",
        "plugin:kasir",
        &f.seller_endpoint_id,
        json!({ "payment_channels": channels }),
    );
    let (status, val) = f.post_inbound(envelope).await;
    assert_eq!(status, StatusCode::OK, "{val}");

    let create = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/plugins/dmarket/orders")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({ "offer_id": "offer-channels-pay", "passphrase": BUYER_PASSPHRASE }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create.status(), StatusCode::CREATED);
    let order: Value = serde_json::from_slice(&create.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let order_id = order["order_id"].as_str().unwrap().to_string();
    assert_eq!(order["request_json"]["offer_hash"], offer_hash);

    assert_eq!(
        f.manager.dispatch_p2p_frame(&signed_order_accepted_frame(&order_id, &offer_hash, &f.seller_endpoint_id)).await.unwrap(),
        1
    );

    let report = |body: Value| {
        let f_app = f.app.clone();
        let uri = format!("/api/plugins/dmarket/orders/{order_id}/report-payment");
        async move {
            f_app
                .oneshot(
                    Request::builder()
                        .method("POST")
                        .uri(uri)
                        .header("content-type", "application/json")
                        .body(Body::from(body.to_string()))
                        .unwrap(),
                )
                .await
                .unwrap()
        }
    };

    // A channel the seller did not sign is refused before the passphrase is even tried.
    let resp = report(json!({
        "transfer_reference": "TRF-1",
        "amount_claimed": 15_000_000,
        "payment_channel": { "kind": "ovo", "label": "OVO" },
        "passphrase": "wrong-horse-battery-staple-wrong"
    }))
    .await;
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let val: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(val["key"], "dmarket::errors.payment_channel");

    // The signed channel goes into the report.
    let resp = report(json!({
        "transfer_reference": "TRF-2",
        "amount_claimed": 15_000_000,
        "payment_channel": { "kind": "bank_transfer", "label": "BCA" },
        "passphrase": BUYER_PASSPHRASE
    }))
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let val: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(val["status"], "payment_reported");
    assert_eq!(val["payment_reported_json"]["payment_channel"]["label"], "BCA");
}

#[tokio::test]
async fn test_orders_index_flags_a_free_offer_and_its_channels() {
    let f = setup_dmarket_fixture(true).await;
    f.seed_root_and_certs().await;
    f.ingest_valid_product("plugin:gratis").await;

    let channels = json!([
        { "kind": "bank_transfer", "label": "BCA", "account_name": null, "account_number": "9", "qris_blob_id": null, "note": null }
    ]);
    let (envelope, _) = signed_offer_envelope_with(
        "offer-free",
        "plugin:gratis",
        &f.seller_endpoint_id,
        json!({ "amount_minor": 0, "payment_channels": channels }),
    );
    assert_eq!(f.post_inbound(envelope).await.0, StatusCode::OK);

    let create = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/plugins/dmarket/orders")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "offer_id": "offer-free", "passphrase": BUYER_PASSPHRASE }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create.status(), StatusCode::CREATED);

    let index = f
        .app
        .clone()
        .oneshot(Request::builder().uri("/api/plugins/dmarket/orders").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let val: Value = serde_json::from_slice(&index.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let order = val["orders"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["request_json"]["offer_hash"].as_str().is_some() && o["status"] == "submitted")
        .expect("free order in the index");
    assert_eq!(order["free"], true);
    assert_eq!(order["offer"]["payment_channels"], channels);
    assert_eq!(order["offer"]["seller_endpoint_id"], f.seller_endpoint_id);
}

#[tokio::test]
async fn test_catalog_inbound_verification_and_feed_forwarding() {
    let f = setup_dmarket_fixture(true).await;
    f.seed_root_and_certs().await;

    // 1. Initial catalog: empty
    let req = Request::builder()
        .uri("/api/plugins/dmarket/catalog")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = f.app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let val: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(val["catalog_settling"], false);
    assert_eq!(val["product_verified"], false);
    assert!(val["products"].as_array().unwrap().is_empty());

    // 2. Inbound with unknown format -> 422
    let (status, val) = f.post_inbound(json!({ "type": "ping" })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(val["key"], "dmarket::errors.inbound_unknown");

    // 3. Inbound unverified product definition (publisher cert has not arrived) -> 200 OK (quarantined)
    let (status, val) = f
        .post_inbound(signed_product_envelope("dlabsos-unverified", "missing-publisher-cert-id", SELLER_SEED))
        .await;
    assert_eq!(status, StatusCode::OK, "unexpected quarantine response: {val}");
    assert_eq!(val["outcome"], "quarantined");

    // Catalog reports settling=true and still omits unverified products.
    let resp = f
        .app
        .clone()
        .oneshot(Request::builder().uri("/api/plugins/dmarket/catalog").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let cat: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(cat["catalog_settling"], true);
    assert_eq!(cat["product_verified"], false);

    // 4. Inbound invalid product (wrong network_id) -> 422
    let invalid_prod = json!({
        "kind": "product-definition",
        "data": {
            "schema_version": 1,
            "network_id": "invalid-network",
            "product_id": "dlabsos-invalid",
            "display_name": "Invalid App",
            "description": "Bad network",
            "available_kinds": ["lifetime"],
            "allowed_terms_days": [30],
            "compatibility": { "min_kernel": "0.0.0", "max_kernel": null },
            "terms_version": "v1",
            "terms_hash": "aabbcc",
            "status": "active",
            "catalog_version": 1,
            "published_at": 1000,
            "publisher_cert_id": "cert-1",
            "signature": "sig-bad"
        }
    });
    let (status, _) = f.post_inbound(invalid_prod).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // 5. Verified signed catalog ingest shows core + premium products cleanly
    f.ingest_valid_product("dlabsos-core").await;
    let core_offer_hash = f.ingest_valid_offer("offer-core-http", "dlabsos-core").await;
    f.ingest_valid_product("plugin:dhalo").await;
    let premium_offer_hash = f.ingest_valid_offer("offer-premium-http", "plugin:dhalo").await;

    let resp = f
        .app
        .clone()
        .oneshot(Request::builder().uri("/api/plugins/dmarket/catalog").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let cat: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(cat["product_verified"], true);
    assert_eq!(cat["product"]["product_id"], "dlabsos-core");
    assert_eq!(cat["offers"].as_array().unwrap().len(), 1);
    assert_eq!(cat["offers"][0]["offer_hash"], core_offer_hash);
    let products = cat["products"].as_array().unwrap();
    assert_eq!(products.len(), 2);
    let dhalo = products
        .iter()
        .find(|p| p["product"]["product_id"] == "plugin:dhalo")
        .expect("premium product in catalog");
    assert_eq!(dhalo["offers"][0]["offer_hash"], premium_offer_hash);

    // 6. U1.4: Feed grant stays separate from mailbox grant, and live P2pInbound subscribes/catches up & retries feeds
    let mailbox_for_feed_app = json!({
        "type": "mailbox",
        "app": "dmarket-catalog",
        "id": "mb-should-not-deliver",
        "payload": "e30=",
        "sender": "peer-a"
    });
    assert_eq!(f.manager.mailbox_owners("dmarket-catalog").await.len(), 0);
    assert_eq!(f.manager.dispatch_p2p_frame(&mailbox_for_feed_app).await.unwrap(), 0);

    let feed_id = Canonical::sha256_hex(b"dlabsos-dmarket-catalog-v1:dlabsos-production-v1");
    let feed_product = signed_product_envelope("dlabsos-feed-forwarded", SELLER_CERT_ID, SELLER_SEED);
    let node = f.p2p_node.as_ref().expect("p2p handle required").clone();
    node.feed_append("dmarket-catalog", &feed_id, feed_product.to_string().as_bytes(), &[])
        .await
        .expect("append product to feed");

    let mut inbound = dlabs_http::plugin_runtime::P2pInbound::new(f.state.clone(), f.manager.clone(), node.clone());
    inbound.drain().await;

    let row: (String, String) =
        sqlx::query_as("SELECT product_id, verify_status FROM dmarket_catalog_products WHERE product_id = 'dlabsos-feed-forwarded'")
            .fetch_one(&f.dmarket_pool)
            .await
            .expect("find caught-up feed product in dmarket db");
    assert_eq!(row.0, "dlabsos-feed-forwarded");
    assert_eq!(row.1, "valid");

    // Failed feed dispatch returns false, queues for retry, and succeeds when recovered on drain().
    let retry_product = signed_product_envelope("dlabsos-feed-retry", SELLER_CERT_ID, SELLER_SEED);
    let retry_frame = json!({
        "type": "feed",
        "app": "dmarket-catalog",
        "feed_id": feed_id,
        "event_id": "feed-retry-001",
        "refs": [],
        "seq": 9,
        "sender": "feed-sender",
        "payload": base64::engine::general_purpose::STANDARD.encode(retry_product.to_string().as_bytes()),
    });
    sqlx::query("ALTER TABLE dmarket_catalog_products RENAME TO dmarket_catalog_products_bak")
        .execute(&f.dmarket_pool)
        .await
        .unwrap();
    assert!(
        !inbound.handle(retry_frame, true).await,
        "failed feed dispatch must not ack and must queue for retry"
    );
    sqlx::query("ALTER TABLE dmarket_catalog_products_bak RENAME TO dmarket_catalog_products")
        .execute(&f.dmarket_pool)
        .await
        .unwrap();
    inbound.drain().await;
    let retried: (String, String) =
        sqlx::query_as("SELECT product_id, verify_status FROM dmarket_catalog_products WHERE product_id = 'dlabsos-feed-retry'")
            .fetch_one(&f.dmarket_pool)
            .await
            .expect("retry feed product must land after drain");
    assert_eq!(retried.0, "dlabsos-feed-retry");
    assert_eq!(retried.1, "valid");

    // Live P2pInbound::run receives live feed_append broadcasts on subscribe_events().
    let inbound_task = tokio::spawn(inbound.run());
    let live_product = signed_product_envelope("dlabsos-feed-live", SELLER_CERT_ID, SELLER_SEED);
    node.feed_append("dmarket-catalog", &feed_id, live_product.to_string().as_bytes(), &[])
        .await
        .expect("append live product to feed");

    let mut delivered = false;
    for _ in 0..40 {
        let found: Option<(String, String)> = sqlx::query_as(
            "SELECT product_id, verify_status FROM dmarket_catalog_products WHERE product_id = 'dlabsos-feed-live'",
        )
        .fetch_optional(&f.dmarket_pool)
        .await
        .unwrap();
        if found.as_ref().is_some_and(|(_, st)| st == "valid") {
            delivered = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    inbound_task.abort();
    assert!(delivered, "live P2pInbound loop must forward verified live feed frames to DMarket");
}

#[tokio::test]
async fn test_mailbox_listener_ignores_other_types_and_apps_and_dedupes_requests() {
    let f = setup_dmarket_fixture(true).await;
    f.seed_root_and_certs().await;
    f.ingest_valid_product("plugin:foo").await;
    let offer_hash = f.ingest_valid_offer("offer-mb-1", "plugin:foo").await;

    // 1. Feed frame sent for mailbox app -> ignored by mailbox dispatch (0 owners)
    let count_feed = f
        .manager
        .dispatch_p2p_frame(&json!({ "type": "feed", "app": "dmarket-order" }))
        .await
        .unwrap();
    assert_eq!(count_feed, 0);

    // 2. Mailbox frame for unrelated app -> 0 owners
    let count_other = f
        .manager
        .dispatch_p2p_frame(&json!({
            "type": "mailbox",
            "app": "unrelated-app",
            "msg_type": "order-request",
            "id": "other-1",
            "payload": "{}"
        }))
        .await
        .unwrap();
    assert_eq!(count_other, 0);

    // 3. Unknown msg_type and corrupt JSON -> handled without error (mailbox acks instead of looping) and creates 0 rows
    assert_eq!(
        f.manager
            .dispatch_p2p_frame(&json!({
                "type": "mailbox",
                "app": "dmarket-order",
                "msg_type": "unknown-msg-type",
                "id": "mb-unk",
                "payload": json!({ "order_id": "ord-ignored" }).to_string()
            }))
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        f.manager
            .dispatch_p2p_frame(&json!({
                "type": "mailbox",
                "app": "dmarket-order",
                "msg_type": "order-request",
                "id": "mb-bad-json",
                "payload": "not valid json {{{"
            }))
            .await
            .unwrap(),
        1
    );
    let count_before: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM dmarket_orders")
        .fetch_one(&f.dmarket_pool)
        .await
        .unwrap();
    assert_eq!(count_before, 0);

    // 4. Duplicate order-request frames create only 1 seller row with derived seller_cert_id
    let req_payload = json!({
        "schema_version": SCHEMA_VERSION,
        "network_id": NETWORK_ID,
        "order_id": "ord-seller-dedupe",
        "offer_hash": offer_hash,
        "seller_endpoint_id": f.seller_endpoint_id,
        "seller_cert_id": "attacker-spoofed-cert",
        "buyer_pubkey": "11".repeat(32),
        "requested_product_id": "plugin:foo",
        "requested_kind": "lifetime",
        "requested_term_days": null,
        "terms_hash": "bb".repeat(32),
        "buyer_reply_address": {
            "endpoint_id": "buyer-endpoint",
            "encryption_pubkey": "cc".repeat(32),
            "valid_until": 5000
        },
        "buyer_note": null,
        "created_at": 1000,
        "nonce": "nonce-1",
        "signature": "deadbeef"
    });
    let frame = json!({
        "type": "mailbox",
        "app": "dmarket-order",
        "msg_type": "order-request",
        "id": "ord-seller-dedupe:req",
        "payload": req_payload.to_string(),
    });
    assert_eq!(f.manager.dispatch_p2p_frame(&frame).await.unwrap(), 1);
    assert_eq!(f.manager.dispatch_p2p_frame(&frame).await.unwrap(), 1);

    let seller_rows: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT status, seller_cert_id FROM dmarket_orders WHERE order_id = 'ord-seller-dedupe' AND role = 'seller'")
            .fetch_all(&f.dmarket_pool)
            .await
            .unwrap();
    assert_eq!(seller_rows.len(), 1);
    assert_eq!(seller_rows[0].0, "submitted");
    assert_eq!(seller_rows[0].1.as_deref(), Some(SELLER_CERT_ID));
}

#[tokio::test]
async fn an_unowned_mailbox_frame_is_not_acked_until_a_package_owns_it() {
    let f = setup_dmarket_fixture(true).await;
    let node = f.p2p_node.as_ref().expect("p2p handle required").clone();
    let mut inbound = dlabs_http::plugin_runtime::P2pInbound::new(f.state.clone(), f.manager.clone(), node);

    // Nobody receives `dproject` here: the frame stays for whoever loads later instead of being acked away.
    let ownerless = json!({
        "type": "mailbox",
        "app": "dproject",
        "id": "mb-ownerless",
        "msg_type": "task_due",
        "payload": "{}",
        "sender": "peer-a"
    });
    assert!(!inbound.handle(ownerless.clone(), true).await);
    assert!(!inbound.handle(ownerless, true).await, "still unowned, still unacked");

    // The loaded package's app is dispatched and acked.
    let owned = json!({
        "type": "mailbox",
        "app": "dmarket-order",
        "id": "mb-owned",
        "msg_type": "unknown-msg-type",
        "payload": "{}",
        "sender": "peer-a"
    });
    assert!(inbound.handle(owned, true).await);

    // Once the owner is unloaded its frames are ownerless again, so they wait for the next load.
    f.manager.unload_package("dmarket").await;
    let after_unload = json!({
        "type": "mailbox",
        "app": "dmarket-order",
        "id": "mb-after-unload",
        "msg_type": "unknown-msg-type",
        "payload": "{}",
        "sender": "peer-a"
    });
    assert!(!inbound.handle(after_unload, true).await);
}

#[tokio::test]
async fn a_package_load_wakes_the_inbox_drain_instead_of_waiting_for_the_ticker() {
    let f = setup_dmarket_fixture(true).await;
    let node = f.p2p_node.as_ref().expect("p2p handle required").clone();
    let endpoint = node.endpoint_id().to_string();

    // The owner goes away, so the next frame has nobody to deliver to.
    f.manager.unload_package("dmarket").await;
    let mut inbound = dlabs_http::plugin_runtime::P2pInbound::new(f.state.clone(), f.manager.clone(), node.clone());
    let runner = tokio::spawn(inbound.run());

    node.mailbox_send(&endpoint, "dmarket-order", "unknown-msg-type", "mb-refresh", "{}")
        .await
        .expect("send to own inbox");
    let mut queued = 0;
    for _ in 0..80 {
        queued = node.mailbox_inbox_list("dmarket-order", 10).len();
        if queued > 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    assert_eq!(queued, 1, "the frame lands in the inbox");
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    assert_eq!(
        node.mailbox_inbox_list("dmarket-order", 10).len(),
        1,
        "an ownerless frame is not acked"
    );

    // Load the owner back and wake the loop: the frame is delivered now, not on the 60 s tick.
    let manifest: Value = serde_json::from_str(include_str!("../../../plugins/DMarket/manifest.json")).unwrap();
    let perms = PackagePermissions::from_manifest_value(&manifest).unwrap();
    f.manager
        .load_package_with_options(
            "dmarket",
            "0.1.0",
            DMARKET_WASM,
            Some(PackageLimits::default()),
            Some(perms),
            None,
        )
        .await
        .expect("reload dmarket backend");
    f.state.package_refresh.notify_one();

    let mut drained = false;
    for _ in 0..80 {
        if node.mailbox_inbox_list("dmarket-order", 10).is_empty() {
            drained = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    runner.abort();
    assert!(drained, "the refresh notification must drain the newly owned frame");
}

#[tokio::test]
async fn test_storefront_blob_routes_and_buyer_key() {
    let f = setup_dmarket_fixture(true).await;
    let node = f.p2p_node.clone().expect("p2p handle");
    let get = |uri: String| {
        let app = f.app.clone();
        async move {
            let resp = app
                .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
                .await
                .unwrap();
            let status = resp.status();
            let headers = resp.headers().clone();
            let bytes = resp.into_body().collect().await.unwrap().to_bytes();
            (status, headers, bytes)
        }
    };

    // A stored image is served sandboxed with a long private cache; a non-image blob is refused.
    let png = node.blob_put_local("image/png", b"\x89PNG\r\n\x1a\n fake").expect("put image");
    let (status, headers, bytes) = get(format!("http://x/api/plugins/dmarket/assets/{png}")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers.get("content-type").unwrap(), "image/png");
    assert_eq!(headers.get("cache-control").unwrap(), "private, max-age=86400");
    assert_eq!(
        headers.get("content-security-policy").unwrap(),
        "default-src 'none'; style-src 'unsafe-inline'; sandbox"
    );
    assert_eq!(headers.get("x-content-type-options").unwrap(), "nosniff");
    assert_eq!(bytes.as_ref(), b"\x89PNG\r\n\x1a\n fake");

    let pdf = node.blob_put_local("application/pdf", b"%PDF-1.7").expect("put pdf");
    let (status, _, _) = get(format!("http://x/api/plugins/dmarket/assets/{pdf}")).await;
    assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE, "images only");

    // Unknown blob with no peer: 404; with a peer: 404 + Retry-After while it is queued.
    let missing = "ab".repeat(32);
    let (status, _, _) = get(format!("http://x/api/plugins/dmarket/assets/{missing}")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, headers, _) = get(format!("http://x/api/plugins/dmarket/assets/{missing}?peer={}", "cd".repeat(32))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(headers.get("retry-after").unwrap(), "10");

    // Traversal and non-image names never reach the filesystem.
    for bad in ["..%2Fsecret.png", "notes.txt", "UPPER.png"] {
        let (status, _, _) = get(format!("http://x/api/plugins/dmarket/assets/{bad}")).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{bad}");
    }

    // A package's own image: the guest answers 302 to the kernel route, and a blob of the same name wins.
    let images = f.state.workspace_root.join("plugins/DMarket/public/images");
    std::fs::create_dir_all(&images).unwrap();
    std::fs::write(images.join("logo.png"), b"logo-bytes").unwrap();
    let (status, headers, _) = get("http://x/api/plugins/dmarket/plugins/dmarket/assets/logo.png".into()).await;
    assert_eq!(status, StatusCode::FOUND);
    assert_eq!(headers.get("location").unwrap(), "/api/plugins/dmarket/public/images/logo.png");
    let (status, _, bytes) = get("http://x/api/plugins/dmarket/public/images/logo.png".into()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bytes.as_ref(), b"logo-bytes");

    let (status, _, _) = get(format!(
        "http://x/api/plugins/dmarket/plugins/dmarket/assets/logo.png?blob_id={png}"
    ))
    .await;
    assert_eq!(status, StatusCode::OK, "a stored blob of the same name is served directly");
    // An unknown package still redirects: the kernel route is the only place that can answer 404.
    let (status, headers, _) = get("http://x/api/plugins/dmarket/plugins/no-such/assets/logo.png".into()).await;
    assert_eq!(status, StatusCode::FOUND);
    assert_eq!(headers.get("location").unwrap(), "/api/plugins/no-such/public/images/logo.png");

    // The buyer key already exists in the fixture (seed_root_and_certs creates it), so create answers 409.
    let (status, _, body) = get("http://x/api/plugins/dmarket/buyer-key".into()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap()["exists"], true);
    let resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/plugins/dmarket/buyer-key")
                .header("x-dlabsos-request", "true")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "passphrase": "correct horse battery staple" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CONFLICT);

    // On a node without a key the dialog creates one exactly once; the second attempt is a 409.
    // The fixture keeps its storage under the temp workspace; the buyer envelope sits next to the core DB.
    let envelope = KeyVaultPaths::envelope(&f.state.config.storage_dir(), "buyer");
    std::fs::remove_file(&envelope).unwrap();
    let resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/plugins/dmarket/buyer-key")
                .header("x-dlabsos-request", "true")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "passphrase": "correct horse battery staple" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED, "a node without a key creates one");
    let (status, _, body) = get("http://x/api/plugins/dmarket/buyer-key".into()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap()["exists"], true);
    let too_short = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/plugins/dmarket/buyer-key")
                .header("x-dlabsos-request", "true")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "passphrase": "short" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(too_short.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn test_payment_proof_upload_lands_pinned_in_the_blob_store() {
    let f = setup_dmarket_fixture(true).await;
    f.seed_root_and_certs().await;
    let order_id = "ord-proof-1";
    sqlx::query(
        "INSERT INTO dmarket_orders (order_id, role, vertical, status, request_json, created_at, updated_at) \
         VALUES (?, 'buyer', 'license', 'accepted', '{}', 'now', 'now')",
    )
    .bind(order_id)
    .execute(&f.dmarket_pool)
    .await
    .unwrap();

    let boundary = "----dlabsos-test-boundary";
    let body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"proof\"; filename=\"proof.png\"\r\nContent-Type: image/png\r\n\r\nPNG-fake-bytes\r\n--{boundary}--\r\n"
    );
    let resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/plugins/dmarket/orders/{order_id}/payment-proof"))
                .header("x-dlabsos-request", "true")
                .header("content-type", format!("multipart/form-data; boundary={boundary}"))
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let val: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let blob_id = val["proof_blob_id"].as_str().expect("proof id").to_string();
    let node = f.p2p_node.clone().unwrap();
    assert!(node.blob_has(&blob_id), "proof bytes are stored");
    assert!(node.blob_pins().contains(&blob_id), "and pinned");

    // A non-image part is refused before anything is stored.
    let body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"proof\"; filename=\"proof.pdf\"\r\nContent-Type: application/pdf\r\n\r\n%PDF\r\n--{boundary}--\r\n"
    );
    let resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/plugins/dmarket/orders/{order_id}/payment-proof"))
                .header("x-dlabsos-request", "true")
                .header("content-type", format!("multipart/form-data; boundary={boundary}"))
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // Unknown order: 404 before touching the blob store.
    let resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/plugins/dmarket/orders/no-such-order/payment-proof")
                .header("x-dlabsos-request", "true")
                .header("content-type", format!("multipart/form-data; boundary={boundary}"))
                .body(Body::from(format!("--{boundary}--\r\n")))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_valid_offer_queues_its_qris_image_from_the_seller() {
    let f = setup_dmarket_fixture(true).await;
    f.seed_root_and_certs().await;
    f.ingest_valid_product("plugin:qris-shop").await;

    // No QRIS image referenced: nothing to pull.
    f.ingest_valid_offer("offer-no-qris", "plugin:qris-shop").await;
    let jobs: Vec<String> = sqlx::query_scalar("SELECT job_type FROM core_jobs")
        .fetch_all(&f.core_pool)
        .await
        .unwrap();
    assert!(!jobs.iter().any(|j| j == "dmarket.pull-blob"), "{jobs:?}");

    // A QRIS channel names its blob: the buyer node asks the seller for it once.
    let qris = "cd".repeat(32);
    let (envelope, _) = signed_offer_envelope_with(
        "offer-qris",
        "plugin:qris-shop",
        &f.seller_endpoint_id,
        json!({ "payment_channels": [{
            "kind": "qris", "label": "QRIS", "account_name": null, "account_number": null,
            "qris_blob_id": qris, "note": null
        }] }),
    );
    let (status, val) = f.post_inbound(envelope).await;
    assert_eq!(status, StatusCode::OK, "{val}");
    assert_eq!(val["outcome"], "valid");

    let payloads: Vec<String> = sqlx::query_scalar("SELECT payload FROM core_jobs WHERE job_type = 'dmarket.pull-blob'")
        .fetch_all(&f.core_pool)
        .await
        .unwrap();
    assert_eq!(payloads.len(), 1, "one pull for the QRIS image");
    let payload: Value = serde_json::from_str(&payloads[0]).unwrap();
    assert_eq!(payload["blob_id"], qris);
    assert_eq!(payload["peer"], f.seller_endpoint_id);
}

#[tokio::test]
async fn test_catalog_exposes_the_signed_payment_channels() {
    let f = setup_dmarket_fixture(true).await;
    f.seed_root_and_certs().await;

    let qris = "cc".repeat(32);
    let channels = json!([
        { "kind": "qris", "label": "QRIS Utama", "account_name": null, "account_number": null, "qris_blob_id": qris, "note": null },
        { "kind": "bank_transfer", "label": "BCA", "account_name": "PT DLabs", "account_number": "1234567890", "qris_blob_id": null, "note": "a.n. PT DLabs" }
    ]);
    let assets = json!([
        { "role": "icon", "blob_id": "ef".repeat(32), "mime": "image/png" },
        { "role": "banner", "blob_id": "12".repeat(32), "mime": "image/webp" }
    ]);

    let (status, val) = f
        .post_inbound(signed_product_envelope_with(
            "plugin:storefront",
            SELLER_CERT_ID,
            SELLER_SEED,
            json!({ "category": "developer-tools", "tagline": "Ringkas dan cepat", "assets": assets }),
        ))
        .await;
    assert_eq!(status, StatusCode::OK, "product ingest: {val}");
    assert_eq!(val["outcome"], "valid");

    let (envelope, offer_hash) = signed_offer_envelope_with(
        "offer-channels",
        "plugin:storefront",
        &f.seller_endpoint_id,
        json!({ "original_amount_minor": 20_000_000, "payment_channels": channels }),
    );
    let (status, val) = f.post_inbound(envelope).await;
    assert_eq!(status, StatusCode::OK, "offer ingest: {val}");
    assert_eq!(val["outcome"], "valid");

    // The storefront fields survived the database round trip, which is what the buyer UI reads.
    let resp = f
        .app
        .clone()
        .oneshot(Request::builder().uri("/api/plugins/dmarket/catalog").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let cat: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let product = cat["products"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["product"]["product_id"] == "plugin:storefront")
        .expect("storefront product in catalog");
    assert_eq!(product["product"]["category"], "developer-tools");
    assert_eq!(product["product"]["tagline"], "Ringkas dan cepat");
    assert_eq!(product["product"]["assets"], assets);

    let offer = product["offers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["offer_hash"] == offer_hash)
        .expect("storefront offer in catalog");
    assert_eq!(offer["payment_channels"], channels);
    assert_eq!(offer["original_amount_minor"], 20_000_000);

    // A signer that skipped normalization is rejected instead of repaired.
    let (envelope, _) = signed_offer_envelope_with(
        "offer-channels-raw",
        "plugin:storefront",
        &f.seller_endpoint_id,
        json!({ "payment_channels": [{ "kind": "bank_transfer", "label": "BRI", "account_number": "9" }] }),
    );
    let (status, val) = f.post_inbound(envelope).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{val}");
}

#[tokio::test]
async fn test_licenses_and_packages_routes() {
    let f = setup_dmarket_fixture(true).await;

    // 1. Initial licenses overview before any governance/license ingest: stale=true, gate_readiness armed=false, recovery surface not blocked
    let resp = f
        .app
        .clone()
        .oneshot(Request::builder().uri("/api/plugins/dmarket/licenses").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let init_lic: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(init_lic["freshness"]["stale"], true);
    assert_eq!(init_lic["gate_readiness"]["armed"], false);
    assert!(init_lic["gate_readiness"]["would_block"].get("plugins").is_some());
    assert!(init_lic["gate_readiness"]["would_block"].get("widgets").is_some());
    assert!(
        !init_lic["gate_readiness"]["would_block"]["slugs"]
            .as_array()
            .unwrap()
            .contains(&json!("dmarket")),
        "dmarket recovery surface must not block itself"
    );

    f.seed_root_and_certs().await;

    // 2. Import real signed LicenseBundles (active core, active then revoked core, active plugin:verified-app) via dmarket-license mailbox
    let p_core_active = LicensePayload {
        network_id: NETWORK_ID.into(),
        payload_type: "issue".into(),
        commitment_salt: "aa".repeat(32),
        license_id: "lic-core-active".into(),
        product_id: "dlabsos-core".into(),
        kind: "lifetime".into(),
        node_pubkey: Some("nodeA".into()),
        issued_at: 2000,
        effective_expiry: None,
        terms_hash: "cc".repeat(32),
        replaces_commitment: None,
        order_ref_hash: None,
        reason_code: None,
        schema_version: SCHEMA_VERSION,
    };
    let e_core_active = build_issuer_event(1, None, "issue", 1, &p_core_active, None);

    let p_rev_issue = LicensePayload {
        network_id: NETWORK_ID.into(),
        payload_type: "issue".into(),
        commitment_salt: "bb".repeat(32),
        license_id: "lic-core-revoked".into(),
        product_id: "dlabsos-core".into(),
        kind: "lifetime".into(),
        node_pubkey: Some("nodeB".into()),
        issued_at: 2001,
        effective_expiry: None,
        terms_hash: "cc".repeat(32),
        replaces_commitment: None,
        order_ref_hash: None,
        reason_code: None,
        schema_version: SCHEMA_VERSION,
    };
    let e_rev_issue = build_issuer_event(2, Some(e_core_active.event_hash().unwrap()), "issue", 2, &p_rev_issue, None);
    let c_rev_issue = p_rev_issue.commitment().unwrap();

    let p_rev_revoke = LicensePayload {
        network_id: NETWORK_ID.into(),
        payload_type: "revoke".into(),
        commitment_salt: "bc".repeat(32),
        license_id: "lic-core-revoked".into(),
        product_id: "dlabsos-core".into(),
        kind: "lifetime".into(),
        node_pubkey: Some("nodeB".into()),
        issued_at: 2002,
        effective_expiry: None,
        terms_hash: "cc".repeat(32),
        replaces_commitment: Some(c_rev_issue.clone()),
        order_ref_hash: None,
        reason_code: Some("refunded".into()),
        schema_version: SCHEMA_VERSION,
    };
    let e_rev_revoke = build_issuer_event(
        3,
        Some(e_rev_issue.event_hash().unwrap()),
        "revoke",
        2,
        &p_rev_revoke,
        Some(c_rev_issue),
    );

    let p_plugin = LicensePayload {
        network_id: NETWORK_ID.into(),
        payload_type: "issue".into(),
        commitment_salt: "dd".repeat(32),
        license_id: "lic-plugin-1".into(),
        product_id: "plugin:verified-app".into(),
        kind: "lifetime".into(),
        node_pubkey: Some("nodeA".into()),
        issued_at: 2003,
        effective_expiry: None,
        terms_hash: "cc".repeat(32),
        replaces_commitment: None,
        order_ref_hash: None,
        reason_code: None,
        schema_version: SCHEMA_VERSION,
    };
    let e_plugin = build_issuer_event(4, Some(e_rev_revoke.event_hash().unwrap()), "issue", 3, &p_plugin, None);

    let deliver_bundle = |id: &str, bundle: LicenseBundle| {
        let frame = json!({
            "type": "mailbox",
            "app": "dmarket-license",
            "msg_type": "license-bundle",
            "id": id,
            "payload": serde_json::to_string(&bundle).unwrap(),
        });
        let manager = f.manager.clone();
        async move {
            assert_eq!(manager.dispatch_p2p_frame(&frame).await.unwrap(), 1);
        }
    };
    deliver_bundle(
        "bnd-1",
        LicenseBundle {
            event: e_core_active.clone(),
            payload: p_core_active,
            issuer_cert_chain: vec![],
            authorization_objects: vec![],
            relevant_governance_events: vec![],
            prior_events: vec![],
        },
    )
    .await;
    deliver_bundle(
        "bnd-2",
        LicenseBundle {
            event: e_rev_issue.clone(),
            payload: p_rev_issue,
            issuer_cert_chain: vec![],
            authorization_objects: vec![],
            relevant_governance_events: vec![],
            prior_events: vec![],
        },
    )
    .await;
    deliver_bundle(
        "bnd-3",
        LicenseBundle {
            event: e_rev_revoke.clone(),
            payload: p_rev_revoke,
            issuer_cert_chain: vec![],
            authorization_objects: vec![],
            relevant_governance_events: vec![],
            prior_events: vec![],
        },
    )
    .await;
    deliver_bundle(
        "bnd-4",
        LicenseBundle {
            event: e_plugin,
            payload: p_plugin,
            issuer_cert_chain: vec![],
            authorization_objects: vec![],
            relevant_governance_events: vec![],
            prior_events: vec![],
        },
    )
    .await;

    // 3. License Center keeps both active and revoked entries with reason_code, plus freshness + gate_readiness
    let resp = f
        .app
        .clone()
        .oneshot(Request::builder().uri("/api/plugins/dmarket/licenses").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let lic_body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let licenses = lic_body["licenses"].as_array().unwrap();
    assert_eq!(licenses.len(), 3);
    let revoked_entry = licenses
        .iter()
        .find(|l| l["license_id"] == "lic-core-revoked")
        .expect("revoked license stays visible in License Center");
    assert_eq!(revoked_entry["state"], "revoked");
    assert_eq!(revoked_entry["reason_code"], "refunded");
    assert_eq!(lic_body["freshness"]["stale"], false);

    // 4. Unknown release routes return 404 (not 500)
    for (method, path) in [
        ("GET", "/api/plugins/dmarket/packages/tak-ada"),
        ("POST", "/api/plugins/dmarket/packages/tak-ada/fetch"),
        ("POST", "/api/plugins/dmarket/packages/tak-ada/install"),
    ] {
        let resp = f
            .app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(path)
                    .method(method)
                    .header("host", "localhost")
                    .header("sec-fetch-site", "same-origin")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::NOT_FOUND, "{method} {path} should 404");
    }

    // 5. Publish verified signed product + signed package release (verified-app) & withdrawn release through /inbound
    f.ingest_valid_product("plugin:verified-app").await;
    f.ingest_valid_product("plugin:withdrawn-app").await;

    let (verified_zip, verified_hash, verified_manifest_hash) =
        build_package_zip("verified-app", "Verified App", Some("plugin:verified-app"));
    let (status, val) = f
        .post_inbound(signed_release_envelope(
            "rel-verified",
            "plugin:verified-app",
            "1.0.0",
            &verified_hash,
            verified_zip.len(),
            &verified_manifest_hash,
            1000,
        ))
        .await;
    assert_eq!(status, StatusCode::OK, "verified release ingest failed: {val}");
    assert_eq!(val["outcome"], "valid");

    let (withdrawn_zip, withdrawn_hash, withdrawn_manifest_hash) =
        build_package_zip("withdrawn-app", "Withdrawn App", Some("plugin:withdrawn-app"));
    let (status, val) = f
        .post_inbound(signed_release_envelope(
            "rel-withdrawn",
            "plugin:withdrawn-app",
            "0.9.0",
            &withdrawn_hash,
            withdrawn_zip.len(),
            &withdrawn_manifest_hash,
            900,
        ))
        .await;
    assert_eq!(status, StatusCode::OK, "withdrawn release ingest failed: {val}");
    assert_eq!(val["outcome"], "valid");

    let (status, val) = f
        .post_inbound(signed_withdrawal_envelope("wd-1", "rel-withdrawn", "security", 1100))
        .await;
    assert_eq!(status, StatusCode::OK, "withdrawal ingest failed: {val}");
    assert_eq!(val["outcome"], "valid");

    // 6. Packages list starts from active entitlements and reports byte_ready=false before bytes arrive
    let resp = f
        .app
        .clone()
        .oneshot(Request::builder().uri("/api/plugins/dmarket/packages").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let pkgs_body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let pkgs = pkgs_body["packages"].as_array().unwrap();
    let app_pkg = pkgs
        .iter()
        .find(|p| p["product_id"] == "plugin:verified-app")
        .expect("active licensed plugin listed");
    assert_eq!(app_pkg["byte_ready"], false);
    assert_eq!(app_pkg["release"]["release_id"], "rel-verified");

    // 7. Install with missing bytes -> 409
    let resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/plugins/dmarket/packages/rel-verified/install")
                .method("POST")
                .header("host", "localhost")
                .header("sec-fetch-site", "same-origin")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    let body_err: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body_err["key"], "dmarket::errors.bytes_missing");

    // 8. Place both verified and withdrawn bytes in P2P incoming store
    let incoming_dir = f._temp.path().join("p2p/incoming");
    std::fs::create_dir_all(&incoming_dir).unwrap();
    std::fs::write(incoming_dir.join(&withdrawn_hash), &withdrawn_zip).unwrap();
    std::fs::write(incoming_dir.join(&verified_hash), &verified_zip).unwrap();

    // Withdrawn release is rejected 422 even with valid bytes present
    let resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/plugins/dmarket/packages/rel-withdrawn/install")
                .method("POST")
                .header("host", "localhost")
                .header("sec-fetch-site", "same-origin")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body_wd: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body_wd["key"], "dmarket::errors.release_withdrawn");

    // 9. Verified package show + install succeeds cleanly
    let resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/plugins/dmarket/packages/rel-verified")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let show_val: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(show_val["verified"], true);
    assert_eq!(show_val["installable"], true);

    let resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/plugins/dmarket/packages/rel-verified/install")
                .method("POST")
                .header("host", "localhost")
                .header("sec-fetch-site", "same-origin")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let installed: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(installed["ok"], true);
    assert_eq!(installed["type"], "plugin");
    assert_eq!(installed["slug"], "verified-app");

    // 10. Rebuild packages cache endpoint
    let resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/plugins/dmarket/packages/rebuild")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let val: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(val["state"], "idle");
}

#[tokio::test]
async fn test_blob_pin_sync_preserves_dmarket_artifacts_and_refuses_prune_on_source_error() {
    let f = setup_dmarket_fixture(true).await;
    f.seed_root_and_certs().await;
    f.ingest_valid_product("dlabsos-core").await;
    let offer_hash = f.ingest_valid_offer("offer-pin-1", "dlabsos-core").await;

    let p2p = f.p2p_node.as_ref().unwrap();
    let incoming_dir = f._temp.path().join("p2p/incoming");
    std::fs::create_dir_all(&incoming_dir).unwrap();

    let (valid_zip, rel_hash, rel_manifest_hash) = build_package_zip("pin-valid", "Pin Valid", Some("dlabsos-core"));
    let (wd_zip, withdrawn_hash, wd_manifest_hash) = build_package_zip("pin-wd", "Pin Withdrawn", Some("dlabsos-core"));
    let proof_hash = "33".repeat(32);
    let orphan_hash = "44".repeat(32);

    std::fs::write(incoming_dir.join(&rel_hash), &valid_zip).unwrap();
    std::fs::write(incoming_dir.join(&withdrawn_hash), &wd_zip).unwrap();
    std::fs::write(incoming_dir.join(&proof_hash), b"proof-blob").unwrap();
    std::fs::write(incoming_dir.join(&orphan_hash), b"orphan-blob").unwrap();
    for hash in [&rel_hash, &withdrawn_hash, &proof_hash, &orphan_hash] {
        assert!(p2p.blob_pin(hash, true).unwrap());
    }

    // Signed active release + withdrawn release ingested via /inbound
    let (status, _) = f
        .post_inbound(signed_release_envelope(
            "rel-valid",
            "dlabsos-core",
            "1.0.0",
            &rel_hash,
            valid_zip.len(),
            &rel_manifest_hash,
            1000,
        ))
        .await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = f
        .post_inbound(signed_release_envelope(
            "rel-withdrawn",
            "dlabsos-core",
            "0.9.0",
            &withdrawn_hash,
            wd_zip.len(),
            &wd_manifest_hash,
            900,
        ))
        .await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = f
        .post_inbound(signed_withdrawal_envelope("wd-pin-1", "rel-withdrawn", "recalled", 1100))
        .await;
    assert_eq!(status, StatusCode::OK);

    // Order with payment-proof blob created through real order + order-accepted + report-payment flow
    let resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/plugins/dmarket/orders")
                .method("POST")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({ "offer_id": "offer-pin-1", "passphrase": BUYER_PASSPHRASE }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let ord_val: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let order_id = ord_val["order_id"].as_str().unwrap().to_string();

    let acc_frame = signed_order_accepted_frame(&order_id, &offer_hash, &f.seller_endpoint_id);
    assert_eq!(f.manager.dispatch_p2p_frame(&acc_frame).await.unwrap(), 1);

    let resp = f
        .app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/plugins/dmarket/orders/{order_id}/report-payment"))
                .method("POST")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "transfer_reference": "TRF-PIN-1",
                        "amount_claimed": 15_000_000,
                        "proof_blob_id": proof_hash,
                        "passphrase": BUYER_PASSPHRASE
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // Register DMarket manifest on disk as declared pinned-blobs provider.
    let dmarket_dir = f._temp.path().join("plugins/DMarket");
    std::fs::create_dir_all(&dmarket_dir).unwrap();
    std::fs::write(dmarket_dir.join("manifest.json"), include_str!("../../../plugins/DMarket/manifest.json")).unwrap();

    // 1. Sync with prune=true keeps active release + payment proof pinned, and prunes withdrawn + orphan.
    let sync_req = |prune: bool| {
        Request::builder()
            .uri("/api/p2p/blobs/pins/sync")
            .method("POST")
            .header("host", "localhost")
            .header("sec-fetch-site", "same-origin")
            .header("content-type", "application/json")
            .body(Body::from(json!({ "prune": prune }).to_string()))
            .unwrap()
    };

    let resp = f.app.clone().oneshot(sync_req(true)).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let report: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(report["required"], 2);
    assert_eq!(report["pruned"], 2);
    assert_eq!(report["warnings"], json!([]));
    let pins = p2p.blob_pins();
    assert!(pins.contains(&rel_hash));
    assert!(pins.contains(&proof_hash));
    assert!(!pins.contains(&withdrawn_hash));
    assert!(!pins.contains(&orphan_hash));

    // 2. Declare another pinned-blobs provider on disk that is not loaded (erroring source): prune must refuse.
    assert!(p2p.blob_pin(&orphan_hash, true).unwrap());
    let dchat_dir = f._temp.path().join("plugins/DChat");
    std::fs::create_dir_all(&dchat_dir).unwrap();
    std::fs::write(dchat_dir.join("manifest.json"), include_str!("../../../plugins/DChat/manifest.json")).unwrap();

    let resp2 = f.app.clone().oneshot(sync_req(true)).await.unwrap();
    assert_eq!(resp2.status(), StatusCode::OK);
    let report2: Value = serde_json::from_slice(&resp2.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(report2["pruned"], 0, "prune must be refused when a pin source fails");
    assert!(!report2["warnings"].as_array().unwrap().is_empty());
    assert!(p2p.blob_pins().contains(&orphan_hash), "existing pins stay intact on source failure");
}
