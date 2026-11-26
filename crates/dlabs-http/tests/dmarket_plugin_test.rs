#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use base64::Engine;
use dlabs_db::DbPool;
use dlabs_keyvault::{
    FailedAttemptTracker, HotKeyVault, KeyVaultPaths, MachineIdResolver,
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

struct TestFixture {
    app: axum::Router,
    state: dlabs_http::router::AppState,
    manager: Arc<PluginHostManager>,
    p2p_node: Option<Arc<P2pHandle>>,
    _core_pool: sqlx::SqlitePool,
    dmarket_pool: sqlx::SqlitePool,
    seller_endpoint_id: String,
    _temp: tempfile::TempDir,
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
    let temp_dir = tempfile::tempdir().expect("create tempdir");
    let workspace_root = temp_dir.path().to_path_buf();
    let storage_dir = workspace_root.join("storage");
    let packages_dir = workspace_root.join("packages");

    // Ensure storage and package directories exist
    std::fs::create_dir_all(storage_dir.join("dlabs-os")).expect("create storage dir");
    std::fs::create_dir_all(packages_dir.join("dmarket")).expect("create package dir");

    // Seed the buyer key in KeyVault
    let envelope_path = KeyVaultPaths::envelope(&storage_dir, "buyer");
    let attempts_path = KeyVaultPaths::attempts(&storage_dir, "buyer");
    std::fs::create_dir_all(envelope_path.parent().unwrap()).unwrap();
    let vault = HotKeyVault::new(
        "buyer",
        dlabs_licensing::domain_separation::NETWORK_ID,
        envelope_path,
        Arc::from(MachineIdResolver::detect()),
        FailedAttemptTracker::new(attempts_path),
    );
    vault.generate(BUYER_PASSPHRASE).expect("generate buyer key");

    // Initialize core database and run migrations
    let core_db_path = temp_dir.path().join("core.sqlite");
    let core_db_pool = DbPool::connect(&core_db_path).await.expect("connect core db");
    dlabs_db::migrate(&core_db_pool).await.expect("migrate core db");

    let engine = Arc::new(HostEngine::new().expect("create host engine"));
    let cache = Arc::new(CompileCache::new(workspace_root.join("cache")));

    let roots = dlabs_config::PackageRoots::new(&packages_dir, &packages_dir);
    let license_resolver = Arc::new(RwLock::new(Some(
        dlabs_http::licensing_routes::package_license_resolver(core_db_pool.clone(), roots),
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
    let dmarket_pool = package_opt
        .as_ref()
        .and_then(|pkg| pkg.db_pool.clone())
        .expect("dmarket db pool");

    sqlx::raw_sql(baseline_sql)
        .execute(&dmarket_pool)
        .await
        .expect("run dmarket baseline migration");

    let mut state = dlabs_http::router::AppState::new()
        .with_workspace_root(workspace_root.clone())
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
        _core_pool: core_db_pool.inner().clone(),
        dmarket_pool,
        seller_endpoint_id,
        _temp: temp_dir,
    }
}

#[tokio::test]
async fn test_node_without_enc_pubkey_returns_409() {
    let f = setup_dmarket_fixture(false).await;

    let req = Request::builder()
        .uri("/api/plugins/dmarket/orders")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "offer_id": "offer-test",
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

    // Seed verified product and offer into DMarket DB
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
    .execute(&f.dmarket_pool)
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
            'seller-cert-1', 'bindhash-1', $1, 'seller-enc-1',
            'dlabsos-core', 'lifetime', NULL, 'IDR', 15000000, 1000, 2000000000, 'Special deal',
            'sig-off-1', '{\"binding\":1}', 'valid', NULL, '2026-01-01', '2026-01-01'
        )",
    )
    .bind(&f.seller_endpoint_id)
    .execute(&f.dmarket_pool)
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
    let resp = f.app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 2. Order with wrong passphrase (cannot unlock buyer key) -> 422
    let req = Request::builder()
        .uri("/api/plugins/dmarket/orders")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({
            "offer_id": "offer-order-test",
            "passphrase": "wrong-horse-battery-staple-wrong"
        }).to_string()))
        .unwrap();
    let resp = f.app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["key"], "dmarket::errors.buyer_key");

    // 3. Order with valid passphrase -> 201 Created
    let req = Request::builder()
        .uri("/api/plugins/dmarket/orders")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({
            "offer_id": "offer-order-test",
            "requested_term_days": 30,
            "buyer_note": "Please expedite",
            "passphrase": BUYER_PASSPHRASE
        }).to_string()))
        .unwrap();
    let resp = f.app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    if status != StatusCode::CREATED {
        eprintln!("ORDER CREATION FAILED: status={}, body={}", status, String::from_utf8_lossy(&body));
    }
    assert_eq!(status, StatusCode::CREATED);
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["status"], "submitted");
    let order_id = val["order_id"].as_str().unwrap().to_string();

    // 4. List orders
    let req = Request::builder()
        .uri("/api/plugins/dmarket/orders")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = f.app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    if status != StatusCode::OK {
        eprintln!("UNVERIFIED INBOUND FAILED: status={}, body={}", status, String::from_utf8_lossy(&body));
    }
    assert_eq!(status, StatusCode::OK);
    let val: Value = serde_json::from_slice(&body).unwrap();
    let orders = val["orders"].as_array().unwrap();
    assert_eq!(orders.len(), 1);
    assert_eq!(orders[0]["order_id"], order_id);

    // 5. Update order to accepted (seller acceptance) before reporting payment
    sqlx::query("UPDATE dmarket_orders SET status = 'accepted' WHERE order_id = ?")
        .bind(&order_id)
        .execute(&f.dmarket_pool)
        .await
        .unwrap();

    // 6. Report payment with wrong passphrase -> 422
    let req = Request::builder()
        .uri(format!("/api/plugins/dmarket/orders/{order_id}/report-payment"))
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({
            "transfer_reference": "TRF-12345",
            "amount_claimed": 15000000,
            "passphrase": "wrong-horse-battery-staple-wrong"
        }).to_string()))
        .unwrap();
    let resp = f.app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 7. Report payment with valid passphrase -> 200 OK
    let req = Request::builder()
        .uri(format!("/api/plugins/dmarket/orders/{order_id}/report-payment"))
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({
            "transfer_reference": "TRF-987654321",
            "amount_claimed": 15000000,
            "passphrase": BUYER_PASSPHRASE
        }).to_string()))
        .unwrap();
    let resp = f.app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    if status != StatusCode::OK {
        eprintln!("UNVERIFIED INBOUND FAILED: status={}, body={}", status, String::from_utf8_lossy(&body));
    }
    assert_eq!(status, StatusCode::OK);
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["status"], "payment_reported");

    // 7. Create second order and cancel it
    let req = Request::builder()
        .uri("/api/plugins/dmarket/orders")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({
            "offer_id": "offer-order-test",
            "passphrase": BUYER_PASSPHRASE
        }).to_string()))
        .unwrap();
    let resp = f.app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    let order_id_2 = val["order_id"].as_str().unwrap().to_string();

    let req = Request::builder()
        .uri(format!("/api/plugins/dmarket/orders/{order_id_2}/cancel"))
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({
            "reason_code": "buyer_cancelled",
            "note": "Changed my mind"
        }).to_string()))
        .unwrap();
    let resp = f.app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    if status != StatusCode::OK {
        eprintln!("UNVERIFIED INBOUND FAILED: status={}, body={}", status, String::from_utf8_lossy(&body));
    }
    assert_eq!(status, StatusCode::OK);
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["status"], "cancelled");
}

