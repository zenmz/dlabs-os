#![allow(clippy::unwrap_used)]

use dlabs_db::TestDatabase;
use dlabs_http::package_jobs::register;
use dlabs_http::packages::manifest::{ManifestJob, manifest_jobs};
use dlabs_jobs::scheduler::SchedulerService;
use dlabs_jobs::{JobQueue, init_jobs_table};
use serde_json::json;
use std::collections::HashMap;

fn schedule(pairs: &[(&str, serde_json::Value)]) -> HashMap<String, serde_json::Value> {
    pairs.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect()
}

#[test]
fn manifest_jobs_rejects_a_schedule_the_scheduler_cannot_read() {
    assert!(manifest_jobs(&json!({})).unwrap().is_empty());

    let missing_name = json!({ "jobs": [{ "schedule": { "cron": "0 8 * * *" } }] });
    assert!(manifest_jobs(&missing_name).unwrap_err().contains("name"));

    let unknown_key = json!({ "jobs": [{ "name": "a", "schedule": { "daily": "08:00" } }] });
    assert!(manifest_jobs(&unknown_key).unwrap_err().contains("schedule"));

    let parsed = manifest_jobs(&json!({
        "jobs": [{ "name": "due-reminders", "schedule": { "cron": "0 8 * * *", "overlap": "skip" }, "payload": { "dry_run": false } }]
    }))
    .unwrap();
    assert_eq!(parsed[0].name, "due-reminders");
    assert_eq!(parsed[0].payload, json!({ "dry_run": false }));
}

#[tokio::test]
async fn a_due_manifest_job_enqueues_its_package_job_once() {
    let test_db = TestDatabase::create("", None).await.unwrap();
    let pool = test_db.pool().clone();
    init_jobs_table(&pool).await.unwrap();
    let queue = JobQueue::new(pool.clone());
    let scheduler = SchedulerService::new();

    let job = ManifestJob {
        name: "due-reminders".to_string(),
        schedule: schedule(&[("every", json!("60s"))]),
        payload: json!({ "dry_run": true }),
    };
    register(&scheduler, &queue, "dproject", &job).await;

    // Registration sets the first slot; nothing runs before it.
    assert!(scheduler.tick(chrono::Utc::now()).await.is_empty());

    let later = chrono::Utc::now() + chrono::Duration::seconds(61);
    assert_eq!(scheduler.tick(later).await, vec!["dproject.due-reminders".to_string()]);
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;

    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT job_type, payload FROM core_jobs").fetch_all(pool.inner()).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0, "dproject.due-reminders");
    assert_eq!(rows[0].1, json!({ "dry_run": true }).to_string());

    // The pending row holds the unique key, so an overlapping occurrence does not stack a second one.
    let again = later + chrono::Duration::seconds(61);
    assert_eq!(scheduler.tick(again).await.len(), 1);
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM core_jobs").fetch_one(pool.inner()).await.unwrap();
    assert_eq!(count, 1);
}
