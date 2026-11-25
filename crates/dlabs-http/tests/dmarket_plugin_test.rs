#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use dlabs_legacy::LegacyForwarder;
use dlabs_legacy::ownership::OwnershipMap;
use dlabs_plugin_host::permissions::{FileAccess, FileScopePermission, PackagePermissions};
use dlabs_plugin_host::{CompileCache, HostEngine, PackageLimits, PluginHostManager};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

const DMARKET_WASM: &[u8] = include_bytes!("../../../plugins/DMarket/server/backend.wasm");

async fn setup_dmarket_app() -> (axum::Router, tempfile::TempDir, sqlx::SqlitePool) {
    let temp_dir = tempfile::tempdir().expect("create tempdir");
    let workspace_root = temp_dir.path().to_path_buf();

    // Ensure storage and data directories exist
    std::fs::create_dir_all(workspace_root.join("storage").join("dlabs-os")).expect("create storage dir");
    std::fs::create_dir_all(workspace_root.join("packages").join("dmarket")).expect("create package dir");

    let engine = Arc::new(HostEngine::new().expect("create host engine"));
    let cache = Arc::new(CompileCache::new(workspace_root.join("cache")));
    let services = dlabs_plugin_host::PluginHostServices {
        base_packages_dir: workspace_root.join("packages"),
        ..Default::default()
    };
    let manager = Arc::new(PluginHostManager::with_services(
        engine,
        cache,
        Arc::new(services),
    ));

    // Define DMarket permissions
    let mut perms = PackagePermissions {
        db: true,
        kv: true,
        p2p: true,
        ..Default::default()
    };
    perms.settings.insert("*".to_string());
    perms.files.push(FileScopePermission {
        scope: "data".to_string(),
        access: FileAccess::ReadWrite,
    });
    perms.files.push(FileScopePermission {
        scope: "storage".to_string(),
        access: FileAccess::ReadWrite,
    });

    // Load DMarket package component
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

    // Run baseline migration into package database
    let baseline_sql = include_str!("../../../plugins/DMarket/server/migrations/0001_baseline.sql");
    let package_opt = manager.get_package("dmarket").await;
    let pool = package_opt
        .as_ref()
        .and_then(|pkg| pkg.db_pool.clone())
        .expect("dmarket db pool");

    sqlx::raw_sql(baseline_sql)
        .execute(&pool)
        .await
        .expect("run dmarket baseline migration");

    let ownership_content =
        std::fs::read_to_string("crates/dlabs-legacy/ownership.toml").unwrap_or_else(|_| {
            std::fs::read_to_string("../../crates/dlabs-legacy/ownership.toml").unwrap_or_default()
        });
    let ownership = Arc::new(OwnershipMap::from_toml_str(&ownership_content).unwrap_or_default());
    let forwarder = Arc::new(LegacyForwarder::new(8000));

    let state = dlabs_http::router::AppState::new(forwarder, ownership, 8000, Vec::new())
        .with_workspace_root(workspace_root.clone())
        .with_plugin_manager(manager);

    let app = dlabs_http::router::create_app(state);
    (app, temp_dir, pool)
}

