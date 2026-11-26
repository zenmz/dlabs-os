#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Observation mode of the core gate: it must not alter what it observes (no core trial started) and records one row per day.

use chrono::NaiveDate;
use dlabs_licensing::{GateReadiness, GateSurfaces, LicenseService, LicenseStore, TrialService, TrialState};

const RECOVERY: &[&str] = &["dsystem", "dmarket-catalog", "metrics"];

fn surfaces() -> GateSurfaces {
    GateSurfaces {
        plugins: vec!["dproject".into(), "dsystem".into(), "dmarket-catalog".into()],
        widgets: vec!["metrics".into(), "greeting".into()],
    }
}

async fn db() -> dlabs_db::TestDatabase {
    let db = dlabs_db::TestDatabase::create("", None).await.unwrap();
    dlabs_db::migrate(db.pool()).await.unwrap();
    db
}

fn day(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 8, d).unwrap()
}

#[tokio::test]
async fn simulation_excludes_recovery_surfaces_and_splits_kinds() {
    let db = db().await;
    let license = LicenseService::new(TrialService::new("machine".into()));
    let gate = GateReadiness::new(db.pool().inner().clone(), &license, surfaces(), RECOVERY, false);
    let sim = gate.simulate();
    assert_eq!(sim["plugins"], serde_json::json!(["dproject"]));
    assert_eq!(sim["widgets"], serde_json::json!(["greeting"]));
    assert_eq!(sim["count"], 2);
}

#[tokio::test]
async fn snapshot_is_idempotent_within_a_day_and_new_the_next() {
    let db = db().await;
    let license = LicenseService::new(TrialService::new("machine".into()));
    let gate = GateReadiness::new(db.pool().inner().clone(), &license, surfaces(), RECOVERY, false);

    let first = gate.snapshot_on(day(15)).await.unwrap();
    let again = gate.snapshot_on(day(15)).await.unwrap();
    assert_eq!(first.id, again.id);
    assert_eq!(first.observed_on, "2026-08-15T00:00:00.000000Z");
    gate.snapshot_on(day(16)).await.unwrap();
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM license_gate_snapshots").fetch_one(db.pool().inner()).await.unwrap();
    assert_eq!(count, 2);

    // Observation must not start the core trial.
    let store = LicenseStore::new(db.pool().inner().clone());
    assert_eq!(license.trial_service().evaluate(&store, "dlabsos-core").await.unwrap().state, TrialState::None);
}

#[tokio::test]
async fn healthy_streak_is_consecutive_and_broken_by_a_bad_day() {
    let db = db().await;
    let license = LicenseService::new(TrialService::new("machine".into()));
    let gate = GateReadiness::new(db.pool().inner().clone(), &license, surfaces(), RECOVERY, false);
    let today = chrono::Utc::now().date_naive();
    for back in [2, 1] {
        gate.snapshot_on(today - chrono::Duration::days(back)).await.unwrap();
    }
    gate.snapshot_today().await.unwrap();
    // A fresh install always reads `stale` (never synced); the streak logic is under test.
    sqlx::query("UPDATE license_gate_snapshots SET stale = 0").execute(db.pool().inner()).await.unwrap();
    let summary = gate.summary().await.unwrap();
    assert_eq!(summary["healthy_streak_days"], 3);
    assert_eq!(summary["armed"], false);

    let middle = (today - chrono::Duration::days(1)).format("%Y-%m-%d").to_string();
    sqlx::query("UPDATE license_gate_snapshots SET forked = 1 WHERE date(observed_on) = ?")
        .bind(middle)
        .execute(db.pool().inner())
        .await
        .unwrap();
    let summary = gate.summary().await.unwrap();
    assert_eq!(summary["healthy_streak_days"], 1);
    assert_eq!(summary["observed_days"], 3);
}
