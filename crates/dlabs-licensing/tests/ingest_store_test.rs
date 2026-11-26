#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Port of `tests/Feature/Licensing/LicenseIngestPipelineTest.php` (gate G2) and `RootPolicySeedCommandTest.php` store rules.

use std::collections::HashMap;

use dlabs_db::TestDatabase;
use dlabs_licensing::canonical::Canonical;
use dlabs_licensing::domain_separation::NETWORK_ID;
use dlabs_licensing::store::license_ingest::reprocess_quarantine;
use dlabs_licensing::{
    AuthorityEvent, AuthorityIngestPipeline, CertStore, EntitlementCacheUpdater, IngestOutcome, IssuerEvent,
    IssuerEventFields, LicenseBundle, LicenseBundleImporter, LicenseIngestPipeline, LicensePayload, LicenseStore,
    OperationalSignerCert, QuotaTopup, ReleaseSignerCert, ResellerCert, RootKey, RootPolicyConfig, RootPolicyStore,
    SignatureEntry, SignedStruct, StoredCert,
};
use serde_json::{Value, json};
use sqlx::SqlitePool;

const ROOT_SEEDS: [u32; 3] = [1, 2, 3];

fn seed_hex(n: u32) -> String {
    format!("{n:064x}")
}

fn pubkey(n: u32) -> String {
    Canonical::keypair_from_seed(&seed_hex(n)).unwrap().0
}

fn root_config(epoch: u32, seeds: &[u32]) -> RootPolicyConfig {
    RootPolicyConfig {
        epoch,
        threshold: 2,
        valid_from: 1000,
        valid_until: None,
        root_keys: seeds.iter().map(|n| RootKey { key_id: format!("r{n}"), pubkey: pubkey(*n) }).collect(),
    }
}

fn root_sign(seeds: &[u32], bytes: &[u8]) -> Vec<SignatureEntry> {
    seeds
        .iter()
        .map(|n| SignatureEntry { key_id: format!("r{n}"), signature: Canonical::sign(bytes, &seed_hex(*n)).unwrap() })
        .collect()
}

fn reseller_cert(cert_id: &str, holder: u32, base_quota: i64, epoch: u32, seeds: &[u32]) -> ResellerCert {
    let mut cert = ResellerCert {
        network_id: NETWORK_ID.into(),
        cert_id: cert_id.into(),
        reseller_pubkey: pubkey(holder),
        display_name_hash: None,
        product_scope: vec!["*".into()],
        allowed_kinds: vec!["lifetime".into(), "subscription".into()],
        max_subscription_days: Some(365),
        base_quota,
        reseller_agreement_hash: "ab".repeat(32),
        not_before: 1000,
        not_after: 999_999_999,
        root_epoch: epoch,
        root_signatures: vec![],
        schema_version: 1,
    };
    cert.root_signatures = root_sign(seeds, &cert.signing_bytes().unwrap());
    cert
}

fn operational_cert(cert_id: &str, holder: u32, capabilities: &[&str], epoch: u32, seeds: &[u32]) -> OperationalSignerCert {
    let mut cert = OperationalSignerCert {
        network_id: NETWORK_ID.into(),
        cert_id: cert_id.into(),
        holder_pubkey: pubkey(holder),
        capabilities: capabilities.iter().map(|c| c.to_string()).collect(),
        product_scope: vec!["*".into()],
        quota: None,
        not_before: 1000,
        not_after: 999_999_999,
        root_epoch: epoch,
        root_signatures: vec![],
        schema_version: 1,
    };
    cert.root_signatures = root_sign(seeds, &cert.signing_bytes().unwrap());
    cert
}

fn release_signer_cert(cert_id: &str, holder: u32) -> ReleaseSignerCert {
    let mut cert = ReleaseSignerCert {
        network_id: NETWORK_ID.into(),
        cert_id: cert_id.into(),
        holder_pubkey: pubkey(holder),
        product_scope: vec!["*".into()],
        not_before: 1000,
        not_after: 999_999_999,
        root_epoch: 1,
        root_signatures: vec![],
        schema_version: 1,
    };
    cert.root_signatures = root_sign(&ROOT_SEEDS, &cert.signing_bytes().unwrap());
    cert
}