#[tokio::test]
async fn test_catalog_inbound_verification_and_feed_forwarding() {
    let f = setup_dmarket_fixture(true).await;

    // 1. Initial catalog: empty
    let req = Request::builder()
        .uri("/api/plugins/dmarket/catalog")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = f.app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    if status != StatusCode::OK {
        eprintln!("UNVERIFIED INBOUND FAILED: status={}, body={}", status, String::from_utf8_lossy(&body));
    }
    assert_eq!(status, StatusCode::OK);
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["catalog_settling"], false);
    assert_eq!(val["product_verified"], false);
    assert!(val["products"].as_array().unwrap().is_empty());

    // 2. Inbound with unknown format -> 422
    let req = Request::builder()
        .uri("/api/plugins/dmarket/inbound")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({ "type": "ping" }).to_string()))
        .unwrap();
    let resp = f.app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["key"], "dmarket::errors.inbound_unknown");

    // 3. Inbound unverified product definition (publisher cert has not arrived) -> 202 Quarantined
    let unverified_prod = json!({
        "kind": "product-definition",
        "data": {
            "schema_version": 1,
            "network_id": "dlabsos-production-v1",
            "product_id": "dlabsos-unverified",
            "display_name": "Unverified App",
            "description": "Waiting for cert",
            "available_kinds": ["lifetime"],
            "allowed_terms_days": [30],
            "compatibility": { "min_kernel": "0.0.0", "max_kernel": null },
            "terms_version": "v1",
            "terms_hash": "aabbcc",
            "status": "active",
            "catalog_version": 1,
            "published_at": 1000,
            "publisher_cert_id": "missing-publisher-cert-id",
            "signature": "sig-unverified"
        }
    });
    let req = Request::builder()
        .uri("/api/plugins/dmarket/inbound")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(unverified_prod.to_string()))
        .unwrap();
    let resp = f.app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    if status != StatusCode::OK {
        eprintln!("UNVERIFIED INBOUND FAILED: status={}, body={}", status, String::from_utf8_lossy(&body));
    }
    assert_eq!(status, StatusCode::OK);
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["outcome"], "quarantined");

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
    let req = Request::builder()
        .uri("/api/plugins/dmarket/inbound")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(invalid_prod.to_string()))
        .unwrap();
    let resp = f.app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 5. U1.4: Feed grant stays separate from mailbox grant, and live P2pInbound subscribes/catches up & retries feeds
    let mailbox_for_feed_app = json!({
        "type": "mailbox",
        "app": "dmarket-catalog",
        "id": "mb-should-not-deliver",
        "payload": "e30=",
        "sender": "peer-a"
    });
    assert_eq!(f.manager.mailbox_owners("dmarket-catalog").await.len(), 0);
    assert_eq!(f.manager.dispatch_p2p_frame(&mailbox_for_feed_app).await.unwrap(), 0);

    // Real live P2pInbound + P2pHandle path:
    // Appending a catalog product onto the node's feed before P2pInbound boots triggers feed_subscribe + catch-up in drain().
    let feed_id = dlabs_licensing::canonical::Canonical::sha256_hex(b"dlabsos-dmarket-catalog-v1:dlabsos-production-v1");
    let feed_product = json!({
        "kind": "product-definition",
        "data": {
            "schema_version": 1,
            "network_id": "dlabsos-production-v1",
            "product_id": "dlabsos-feed-forwarded",
            "display_name": "Feed Forwarded App",
            "description": "Arrived via feed frame",
            "available_kinds": ["lifetime"],
            "allowed_terms_days": [30],
            "compatibility": { "min_kernel": "0.0.0", "max_kernel": null },
            "terms_version": "v1",
            "terms_hash": "aabbcc",
            "status": "active",
            "catalog_version": 1,
            "published_at": 1000,
            "publisher_cert_id": "feed-publisher-cert-id",
            "signature": "sig-feed"
        }
    });
    let node = f.p2p_node.as_ref().expect("p2p handle required").clone();
    node.feed_append("dmarket-catalog", &feed_id, feed_product.to_string().as_bytes(), &[])
        .await
        .expect("append product to feed");

    let mut inbound = dlabs_http::plugin_runtime::P2pInbound::new(f.state.clone(), f.manager.clone(), node.clone());
    inbound.drain().await;

    let row: (String, String) = sqlx::query_as("SELECT product_id, verify_status FROM dmarket_catalog_products WHERE product_id = 'dlabsos-feed-forwarded'")
        .fetch_one(&f.dmarket_pool)
        .await
        .expect("find caught-up feed product in dmarket db");
    assert_eq!(row.0, "dlabsos-feed-forwarded");
    assert_eq!(row.1, "quarantined");

    // Failed feed dispatch returns false, queues for retry, and succeeds when recovered on drain().
    let retry_product = json!({
        "kind": "product-definition",
        "data": {
            "schema_version": 1,
            "network_id": "dlabsos-production-v1",
            "product_id": "dlabsos-feed-retry",
            "display_name": "Feed Retry App",
            "description": "Retried via drain",
            "available_kinds": ["lifetime"],
            "allowed_terms_days": [30],
            "compatibility": { "min_kernel": "0.0.0", "max_kernel": null },
            "terms_version": "v1",
            "terms_hash": "112233",
            "status": "active",
            "catalog_version": 1,
            "published_at": 1002,
            "publisher_cert_id": "feed-publisher-cert-id",
            "signature": "sig-feed-retry"
        }
    });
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
    let retried: (String,) = sqlx::query_as("SELECT product_id FROM dmarket_catalog_products WHERE product_id = 'dlabsos-feed-retry'")
        .fetch_one(&f.dmarket_pool)
        .await
        .expect("retry feed product must land after drain");
    assert_eq!(retried.0, "dlabsos-feed-retry");

    // Live P2pInbound::run receives live feed_append broadcasts on subscribe_events().
    let inbound_task = tokio::spawn(inbound.run());
    let live_product = json!({
        "kind": "product-definition",
        "data": {
            "schema_version": 1,
            "network_id": "dlabsos-production-v1",
            "product_id": "dlabsos-feed-live",
            "display_name": "Feed Live App",
            "description": "Arrived via live stream",
            "available_kinds": ["lifetime"],
            "allowed_terms_days": [30],
            "compatibility": { "min_kernel": "0.0.0", "max_kernel": null },
            "terms_version": "v1",
            "terms_hash": "ddeeff",
            "status": "active",
            "catalog_version": 1,
            "published_at": 1001,
            "publisher_cert_id": "feed-publisher-cert-id",
            "signature": "sig-feed-2"
        }
    });
    node.feed_append("dmarket-catalog", &feed_id, live_product.to_string().as_bytes(), &[])
        .await
        .expect("append live product to feed");

    let mut delivered = false;
    for _ in 0..40 {
        let found: Option<(String,)> = sqlx::query_as(
            "SELECT product_id FROM dmarket_catalog_products WHERE product_id = 'dlabsos-feed-live'",
        )
        .fetch_optional(&f.dmarket_pool)
        .await
        .unwrap();
        if found.is_some() {
            delivered = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    inbound_task.abort();
    assert!(delivered, "live P2pInbound loop must forward live feed frames to DMarket");
}

#[tokio::test]
async fn test_licenses_and_packages_routes() {
    let f = setup_dmarket_fixture(true).await;

    // 1. Initial licenses overview from host licensing
    let req = Request::builder()
        .uri("/api/plugins/dmarket/licenses")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = f.app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    if status != StatusCode::OK {
        eprintln!("UNVERIFIED INBOUND FAILED: status={}, body={}", status, String::from_utf8_lossy(&body));
    }
    assert_eq!(status, StatusCode::OK);
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert!(val.get("licenses").is_some());

    // 2. Initial packages empty
    let req = Request::builder()
        .uri("/api/plugins/dmarket/packages")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = f.app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    if status != StatusCode::OK {
        eprintln!("UNVERIFIED INBOUND FAILED: status={}, body={}", status, String::from_utf8_lossy(&body));
    }
    assert_eq!(status, StatusCode::OK);
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert!(val["packages"].as_array().unwrap().is_empty());

    // 3. Insert release into dmarket DB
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
    .execute(&f.dmarket_pool)
    .await
    .unwrap();

    // 4. Show package release
    let req = Request::builder()
        .uri("/api/plugins/dmarket/packages/rel-1")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = f.app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    if status != StatusCode::OK {
        eprintln!("UNVERIFIED INBOUND FAILED: status={}, body={}", status, String::from_utf8_lossy(&body));
    }
    assert_eq!(status, StatusCode::OK);
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["release"]["release_id"], "rel-1");
    assert_eq!(val["release"]["version"], "1.0.0");

    // 5. Rebuild packages cache
    let req = Request::builder()
        .uri("/api/plugins/dmarket/packages/rebuild")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = f.app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    if status != StatusCode::OK {
        eprintln!("UNVERIFIED INBOUND FAILED: status={}, body={}", status, String::from_utf8_lossy(&body));
    }
    assert_eq!(status, StatusCode::OK);
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["state"], "idle");
}

