//! `POST /api/onboarding/tour-seen` and its boot flag, ported from `OnboardingTest.php`.

use axum::http::StatusCode;
use serde_json::{Value, json};

async fn spawn_app() -> (String, dlabs_db::TestDatabase) {
    let db = dlabs_db::TestDatabase::create("", None).await.unwrap();
    dlabs_db::migrate(db.pool()).await.unwrap();
    let app = dlabs_http::router::create_app(dlabs_http::router::AppState::new().with_db_pool(db.pool().clone()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base_url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let _ = dlabs_http::run_server(listener, app).await;
    });
    (base_url, db)
}

async fn post_tour_seen(base_url: &str) -> (StatusCode, Value) {
    let resp = reqwest::Client::new()
        .post(format!("{base_url}/api/onboarding/tour-seen"))
        .header("x-requested-with", "XMLHttpRequest")
        .send()
        .await
        .unwrap();
    let status = resp.status();
    (status, resp.json().await.unwrap())
}

#[tokio::test]
async fn tour_seen_persists_one_setting_and_reaches_the_boot_payload() {
    let (base_url, db) = spawn_app().await;

    let (status, body) = post_tour_seen(&base_url).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "featureTourSeen": true }));

    // Idempotent: a second call keeps exactly one row.
    let (status, _) = post_tour_seen(&base_url).await;
    assert_eq!(status, StatusCode::OK);
    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM settings WHERE key = 'feature_tour_seen'")
        .fetch_one(db.pool().inner())
        .await
        .unwrap();
    assert_eq!(rows, 1);

    let data_dir = db.path().parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let config = dlabs_config::Config::for_data_dir(data_dir);
    let boot = dlabs_http::resolve_boot_payload(Some(db.pool()), "en", &config).await;
    assert!(boot.feature_tour_seen);
    assert!(!boot.onboarded, "seeing the tour must not mark onboarding complete");
}