fn root_event(event_id: &str, action: &str, sequence: u64, prev: Option<String>, payload: Value, epoch: u32, seeds: &[u32]) -> AuthorityEvent {
    let mut event = AuthorityEvent {
        network_id: NETWORK_ID.into(),
        event_id: event_id.into(),
        action: action.into(),
        authority_id: format!("root:epoch{epoch}"),
        authority_pubkey: None,
        authority_sequence: sequence,
        prev_authority_hash: prev,
        payload,
        root_epoch: epoch,
        signature: None,
        root_signatures: Some(vec![]),
        schema_version: 1,
    };
    event.root_signatures = Some(root_sign(seeds, &event.signing_bytes().unwrap()));
    event
}

fn cert_issue_event(event_id: &str, sequence: u64, prev: Option<String>, cert: &StoredCert, epoch: u32, seeds: &[u32]) -> AuthorityEvent {
    root_event(event_id, "cert-issue", sequence, prev, cert.to_value(), epoch, seeds)
}

fn license_payload(payload_type: &str, license_id: &str, replaces: Option<String>, salt: &str) -> LicensePayload {
    LicensePayload {
        network_id: NETWORK_ID.into(),
        payload_type: payload_type.into(),
        commitment_salt: salt.repeat(32),
        license_id: license_id.into(),
        product_id: "plugin:foo".into(),
        kind: "lifetime".into(),
        node_pubkey: Some("nodeA".into()),
        issued_at: 2000,
        effective_expiry: None,
        terms_hash: "cc".repeat(32),
        replaces_commitment: replaces,
        order_ref_hash: None,
        reason_code: None,
        schema_version: 1,
    }
}

#[allow(clippy::too_many_arguments)]
fn issuer_event(
    holder: u32,
    cert_id: &str,
    sequence: i64,
    prev: Option<String>,
    action: &str,
    issue_counter: i64,
    payload: &LicensePayload,
    replaces: Option<String>,
    refs: Vec<String>,
) -> IssuerEvent {
    let event = IssuerEvent::new(IssuerEventFields {
        network_id: NETWORK_ID.into(),
        event_id: format!("ev-{}", uuid_like(holder, sequence, &payload.license_id)),
        issuer_pubkey: pubkey(holder),
        issuer_cert_id: cert_id.into(),
        sequence,
        prev_event_hash: prev,
        issue_counter,
        action: action.into(),
        license_commitment: payload.commitment().unwrap(),
        replaces_commitment: replaces,
        issued_at: 2000,
        authorization_refs: refs,
        signature: None,
        schema_version: 1,
    })
    .unwrap();
    let signature = event.sign_with(&seed_hex(holder)).unwrap();
    event.with_signature(signature)
}

fn uuid_like(holder: u32, sequence: i64, license_id: &str) -> String {
    format!("{holder}-{sequence}-{license_id}")
}

struct Fixture {
    _db: TestDatabase,
    pool: SqlitePool,
    roots: RootPolicyStore,
    authority: AuthorityIngestPipeline,
    issuer: LicenseIngestPipeline,
}

async fn fixture_with(config: RootPolicyConfig) -> Fixture {
    let db = TestDatabase::create("", None).await.unwrap();
    dlabs_db::migrate(db.pool()).await.unwrap();
    let pool = db.pool().inner().clone();
    let roots = RootPolicyStore::with_fallback(pool.clone(), config);
    Fixture {
        authority: AuthorityIngestPipeline::new(pool.clone(), roots.clone()),
        issuer: LicenseIngestPipeline::new(pool.clone()),
        roots,
        pool,
        _db: db,
    }
}

async fn fixture() -> Fixture {
    fixture_with(root_config(1, &ROOT_SEEDS)).await
}

async fn bootstrap_reseller(f: &Fixture, cert_id: &str, holder: u32) -> ResellerCert {
    let cert = reseller_cert(cert_id, holder, 5, 1, &ROOT_SEEDS);
    let event = cert_issue_event(&format!("ae-cert-{cert_id}"), 1, None, &StoredCert::Reseller(cert.clone()), 1, &ROOT_SEEDS);
    let result = f.authority.ingest(&event).await.unwrap();
    assert_eq!(result.outcome, IngestOutcome::Valid, "{:?}", result.reason);
    cert
}

async fn status_of(pool: &SqlitePool, table: &str, hash: &str) -> Option<String> {
    sqlx::query_scalar(&format!("SELECT status FROM {table} WHERE event_hash = ?")).bind(hash).fetch_optional(pool).await.unwrap()
}

async fn valid_issuer_count(pool: &SqlitePool) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM license_issuer_events WHERE status = 'valid'").fetch_one(pool).await.unwrap()
}

