#![allow(clippy::unwrap_used)]

use axum::http::StatusCode;
use dlabs_db::TestDatabase;
use dlabs_http::{create_app, AppState};
use dlabs_jobs::{init_jobs_table, EnqueueOptions, JobQueue};
use dlabs_legacy::{LegacyForwarder, OwnershipMap};
use reqwest::Client;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::sync::RwLock;

#[tokio::test]
async fn test_core_jobs_admin_endpoint() {
    let test_db = TestDatabase::create("", None).await.unwrap();
    let pool = test_db.pool().clone();
    init_jobs_table(&pool).await.unwrap();

    let queue = JobQueue::new(pool.clone());
    queue
        .enqueue("demo_job", r#"{"data": 123}"#, EnqueueOptions::default())
        .await
        .unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();

    let db_holder = Arc::new(RwLock::new(Some(pool)));
    let forwarder = Arc::new(LegacyForwarder::new(19999));
    let ownership = Arc::new(OwnershipMap::default_embedded());
    let state = AppState::new(forwarder, ownership, 19999, vec![])
        .with_db_holder(db_holder);

    let app = create_app(state);
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let client = Client::new();
    let res = client
        .get(format!("http://127.0.0.1:{port}/_core/jobs"))
        .send()
        .await
        .unwrap();

    assert_eq!(res.status(), StatusCode::OK);
    let body: serde_json::Value = res.json().await.unwrap();
    assert_eq!(body["total"], 1);
    assert_eq!(body["pending"], 1);
    assert_eq!(body["jobs"][0]["job_type"], "demo_job");
}
