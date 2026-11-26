#![allow(clippy::unwrap_used, clippy::expect_used)]

use dlabs_db::TestDatabase;
use dlabs_licensing::{LicenseService, LicenseStore, TrialService, TrialState};

const PRODUCT: &str = "dlabsos-uji-trial";
const MACHINE: &str = "test-machine-id";

async fn setup() -> (TestDatabase, LicenseStore) {
    let db = TestDatabase::create("", None).await.unwrap();
    dlabs_db::migrate(db.pool()).await.unwrap();
    let store = LicenseStore::new(db.pool().inner().clone());
    (db, store)
}

fn trials() -> TrialService {
    TrialService::new(MACHINE.to_string()).with_trial_days(PRODUCT, 30)
}

fn service() -> LicenseService {
    LicenseService::new(trials())
}

async fn trial_count(store_db: &TestDatabase) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM license_trials")
        .fetch_one(store_db.pool().inner())
        .await
        .unwrap()
}

async fn seed_entitlement(db: &TestDatabase, product_id: &str, state: &str) {
    sqlx::query(
        "INSERT INTO license_entitlement_cache (license_id, product_id, node_pubkey, kind, state, effective_expiry, reason_code, created_at, updated_at) \
         VALUES ('lic-1', ?, ?, 'lifetime', ?, NULL, NULL, '2026-01-02 03:04:05', '2026-01-02 03:04:05')",
    )
    .bind(product_id)
    .bind("aa".repeat(32))
    .bind(state)
    .execute(db.pool().inner())
    .await
    .unwrap();
}