#[tokio::test]
async fn g2_1_two_resellers_append_in_parallel_without_conflict_key() {
    let f = fixture().await;
    bootstrap_reseller(&f, "reseller-A", 10).await;
    bootstrap_reseller(&f, "reseller-B", 11).await;

    let payload_a = license_payload("issue", "lic-A", None, "aa");
    let payload_b = license_payload("issue", "lic-B", None, "aa");
    let a = f.issuer.ingest(&issuer_event(10, "reseller-A", 1, None, "issue", 1, &payload_a, None, vec![])).await.unwrap();
    let b = f.issuer.ingest(&issuer_event(11, "reseller-B", 1, None, "issue", 1, &payload_b, None, vec![])).await.unwrap();

    assert_eq!(a.outcome, IngestOutcome::Valid, "{:?}", a.reason);
    assert_eq!(b.outcome, IngestOutcome::Valid, "{:?}", b.reason);
    assert_ne!(a.event_hash, b.event_hash);
    assert_eq!(valid_issuer_count(&f.pool).await, 2);
}

#[tokio::test]
async fn g2_2_and_4_missing_parent_quarantines_then_heals_on_reprocess() {
    let f = fixture().await;
    bootstrap_reseller(&f, "reseller-1", 10).await;
    let p1 = license_payload("issue", "lic-1", None, "aa");
    let e1 = issuer_event(10, "reseller-1", 1, None, "issue", 1, &p1, None, vec![]);
    let c1 = p1.commitment().unwrap();
    let p2 = license_payload("renew", "lic-1", Some(c1.clone()), "bb");
    let e2 = issuer_event(10, "reseller-1", 2, Some(e1.event_hash().unwrap()), "renew", 1, &p2, Some(c1), vec![]);

    let child = f.issuer.ingest(&e2).await.unwrap();
    assert_eq!(child.outcome, IngestOutcome::Quarantined);
    let h2 = e2.event_hash().unwrap();
    assert_eq!(status_of(&f.pool, "license_issuer_events", &h2).await.as_deref(), Some("quarantined"));

    f.issuer.ingest(&e1).await.unwrap();
    let reprocessed = reprocess_quarantine(&f.pool, &f.authority).await.unwrap();

    assert_eq!(status_of(&f.pool, "license_issuer_events", &h2).await.as_deref(), Some("valid"));
    assert!(reprocessed.iter().any(|r| r.event_hash.as_deref() == Some(h2.as_str()) && r.outcome == IngestOutcome::Valid));
    assert_eq!(valid_issuer_count(&f.pool).await, 2);
}

#[tokio::test]
async fn g2_3_invalid_signature_rejected_never_enters_store() {
    let f = fixture().await;
    bootstrap_reseller(&f, "reseller-1", 10).await;
    let payload = license_payload("issue", "lic-1", None, "aa");
    let event = issuer_event(10, "reseller-1", 1, None, "issue", 1, &payload, None, vec![]);
    let forged_sig = event.sign_with(&seed_hex(999)).unwrap();
    let forged = event.with_signature(forged_sig);

    let result = f.issuer.ingest(&forged).await.unwrap();

    assert_eq!(result.outcome, IngestOutcome::Invalid);
    let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM license_issuer_events").fetch_one(&f.pool).await.unwrap();
    assert_eq!(total, 0);
}

#[tokio::test]
async fn g2_5_issuer_fork_detected_and_both_branches_stay_valid() {
    let f = fixture().await;
    bootstrap_reseller(&f, "reseller-1", 10).await;
    let p1 = license_payload("issue", "lic-1", None, "aa");
    let e1 = issuer_event(10, "reseller-1", 1, None, "issue", 1, &p1, None, vec![]);
    f.issuer.ingest(&e1).await.unwrap();
    let h1 = e1.event_hash().unwrap();

    let pa = license_payload("issue", "lic-A", None, "bb");
    let pb = license_payload("issue", "lic-B", None, "cc");
    let a = f.issuer.ingest(&issuer_event(10, "reseller-1", 2, Some(h1.clone()), "issue", 2, &pa, None, vec![])).await.unwrap();
    let b = f.issuer.ingest(&issuer_event(10, "reseller-1", 2, Some(h1), "issue", 2, &pb, None, vec![])).await.unwrap();

    assert_eq!(a.outcome, IngestOutcome::Valid, "{:?}", a.reason);
    assert_eq!(b.outcome, IngestOutcome::Valid, "{:?}", b.reason);
    let store = LicenseStore::new(f.pool.clone());
    assert!(store.forked_issuers().await.unwrap().contains(&pubkey(10)));
}