#[tokio::test]
async fn test_catalog_listing_and_inbound() {
    let (app, _temp, pool) = setup_dmarket_app().await;

    // 1. Initial catalog: empty
    let req = Request::builder()
        .uri("/api/plugins/dmarket/catalog")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["catalog_settling"], false);
    assert_eq!(val["product_verified"], false);
    assert!(val["products"].as_array().unwrap().is_empty());

    // 2. Insert valid product and offer into database
    sqlx::query(
        "INSERT INTO dmarket_catalog_products (
            content_hash, schema_version, network_id, product_id, display_name, description,
            available_kinds, allowed_terms_days, min_kernel, max_kernel, terms_version,
            terms_hash, status, catalog_version, published_at, publisher_cert_id, signature,
            verify_status, missing_refs, created_at, updated_at
        ) VALUES (
            'hash-prod-1', 1, 'dlabsos-production-v1', 'dlabsos-core', 'DLabsOS Core', 'Core OS',
            '[\"lifetime\",\"subscription\"]', '[30,365]', '0.0.0', NULL, 'v1',
            'aabbcc', 'active', 1, 1000, 'pub-cert-1', 'sig-1', 'valid', NULL, '2026-01-01', '2026-01-01'
        )",
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO dmarket_catalog_offers (
            content_hash, schema_version, network_id, offer_id, seller_signer_pubkey,
            seller_cert_id, signer_endpoint_binding_hash, seller_endpoint_id,
            seller_encryption_pubkey, product_id, kind, term_days, currency, amount_minor,
            valid_from, valid_until, note, signature, signer_endpoint_binding_json,
            verify_status, missing_refs, created_at, updated_at
        ) VALUES (
            'hash-off-1', 1, 'dlabsos-production-v1', 'offer-1', 'pubkey-seller',
            'seller-cert-1', 'bindhash-1', 'seller-endpoint-1', 'seller-enc-1',
            'dlabsos-core', 'lifetime', NULL, 'IDR', 15000000, 1000, 2000000000, 'Special deal',
            'sig-off-1', '{\"binding\":1}', 'valid', NULL, '2026-01-01', '2026-01-01'
        )",
    )
    .execute(&pool)
    .await
    .unwrap();

    // 3. Query catalog again
    let req = Request::builder()
        .uri("/api/plugins/dmarket/catalog")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    let prods = val["products"].as_array().unwrap();
    assert_eq!(prods.len(), 1);
    assert_eq!(prods[0]["product"]["product_id"], "dlabsos-core");
    assert_eq!(prods[0]["offers"].as_array().unwrap().len(), 1);
    assert_eq!(val["product_verified"], true);
    assert_eq!(val["product"]["product_id"], "dlabsos-core");
    assert_eq!(val["offers"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn test_orders_full_lifecycle() {
    let (app, _temp, pool) = setup_dmarket_app().await;

    // Seed product and offer
    sqlx::query(
        "INSERT INTO dmarket_catalog_products (
            content_hash, schema_version, network_id, product_id, display_name, description,
            available_kinds, allowed_terms_days, min_kernel, max_kernel, terms_version,
            terms_hash, status, catalog_version, published_at, publisher_cert_id, signature,
            verify_status, missing_refs, created_at, updated_at
        ) VALUES (
            'hash-prod-1', 1, 'dlabsos-production-v1', 'dlabsos-core', 'DLabsOS Core', 'Core OS',
            '[\"lifetime\",\"subscription\"]', '[30,365]', '0.0.0', NULL, 'v1',
            'aabbcc', 'active', 1, 1000, 'pub-cert-1', 'sig-1', 'valid', NULL, '2026-01-01', '2026-01-01'
        )",
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO dmarket_catalog_offers (
            content_hash, schema_version, network_id, offer_id, seller_signer_pubkey,
            seller_cert_id, signer_endpoint_binding_hash, seller_endpoint_id,
            seller_encryption_pubkey, product_id, kind, term_days, currency, amount_minor,
            valid_from, valid_until, note, signature, signer_endpoint_binding_json,
            verify_status, missing_refs, created_at, updated_at
        ) VALUES (
            'hash-off-1', 1, 'dlabsos-production-v1', 'offer-order-test', 'pubkey-seller',
            'seller-cert-1', 'bindhash-1', 'seller-endpoint-1', 'seller-enc-1',
            'dlabsos-core', 'lifetime', NULL, 'IDR', 15000000, 1000, 2000000000, 'Special deal',
            'sig-off-1', '{\"binding\":1}', 'valid', NULL, '2026-01-01', '2026-01-01'
        )",
    )
    .execute(&pool)
    .await
    .unwrap();

    // 1. Order with short passphrase -> 422
    let req = Request::builder()
        .uri("/api/plugins/dmarket/orders")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({
            "offer_id": "offer-order-test",
            "passphrase": "short"
        }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 2. Order with valid passphrase -> 201 Created
    let req = Request::builder()
        .uri("/api/plugins/dmarket/orders")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({
            "offer_id": "offer-order-test",
            "requested_term_days": 30,
            "buyer_note": "Please expedite",
            "passphrase": "very-secure-passphrase-buyer-1234"
        }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["status"], "requested");
    let order_id = val["order_id"].as_str().unwrap().to_string();

    // 3. List orders
    let req = Request::builder()
        .uri("/api/plugins/dmarket/orders")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    let orders = val["orders"].as_array().unwrap();
    assert_eq!(orders.len(), 1);
    assert_eq!(orders[0]["order_id"], order_id);

    // 4. Report payment with missing transfer ref -> 422
    let req = Request::builder()
        .uri(format!("/api/plugins/dmarket/orders/{}/report-payment", order_id))
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({
            "amount_claimed": 15000000,
            "passphrase": "very-secure-passphrase-buyer-1234"
        }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 5. Report payment with valid data -> 200 OK
    let req = Request::builder()
        .uri(format!("/api/plugins/dmarket/orders/{}/report-payment", order_id))
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({
            "transfer_reference": "TRF-987654321",
            "amount_claimed": 15000000,
            "passphrase": "very-secure-passphrase-buyer-1234"
        }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["status"], "payment_reported");

    // 6. Create second order and cancel it
    let req = Request::builder()
        .uri("/api/plugins/dmarket/orders")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({
            "offer_id": "offer-order-test",
            "passphrase": "very-secure-passphrase-buyer-1234"
        }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    let order_id_2 = val["order_id"].as_str().unwrap().to_string();

    let req = Request::builder()
        .uri(format!("/api/plugins/dmarket/orders/{}/cancel", order_id_2))
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({
            "reason_code": "buyer_cancelled",
            "note": "Changed my mind"
        }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["status"], "cancelled");
}

#[tokio::test]
async fn test_licenses_and_packages_routes() {
    let (app, _temp, pool) = setup_dmarket_app().await;

    // 1. Initial licenses empty
    let req = Request::builder()
        .uri("/api/plugins/dmarket/licenses")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert!(val["licenses"].as_array().unwrap().is_empty());

    // 2. Insert license into vault
    sqlx::query(
        "INSERT INTO license_bundle_vault (license_commitment, license_id, payload, created_at, updated_at)
        VALUES ('comm-1', 'lic-1', '{\"license_id\":\"lic-1\",\"status\":\"active\"}', '2026-01-01', '2026-01-01')",
    )
    .execute(&pool)
    .await
    .unwrap();

    let req = Request::builder()
        .uri("/api/plugins/dmarket/licenses")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    let lics = val["licenses"].as_array().unwrap();
    assert_eq!(lics.len(), 1);
    assert_eq!(lics[0]["license_id"], "lic-1");

    // 3. Initial packages empty
    let req = Request::builder()
        .uri("/api/plugins/dmarket/packages")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert!(val["packages"].as_array().unwrap().is_empty());

    // 4. Insert release
    sqlx::query(
        "INSERT INTO dmarket_package_releases (
            content_hash, schema_version, network_id, release_id, product_id, version,
            artifact_hash, artifact_size, artifact_format, platform, min_kernel, max_kernel,
            manifest_hash, source_protection, release_signer_cert_id, issued_at, signature,
            verify_status, missing_refs, created_at, updated_at
        ) VALUES (
            'hash-rel-1', 1, 'dlabsos-production-v1', 'rel-1', 'dlabsos-core', '1.0.0',
            'art-hash-1', 1024, 'dlabsos-package-v2', 'any', '1.0.0', NULL,
            'man-hash-1', 'open', 'signer-cert-1', 1000, 'sig-rel-1',
            'valid', NULL, '2026-01-01', '2026-01-01'
        )",
    )
    .execute(&pool)
    .await
    .unwrap();

    // 5. Show package release
    let req = Request::builder()
        .uri("/api/plugins/dmarket/packages/rel-1")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["release"]["release_id"], "rel-1");
    assert_eq!(val["release"]["version"], "1.0.0");

    // 6. Fetch package release
    let req = Request::builder()
        .uri("/api/plugins/dmarket/packages/rel-1/fetch")
        .method("POST")
        .header("x-dlabsos-request", "1")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["state"], "verified");

    // 7. Install package release
    let req = Request::builder()
        .uri("/api/plugins/dmarket/packages/rel-1/install")
        .method("POST")
        .header("x-dlabsos-request", "1")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["ok"], true);
    assert_eq!(val["slug"], "dlabsos-core");
    assert_eq!(val["version"], "1.0.0");

    // 8. Rebuild packages cache
    let req = Request::builder()
        .uri("/api/plugins/dmarket/packages/rebuild")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["state"], "idle");

    // 9. Inbound hook
    let req = Request::builder()
        .uri("/api/plugins/dmarket/inbound")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({ "type": "ping" }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}