/// Rewrites a trial row and re-MACs it, mimicking a legitimate TrialService write.
async fn rewrite_trial(store: &LicenseStore, edit: impl FnOnce(&mut dlabs_licensing::TrialRecord)) {
    let mut record = store.trial_for(PRODUCT).await.unwrap().unwrap();
    edit(&mut record);
    record.mac = trials().compute_mac(&record);
    store.update_trial(&record).await.unwrap();
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

#[tokio::test]
async fn start_creates_a_live_30_day_trial() {
    let (db, store) = setup().await;

    let evaluation = trials().start_if_eligible(&store, PRODUCT, None).await.unwrap();

    assert_eq!(evaluation.state, TrialState::Active);
    assert_eq!(evaluation.days_left(now()), Some(30));
    assert_eq!(trial_count(&db).await, 1);
}

#[tokio::test]
async fn start_offers_nothing_for_product_without_allowance() {
    let (db, store) = setup().await;

    let evaluation = trials().start_if_eligible(&store, "produk-tanpa-jatah", None).await.unwrap();

    assert_eq!(evaluation.state, TrialState::None);
    assert_eq!(trial_count(&db).await, 0);
}

#[tokio::test]
async fn trial_starts_only_once_and_second_start_does_not_extend() {
    let (db, store) = setup().await;
    let first = trials().start_if_eligible(&store, PRODUCT, None).await.unwrap();

    let again = trials().start_if_eligible(&store, PRODUCT, None).await.unwrap();
    assert_eq!(again.expires_at, first.expires_at);
    assert_eq!(trial_count(&db).await, 1);

    rewrite_trial(&store, |r| r.expires_at = now() - 10).await;
    assert_eq!(
        trials().start_if_eligible(&store, PRODUCT, None).await.unwrap().state,
        TrialState::Expired
    );
    assert_eq!(trial_count(&db).await, 1);
}

#[tokio::test]
async fn finished_trial_becomes_expired() {
    let (_db, store) = setup().await;
    trials().start_if_eligible(&store, PRODUCT, None).await.unwrap();

    rewrite_trial(&store, |r| {
        r.started_at = now() - 31 * 86400;
        r.expires_at = now() - 86400;
    })
    .await;

    assert_eq!(trials().evaluate(&store, PRODUCT).await.unwrap().state, TrialState::Expired);

    let decision = service().require(&store, PRODUCT, true).await.unwrap();
    assert!(!decision.allowed);
    assert_eq!(decision.status, "trial-expired");
    assert_eq!(decision.trial.unwrap()["state"], "trial-expired");
}

#[tokio::test]
async fn rewinding_clock_does_not_extend_trial() {
    let (_db, store) = setup().await;
    trials().start_if_eligible(&store, PRODUCT, None).await.unwrap();

    rewrite_trial(&store, |r| r.last_seen_wall_clock = r.expires_at + 3600).await;

    let evaluation = trials().evaluate(&store, PRODUCT).await.unwrap();
    assert_eq!(evaluation.state, TrialState::Expired);
    assert!(!evaluation.allows_access());
    assert!(evaluation.clock_suspicious);
}

#[tokio::test]
async fn clock_jumped_forward_then_corrected_is_still_usable() {
    let (_db, store) = setup().await;
    trials().start_if_eligible(&store, PRODUCT, None).await.unwrap();

    rewrite_trial(&store, |r| r.last_seen_wall_clock = now() + 5 * 86400).await;

    let evaluation = trials().evaluate(&store, PRODUCT).await.unwrap();
    assert_eq!(evaluation.state, TrialState::Active);
    assert!(evaluation.clock_suspicious);
}

#[tokio::test]
async fn watermark_advances_and_keeps_mac_valid() {
    let (_db, store) = setup().await;
    trials().start_if_eligible(&store, PRODUCT, None).await.unwrap();
    rewrite_trial(&store, |r| r.last_seen_wall_clock = now() - 3600).await;

    assert_eq!(trials().evaluate(&store, PRODUCT).await.unwrap().state, TrialState::Active);

    let record = store.trial_for(PRODUCT).await.unwrap().unwrap();
    assert!(record.last_seen_wall_clock >= now() - 5);
    assert_eq!(trials().evaluate(&store, PRODUCT).await.unwrap().state, TrialState::Active);
}

#[tokio::test]
async fn row_tampered_without_new_mac_becomes_tampered() {
    let (db, store) = setup().await;
    trials().start_if_eligible(&store, PRODUCT, None).await.unwrap();

    sqlx::query("UPDATE license_trials SET expires_at = ?")
        .bind(now() + 999 * 86400)
        .execute(db.pool().inner())
        .await
        .unwrap();

    let evaluation = trials().evaluate(&store, PRODUCT).await.unwrap();
    assert_eq!(evaluation.state, TrialState::Tampered);
    assert!(!evaluation.allows_access());

    let decision = service().require(&store, PRODUCT, true).await.unwrap();
    assert!(!decision.allowed);
    assert_eq!(decision.status, "trial-tampered");
}

#[tokio::test]
async fn high_water_mark_cannot_be_rewound_without_breaking_mac() {
    let (db, store) = setup().await;
    trials().start_if_eligible(&store, PRODUCT, None).await.unwrap();

    sqlx::query("UPDATE license_trials SET last_seen_wall_clock = 1")
        .execute(db.pool().inner())
        .await
        .unwrap();

    assert_eq!(trials().evaluate(&store, PRODUCT).await.unwrap().state, TrialState::Tampered);
}

#[tokio::test]
async fn unreadable_machine_id_reports_unverifiable_not_tampered() {
    let (_db, store) = setup().await;
    trials().start_if_eligible(&store, PRODUCT, None).await.unwrap();

    let blind = TrialService::with_unreadable_machine_id().with_trial_days(PRODUCT, 30);
    let evaluation = blind.evaluate(&store, PRODUCT).await.unwrap();
    assert_eq!(evaluation.state, TrialState::Unverifiable);

    let decision = LicenseService::new(blind).require(&store, PRODUCT, true).await.unwrap();
    assert!(!decision.allowed);
    assert_eq!(decision.status, "trial-tak-terverifikasi");
}

#[tokio::test]
async fn active_entitlement_closes_trial_path() {
    let (db, store) = setup().await;
    seed_entitlement(&db, PRODUCT, "active").await;

    let decision = service().require(&store, PRODUCT, true).await.unwrap();

    assert!(decision.allowed);
    assert_eq!(decision.status, "active");
    assert_eq!(decision.license_id.as_deref(), Some("lic-1"));
    assert_eq!(trial_count(&db).await, 0);
}

#[tokio::test]
async fn revoked_entitlement_does_not_earn_a_trial() {
    let (db, store) = setup().await;
    seed_entitlement(&db, PRODUCT, "revoked").await;

    let decision = service().require(&store, PRODUCT, true).await.unwrap();

    assert!(!decision.allowed);
    assert_eq!(decision.status, "revoked");
    assert!(decision.trial.is_none());
    assert_eq!(trial_count(&db).await, 0);
}

#[tokio::test]
async fn non_active_entitlement_states_are_not_allowed() {
    for state in ["expired", "revoked", "quarantined"] {
        let (db, store) = setup().await;
        seed_entitlement(&db, "plugin:foo", state).await;

        let decision = service().status(&store, "plugin:foo").await.unwrap();
        assert_eq!(decision.status, state);
        assert!(!decision.allowed);
    }
}

#[tokio::test]
async fn require_starts_trial_and_opens_the_door() {
    let (_db, store) = setup().await;

    let decision = service().require(&store, PRODUCT, true).await.unwrap();

    assert!(decision.allowed);
    assert_eq!(decision.status, "trial");
    assert_eq!(decision.trial.unwrap()["days_left"], 30);
}

#[tokio::test]
async fn status_never_starts_a_trial() {
    let (db, store) = setup().await;

    let decision = service().status(&store, PRODUCT).await.unwrap();

    assert!(!decision.allowed);
    assert_eq!(decision.status, "absent");
    assert!(decision.license_id.is_none());
    assert_eq!(trial_count(&db).await, 0);
}

#[tokio::test]
async fn allow_trial_false_closes_door_even_with_live_trial() {
    let (_db, store) = setup().await;
    service().require(&store, PRODUCT, true).await.unwrap();

    let decision = service().require(&store, PRODUCT, false).await.unwrap();

    assert!(!decision.allowed);
    assert_eq!(decision.trial.unwrap()["state"], "trial");
}

#[tokio::test]
async fn require_stays_absent_for_product_without_trial_allowance() {
    let (_db, store) = setup().await;

    let decision = service().require(&store, "plugin:belum-ada", true).await.unwrap();

    assert_eq!(decision.status, "absent");
    assert!(!decision.allowed);
}

#[tokio::test]
async fn concurrent_start_lost_race_reads_existing_trial() {
    let (db, store) = setup().await;
    let winner = trials().start_if_eligible(&store, PRODUCT, None).await.unwrap();

    let mut rival = store.trial_for(PRODUCT).await.unwrap().unwrap();
    rival.started_at += 1;
    assert!(!store.insert_trial(&rival).await.unwrap());
    assert_eq!(trial_count(&db).await, 1);
    assert_eq!(
        trials().evaluate(&store, PRODUCT).await.unwrap().started_at,
        winner.started_at
    );
}

#[tokio::test]
async fn allowance_is_capped_at_30_days() {
    let service = TrialService::new(MACHINE.to_string()).with_trial_days(PRODUCT, 9999);
    assert_eq!(service.trial_days_for(PRODUCT), dlabs_licensing::runtime::trial::MAX_TRIAL_DAYS);
    let configured = TrialService::new(MACHINE.to_string()).with_configured_trial_days();
    assert_eq!(configured.trial_days_for("dlabsos-core"), 30);
    assert_eq!(configured.trial_days_for("plugin:other"), 0);
}

#[tokio::test]
async fn package_status_follows_manifest_license_block() {
    let (db, store) = setup().await;
    seed_entitlement(&db, "plugin:foo", "active").await;
    let service = service();

    assert!(service.package_status(&store, None).await.unwrap().is_none());
    let optional = serde_json::json!({ "required": false });
    assert!(service.package_status(&store, Some(&optional)).await.unwrap().is_none());

    let typo = serde_json::json!({ "required": true });
    let rejected = service.package_status(&store, Some(&typo)).await.unwrap().unwrap();
    assert!(!rejected.allowed);
    assert_eq!(rejected.reason_code.as_deref(), Some("manifest-tanpa-product-id"));

    let licensed = serde_json::json!({ "required": true, "product_id": "plugin:foo" });
    let decision = service.package_status(&store, Some(&licensed)).await.unwrap().unwrap();
    assert!(decision.allowed);
    assert_eq!(decision.status, "active");
}

#[tokio::test]
async fn status_summary_and_entitlement_shape() {
    let (db, store) = setup().await;
    seed_entitlement(&db, "plugin:foo", "active").await;

    let summary = store.status_summary().await.unwrap();
    assert_eq!(summary["issuer_events_valid"], 0);
    assert_eq!(summary["forked_issuers"], serde_json::json!([]));
    assert_eq!(summary["entitlements"][0]["license_id"], "lic-1");
    assert!(summary["entitlements"][0].get("created_at").is_none());
    assert!(summary["latest_checkpoint"].is_null());

    let record = store.entitlement_for("plugin:foo").await.unwrap().unwrap().to_value();
    assert_eq!(record["state"], "active");
    assert_eq!(record["created_at"], "2026-01-02T03:04:05.000000Z");

    let freshness = store.freshness(now()).await.unwrap();
    assert!(freshness.stale);
    assert!(freshness.last_mesh_sync_at.is_none());
}