#[tokio::test]
async fn g2_6_governance_fork_detected() {
    let f = fixture().await;
    let cert_a = StoredCert::Reseller(reseller_cert("reseller-fork", 20, 5, 1, &ROOT_SEEDS));
    let cert_b = StoredCert::Reseller(reseller_cert("reseller-fork", 20, 999, 1, &ROOT_SEEDS));
    let a = cert_issue_event("ae-fork-a", 1, None, &cert_a, 1, &ROOT_SEEDS);
    let b = cert_issue_event("ae-fork-b", 1, None, &cert_b, 1, &ROOT_SEEDS);
    assert_ne!(a.event_hash().unwrap(), b.event_hash().unwrap());

    assert_eq!(f.authority.ingest(&a).await.unwrap().outcome, IngestOutcome::Valid);
    assert_eq!(f.authority.ingest(&b).await.unwrap().outcome, IngestOutcome::Valid);
    let store = LicenseStore::new(f.pool.clone());
    assert!(store.forked_authorities().await.unwrap().contains(&"root:epoch1".to_string()));
}

#[tokio::test]
async fn g2_7_signer_event_waits_in_quarantine_for_its_cert() {
    let f = fixture().await;
    let admin = operational_cert("admin-1", 30, &["reseller.topup"], 1, &ROOT_SEEDS);
    let topup = QuotaTopup {
        topup_id: "topup-1".into(),
        reseller_cert_id: "reseller-1".into(),
        additional_quota: 3,
        issued_at: 2000,
        reason_code: "prepaid-credit".into(),
    };
    let mut topup_event = AuthorityEvent {
        network_id: NETWORK_ID.into(),
        event_id: "ae-topup-1".into(),
        action: "quota-topup".into(),
        authority_id: "admin-1".into(),
        authority_pubkey: Some(pubkey(30)),
        authority_sequence: 1,
        prev_authority_hash: None,
        payload: topup.to_value(),
        root_epoch: 1,
        signature: None,
        root_signatures: None,
        schema_version: 1,
    };
    topup_event.signature = Some(Canonical::sign(&topup_event.signing_bytes().unwrap(), &seed_hex(30)).unwrap());

    assert_eq!(f.authority.ingest(&topup_event).await.unwrap().outcome, IngestOutcome::Quarantined);

    let cert_event = cert_issue_event("ae-cert-admin-1", 1, None, &StoredCert::Operational(admin), 1, &ROOT_SEEDS);
    let cert_result = f.authority.ingest(&cert_event).await.unwrap();
    assert_eq!(cert_result.outcome, IngestOutcome::Valid, "{:?}", cert_result.reason);

    reprocess_quarantine(&f.pool, &f.authority).await.unwrap();
    let topup_hash = topup_event.event_hash().unwrap();
    assert_eq!(status_of(&f.pool, "license_authority_events", &topup_hash).await.as_deref(), Some("valid"));
}

#[tokio::test]
async fn g2_8_new_epoch_without_root_rotate_rejected() {
    let f = fixture_with(root_config(2, &[4, 5, 6])).await;
    let cert = StoredCert::Reseller(reseller_cert("reseller-epoch2", 40, 5, 2, &[4, 5, 6]));
    let event = cert_issue_event("ae-epoch2-direct", 1, None, &cert, 2, &[4, 5, 6]);

    let result = f.authority.ingest(&event).await.unwrap();

    assert_eq!(result.outcome, IngestOutcome::Invalid);
    assert!(result.reason.unwrap().contains("epoch"));
}

#[tokio::test]
async fn g2_10_rebuild_from_genesis_equals_incremental_cache() {
    let f = fixture().await;
    bootstrap_reseller(&f, "reseller-1", 10).await;
    let p1 = license_payload("issue", "lic-1", None, "aa");
    let e1 = issuer_event(10, "reseller-1", 1, None, "issue", 1, &p1, None, vec![]);
    let c1 = p1.commitment().unwrap();
    let p2 = license_payload("renew", "lic-1", Some(c1.clone()), "bb");
    let e2 = issuer_event(10, "reseller-1", 2, Some(e1.event_hash().unwrap()), "renew", 1, &p2, Some(c1.clone()), vec![]);
    let payloads = HashMap::from([(c1, p1.clone()), (p2.commitment().unwrap(), p2.clone())]);
    let updater = EntitlementCacheUpdater::new(f.pool.clone());

    f.issuer.ingest(&e1).await.unwrap();
    updater.recompute("lic-1", &payloads, 9000).await.unwrap();
    f.issuer.ingest(&e2).await.unwrap();
    let incremental = updater.recompute("lic-1", &payloads, 9000).await.unwrap().record;

    sqlx::query("DELETE FROM license_entitlement_cache").execute(&f.pool).await.unwrap();
    let rebuilt = updater.recompute("lic-1", &payloads, 9000).await.unwrap().record;

    assert_eq!(incremental.state, "active");
    assert_eq!(incremental.state, rebuilt.state);
    assert_eq!(incremental.effective_expiry, rebuilt.effective_expiry);
    assert_eq!(incremental.node_pubkey, rebuilt.node_pubkey);
}

