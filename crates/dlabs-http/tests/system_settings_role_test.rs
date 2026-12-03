#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

fn write_manifest(dir: &std::path::Path, folder: &str, manifest: Value) {
    let pkg = dir.join("plugins").join(folder);
    std::fs::create_dir_all(&pkg).unwrap();
    std::fs::write(pkg.join("manifest.json"), manifest.to_string()).unwrap();
}

async fn setup_app(bundle: &std::path::Path, installed: &std::path::Path) -> (dlabs_http::AppState, Router) {
    let pool = dlabs_db::DbPool::connect(&installed.join("core.sqlite"))
        .await
        .unwrap();
    dlabs_db::migrate(&pool).await.unwrap();

    let mut cfg = dlabs_config::Config::for_data_dir(installed.to_path_buf());
    cfg.install_root = Some(installed.to_path_buf());
    let state = dlabs_http::AppState::new()
        .with_config(Arc::new(cfg))
        .with_workspace_root(bundle.to_path_buf())
        .with_db_pool(pool);
    let app = dlabs_http::create_app(state.clone());
    (state, app)
}

async fn get_plugins(app: &Router) -> Vec<Value> {
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/plugins")
                .method("GET")
                .header("host", "localhost")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn no_package_declaring_the_role_pins_nothing() {
    let temp = tempfile::tempdir().unwrap();
    let bundle = temp.path().join("bundle");
    let installed = temp.path().join("installed");
    std::fs::create_dir_all(&bundle).unwrap();
    std::fs::create_dir_all(&installed).unwrap();

    write_manifest(&bundle, "Plain", json!({ "slug": "plain", "name": "Plain", "protected": true }));

    let (state, _) = setup_app(&bundle, &installed).await;
    assert_eq!(dlabs_http::preferences::pinned_system_slugs(&state), Vec::<String>::new());
}

#[tokio::test]
async fn protected_package_with_role_is_pinned() {
    let temp = tempfile::tempdir().unwrap();
    let bundle = temp.path().join("bundle");
    let installed = temp.path().join("installed");
    std::fs::create_dir_all(&bundle).unwrap();
    std::fs::create_dir_all(&installed).unwrap();

    write_manifest(&bundle, "Sys", json!({ "slug": "sys", "name": "Sys", "protected": true, "role": "system-settings" }));

    let (state, _) = setup_app(&bundle, &installed).await;
    assert_eq!(dlabs_http::preferences::pinned_system_slugs(&state), vec!["sys".to_string()]);
}

#[tokio::test]
async fn two_candidates_pin_only_the_lowest_slug() {
    let temp = tempfile::tempdir().unwrap();
    let bundle = temp.path().join("bundle");
    let installed = temp.path().join("installed");
    std::fs::create_dir_all(&bundle).unwrap();
    std::fs::create_dir_all(&installed).unwrap();

    write_manifest(&bundle, "Zeta", json!({ "slug": "zeta", "name": "Zeta", "protected": true, "role": "system-settings" }));
    write_manifest(&bundle, "Alpha", json!({ "slug": "alpha", "name": "Alpha", "protected": true, "role": "system-settings" }));

    let (state, _) = setup_app(&bundle, &installed).await;
    assert_eq!(dlabs_http::preferences::pinned_system_slugs(&state), vec!["alpha".to_string()]);
}

#[tokio::test]
async fn role_without_protected_pins_nothing() {
    let temp = tempfile::tempdir().unwrap();
    let bundle = temp.path().join("bundle");
    let installed = temp.path().join("installed");
    std::fs::create_dir_all(&bundle).unwrap();
    std::fs::create_dir_all(&installed).unwrap();

    write_manifest(&bundle, "Sys", json!({ "slug": "sys", "name": "Sys", "role": "system-settings" }));

    let (state, _) = setup_app(&bundle, &installed).await;
    assert_eq!(dlabs_http::preferences::pinned_system_slugs(&state), Vec::<String>::new());
}

#[tokio::test]
async fn external_package_claiming_role_is_not_pinned_and_lists_unprotected() {
    let temp = tempfile::tempdir().unwrap();
    let bundle = temp.path().join("bundle");
    let installed = temp.path().join("installed");
    std::fs::create_dir_all(&bundle).unwrap();
    std::fs::create_dir_all(&installed).unwrap();

    write_manifest(&installed, "Rogue", json!({ "slug": "rogue", "name": "Rogue", "protected": true, "role": "system-settings" }));

    let (state, app) = setup_app(&bundle, &installed).await;
    assert_eq!(dlabs_http::preferences::pinned_system_slugs(&state), Vec::<String>::new());

    let listed = get_plugins(&app).await;
    let rogue = listed.iter().find(|p| p["slug"] == "rogue").unwrap();
    assert_eq!(rogue["protected"], json!(false));
}

#[tokio::test]
async fn real_workspace_dsystem_reports_protected_true_and_is_pinned() {
    let temp = tempfile::tempdir().unwrap();
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();

    let (state, app) = setup_app(&repo_root, temp.path()).await;
    let listed = get_plugins(&app).await;
    let dsystem = listed.iter().find(|p| p["slug"] == "dsystem").unwrap();
    assert_eq!(dsystem["protected"], json!(true));
    assert_eq!(dsystem["role"], json!("system-settings"));
    assert_eq!(dlabs_http::preferences::pinned_system_slugs(&state), vec!["dsystem".to_string()]);
}