#[tokio::test]
async fn test_blob_pin_sync_preserves_dmarket_artifacts_and_refuses_prune_on_source_error() {
    let f = setup_dmarket_fixture(true).await;
    let p2p = f.p2p_node.as_ref().unwrap();
    let incoming_dir = f._temp.path().join("p2p/incoming");
    std::fs::create_dir_all(&incoming_dir).unwrap();

    let rel_hash = "11".repeat(32);
    let withdrawn_hash = "22".repeat(32);
    let proof_hash = "33".repeat(32);
    let orphan_hash = "44".repeat(32);

    for hash in [&rel_hash, &withdrawn_hash, &proof_hash, &orphan_hash] {
        std::fs::write(incoming_dir.join(hash), b"blob-bytes").unwrap();
        assert!(p2p.blob_pin(hash, true).unwrap());
    }

    // Valid release, withdrawn release, and an order carrying a payment-proof blob id.
    sqlx::query(
        "INSERT INTO dmarket_package_releases (
            content_hash, schema_version, network_id, release_id, product_id, version,
            artifact_hash, artifact_size, artifact_format, platform, min_kernel, max_kernel,
            manifest_hash, source_protection, release_signer_cert_id, issued_at, signature,
            verify_status, missing_refs, created_at, updated_at
        ) VALUES
        ('ch-rel-valid', 1, 'dlabsos-production-v1', 'rel-valid', 'dlabsos-core', '1.0.0', ?, 10, 'dlabsos-package-v2', 'any', '1.0.0', NULL, 'mh-1', 'none', 'cert-1', 1000, 'sig-1', 'valid', NULL, '2026-01-01', '2026-01-01'),
        ('ch-rel-withdrawn', 1, 'dlabsos-production-v1', 'rel-withdrawn', 'dlabsos-core', '0.9.0', ?, 10, 'dlabsos-package-v2', 'any', '1.0.0', NULL, 'mh-2', 'none', 'cert-1', 900, 'sig-2', 'valid', NULL, '2026-01-01', '2026-01-01')",
    )
    .bind(&rel_hash)
    .bind(&withdrawn_hash)
    .execute(&f.dmarket_pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO dmarket_package_withdrawals (
            content_hash, schema_version, network_id, withdrawal_id, release_id,
            reason_code, issued_at, release_signer_cert_id, signature, verify_status,
            missing_refs, created_at, updated_at
        ) VALUES ('ch-wd-1', 1, 'dlabsos-production-v1', 'wd-1', 'rel-withdrawn', 'recalled', 1100, 'cert-1', 'sig-wd', 'valid', NULL, '2026-01-01', '2026-01-01')",
    )
    .execute(&f.dmarket_pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO dmarket_orders (
            order_id, role, vertical, status, request_json, payment_reported_json, created_at, updated_at
        ) VALUES ('ord-proof-1', 'buyer', 'license', 'payment_reported', '{}', ?, '2026-01-01', '2026-01-01')",
    )
    .bind(json!({ "proof_blob_id": proof_hash }).to_string())
    .execute(&f.dmarket_pool)
    .await
    .unwrap();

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