#[tokio::test]
async fn recompute_reports_change_only_when_the_state_moves() {
    let f = fixture().await;
    bootstrap_reseller(&f, "reseller-1", 10).await;
    let payload = license_payload("issue", "lic-kabar", None, "aa");
    f.issuer.ingest(&issuer_event(10, "reseller-1", 1, None, "issue", 1, &payload, None, vec![])).await.unwrap();
    let payloads = HashMap::from([(payload.commitment().unwrap(), payload)]);
    let updater = EntitlementCacheUpdater::new(f.pool.clone());

    assert!(updater.recompute("lic-kabar", &payloads, 9000).await.unwrap().changed);
    assert!(!updater.recompute("lic-kabar", &payloads, 9000).await.unwrap().changed);
    assert!(!updater.recompute("lic-kabar", &payloads, 9000).await.unwrap().changed);

    sqlx::query("UPDATE license_entitlement_cache SET state = 'revoked' WHERE license_id = 'lic-kabar'").execute(&f.pool).await.unwrap();
    assert!(updater.recompute("lic-kabar", &payloads, 9000).await.unwrap().changed);
}

#[tokio::test]
async fn reseller_issue_beyond_quota_needs_a_valid_topup_ref() {
    let f = fixture().await;
    let cert = reseller_cert("reseller-q", 12, 1, 1, &ROOT_SEEDS);
    let event = cert_issue_event("ae-q", 1, None, &StoredCert::Reseller(cert), 1, &ROOT_SEEDS);
    f.authority.ingest(&event).await.unwrap();
    let p1 = license_payload("issue", "lic-q1", None, "aa");
    let e1 = issuer_event(12, "reseller-q", 1, None, "issue", 1, &p1, None, vec![]);
    assert_eq!(f.issuer.ingest(&e1).await.unwrap().outcome, IngestOutcome::Valid);

    let p2 = license_payload("issue", "lic-q2", None, "bb");
    let over = issuer_event(12, "reseller-q", 2, Some(e1.event_hash().unwrap()), "issue", 2, &p2, None, vec![]);
    assert_eq!(f.issuer.ingest(&over).await.unwrap().outcome, IngestOutcome::Invalid);

    let missing_ref = issuer_event(12, "reseller-q", 2, Some(e1.event_hash().unwrap()), "issue", 2, &p2, None, vec!["nope".into()]);
    assert_eq!(f.issuer.ingest(&missing_ref).await.unwrap().outcome, IngestOutcome::Quarantined);
}

#[tokio::test]
async fn cert_store_separates_release_signers_and_tracks_revocation() {
    let f = fixture().await;
    let release = StoredCert::ReleaseSigner(release_signer_cert("rel-1", 50));
    let issue = cert_issue_event("ae-rel", 1, None, &release, 1, &ROOT_SEEDS);
    assert_eq!(f.authority.ingest(&issue).await.unwrap().outcome, IngestOutcome::Valid);
    let revoke = root_event(
        "ae-rev",
        "cert-revoke",
        2,
        Some(issue.event_hash().unwrap()),
        json!({ "cert_id": "rel-1", "last_valid_issuer_sequence": 0 }),
        1,
        &ROOT_SEEDS,
    );
    assert_eq!(f.authority.ingest(&revoke).await.unwrap().outcome, IngestOutcome::Valid);

    let certs = CertStore::new(f.pool.clone());
    assert!(certs.resolve("rel-1").await.unwrap().is_none(), "release signer never resolves on the license path");
    assert!(matches!(certs.resolve_release_signer("rel-1").await.unwrap(), Some(StoredCert::ReleaseSigner(_))));
    assert!(certs.is_revoked("rel-1").await.unwrap());
    assert_eq!(certs.revoked_cert_ids().await.unwrap(), vec!["rel-1".to_string()]);
}

#[tokio::test]
async fn bundle_import_is_offline_and_materializes_the_entitlement() {
    let f = fixture().await;
    let cert = reseller_cert("reseller-b", 13, 5, 1, &ROOT_SEEDS);
    let governance = cert_issue_event("ae-b", 1, None, &StoredCert::Reseller(cert), 1, &ROOT_SEEDS);
    let payload = license_payload("issue", "lic-bundle", None, "aa");
    let event = issuer_event(13, "reseller-b", 1, None, "issue", 1, &payload, None, vec![]);
    let bundle = LicenseBundle {
        event,
        payload,
        issuer_cert_chain: vec![],
        authorization_objects: vec![],
        relevant_governance_events: vec![governance],
        prior_events: vec![],
    };
    let wire: LicenseBundle = serde_json::from_value(serde_json::to_value(&bundle).unwrap()).unwrap();

    let importer = LicenseBundleImporter::new(f.pool.clone(), f.roots.clone());
    let result = importer.import(&wire, &[], 9000).await.unwrap();

    assert_eq!(result.record.state, "active");
    assert_eq!(result.record.product_id, "plugin:foo");
    assert!(result.changed);
    assert_eq!(importer.import(&wire, &[], 9000).await.unwrap().record.state, "active", "re-import is idempotent");
}

#[tokio::test]
async fn bundle_without_its_governance_is_rejected_as_not_self_contained() {
    let f = fixture().await;
    let payload = license_payload("issue", "lic-orphan", None, "aa");
    let event = issuer_event(14, "reseller-missing", 1, None, "issue", 1, &payload, None, vec![]);
    let bundle = LicenseBundle {
        event,
        payload,
        issuer_cert_chain: vec![],
        authorization_objects: vec![],
        relevant_governance_events: vec![],
        prior_events: vec![],
    };

    let err = LicenseBundleImporter::new(f.pool.clone(), f.roots.clone()).import(&bundle, &[], 9000).await.unwrap_err();

    assert!(err.to_string().contains("quarantined"), "{err}");
}

#[tokio::test]
async fn root_policy_store_falls_back_to_config_and_saves_validated_policies() {
    let f = fixture().await;
    assert!(!f.roots.is_stored().await.unwrap());
    assert_eq!(f.roots.current().await.unwrap().epoch, 1);
    assert!(f.roots.for_epoch(2).await.unwrap().is_none());

    let keys = vec![RootKey { key_id: "a".into(), pubkey: pubkey(7) }, RootKey { key_id: "b".into(), pubkey: pubkey(7) }];
    assert!(f.roots.save(keys, 1, Some(3), None, None).await.is_err(), "duplicate pubkey rejected");
    let keys = vec![RootKey { key_id: "a".into(), pubkey: pubkey(7) }];
    assert!(f.roots.save(keys.clone(), 2, Some(3), None, None).await.is_err(), "threshold above key count rejected");

    let policy = f.roots.save(keys, 1, Some(3), Some(5), Some(None)).await.unwrap();
    assert_eq!((policy.epoch, policy.threshold, policy.valid_from), (3, 1, 5));
    assert!(f.roots.is_stored().await.unwrap());
    assert_eq!(f.roots.for_epoch(3).await.unwrap().unwrap().root_keys[0].pubkey, pubkey(7));
}

#[test]
fn genesis_normalisation_matches_the_seed_command_rules() {
    let good = json!({ "epoch": 3, "threshold": 2, "root_keys": [
        { "key_id": "a", "pubkey": "A".repeat(64) }, { "key_id": "b", "pubkey": "b".repeat(64) }
    ]});
    let config = RootPolicyConfig::normalise_genesis(&good, "file").unwrap();
    assert_eq!((config.epoch, config.threshold), (3, 2));
    assert_eq!(config.root_keys[0].pubkey, "a".repeat(64), "pubkeys are lowercased");

    let short = json!({ "threshold": 1, "root_keys": [{ "key_id": "a", "pubkey": "abc" }] });
    assert!(RootPolicyConfig::normalise_genesis(&short, "file").unwrap_err().contains("64 hex"));
    let threshold = json!({ "threshold": 3, "root_keys": [{ "key_id": "a", "pubkey": "a".repeat(64) }] });
    assert!(RootPolicyConfig::normalise_genesis(&threshold, "file").unwrap_err().contains("threshold"));
    assert!(RootPolicyConfig::normalise_genesis(&json!({ "threshold": 1 }), "file").unwrap_err().contains("no root_keys"));
}
