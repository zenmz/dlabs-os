#![allow(clippy::unwrap_used)]

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use dlabs_http::sdk::notify;
use dlabs_http::{AppState, create_app};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use tower::ServiceExt;

struct Harness {
    app: Router,
    state: AppState,
    db: dlabs_db::TestDatabase,
    _root: tempfile::TempDir,
}

fn manifest(root: &Path, dir: &str, manifest: Value) {
    std::fs::create_dir_all(root.join(dir)).unwrap();
    std::fs::write(root.join(dir).join("manifest.json"), manifest.to_string()).unwrap();
}

async fn harness(manifests: &[(&str, Value)]) -> Harness {
    let root = tempfile::tempdir().unwrap();
    for (dir, m) in manifests {
        manifest(root.path(), dir, m.clone());
    }
    let db = dlabs_db::TestDatabase::create("", None).await.unwrap();
    dlabs_db::migrate(db.pool()).await.unwrap();
    let mut config = dlabs_config::Config::for_data_dir(root.path().to_path_buf());
    config.realtime.app_id = String::new();
    config.workspace_root = root.path().to_path_buf();
    let state = AppState::new()
        .with_config(Arc::new(config))
        .with_db_pool(db.pool().clone())
        .with_event_bus(Arc::new(dlabs_events::EventBus::new(64)));
    Harness { app: create_app(state.clone()), state, db, _root: root }
}

impl Harness {
    async fn call(&self, method: Method, path: &str, body: Option<Value>, package: Option<&str>) -> (StatusCode, Value) {
        let mut req = Request::builder()
            .method(method)
            .uri(format!("/api/sdk/v1/{path}"))
            .header("x-dlabsos-request", "1")
            .header("content-type", "application/json");
        if let Some(slug) = package {
            req = req.header("x-dlabsos-package", slug);
        }
        let body = body.map_or_else(Body::empty, |b| Body::from(b.to_string()));
        let response = self.app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    async fn get(&self, path: &str, package: Option<&str>) -> (StatusCode, Value) {
        self.call(Method::GET, path, None, package).await
    }

    async fn post(&self, path: &str, body: Value, package: Option<&str>) -> (StatusCode, Value) {
        self.call(Method::POST, path, Some(body), package).await
    }

    async fn put(&self, path: &str, body: Value, package: Option<&str>) -> (StatusCode, Value) {
        self.call(Method::PUT, path, Some(body), package).await
    }

    async fn column(&self, sql: &str) -> Vec<Option<String>> {
        sqlx::query_scalar(sql).fetch_all(self.db.pool().inner()).await.unwrap()
    }
}

fn api_manifests() -> Vec<(&'static str, Value)> {
    vec![
        ("plugins/Scoped", json!({ "slug": "scoped", "name": "Scoped", "sdk": "^1.0", "permissions": ["p2p.contacts"], "secret": "x" })),
        ("plugins/Legacy", json!({ "slug": "legacy", "name": "Legacy" })),
        ("widgets/Bare", json!({ "slug": "bare", "name": "Bare", "sdk": "^1.0", "surfaces": [{ "id": "b", "kind": "rail", "order": 1 }] })),
    ]
}

#[tokio::test]
async fn identity_reports_versions_and_the_caller() {
    let h = harness(&api_manifests()).await;
    let (status, body) = h.get("identity", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["sdk_version"], dlabs_plugin_host::sdk::SDK_VERSION);
    assert_eq!(body["kernel_version"], "1.9.0");
    assert_eq!(body["caller"], Value::Null);

    let (_, body) = h.get("identity", Some("scoped")).await;
    assert_eq!(body["caller"], json!({ "slug": "scoped", "legacy": false, "capabilities": ["p2p.contacts"] }));
}

#[tokio::test]
async fn unknown_package_is_refused() {
    let h = harness(&api_manifests()).await;
    let (status, body) = h.get("identity", Some("ghost")).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["key"], "sdk.package_unknown");
    assert_eq!(body["message"], "Unknown package \"ghost\".");
}

#[tokio::test]
async fn settings_belong_to_the_calling_package() {
    let h = harness(&api_manifests()).await;
    let (status, body) = h.put("settings/theme.mode", json!({ "value": { "dark": true } }), Some("scoped")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["value"], json!({ "dark": true }));

    assert_eq!(h.get("settings/theme.mode", Some("scoped")).await.1["value"], json!({ "dark": true }));
    assert_eq!(h.get("settings/theme.mode", Some("legacy")).await.1["value"], Value::Null);
    let stored = h.column("SELECT value FROM settings WHERE key = 'pkg:scoped:theme.mode'").await;
    assert_eq!(serde_json::from_str::<Value>(stored[0].as_deref().unwrap()).unwrap(), json!({ "dark": true }));

    let (status, _) = h.call(Method::DELETE, "settings/theme.mode", Some(json!({})), Some("scoped")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(h.get("settings/theme.mode", Some("scoped")).await.1["value"], Value::Null);
}

#[tokio::test]
async fn settings_keep_strings_exactly() {
    let h = harness(&api_manifests()).await;
    let value = json!({ "padded": "  x  ", "empty": "", "list": [" a ", ""] });
    assert_eq!(h.put("settings/raw", json!({ "value": value }), Some("scoped")).await.1["value"], value);
    assert_eq!(h.put("settings/blank", json!({ "value": "" }), Some("scoped")).await.1["value"], "");
    assert_eq!(h.get("settings/raw", Some("scoped")).await.1["value"], value);
}

#[tokio::test]
async fn settings_validate_key_size_and_caller() {
    let h = harness(&api_manifests()).await;
    let (status, body) = h.get("settings/Bad%20Key", Some("scoped")).await;
    assert_eq!((status, body["key"].clone()), (StatusCode::UNPROCESSABLE_ENTITY, json!("sdk.setting_key_invalid")));
    let (status, body) = h.put("settings/big", json!({ "value": "x".repeat(70000) }), Some("scoped")).await;
    assert_eq!((status, body["key"].clone()), (StatusCode::UNPROCESSABLE_ENTITY, json!("sdk.setting_too_large")));
    assert_eq!(body["params"]["max"], 65536);
    let (status, body) = h.get("settings/k", None).await;
    assert_eq!((status, body["key"].clone()), (StatusCode::UNPROCESSABLE_ENTITY, json!("sdk.package_required")));
    assert_eq!(body["params"], json!([]));
    let (status, body) = h.put("settings/k", json!({}), Some("scoped")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(body["errors"]["value"].is_array());
}

#[tokio::test]
async fn packages_expose_public_fields_only() {
    let h = harness(&api_manifests()).await;
    let (status, body) = h.get("packages/scoped", Some("bare")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["kind"], "plugin");
    assert_eq!(body["permissions"], json!(["p2p.contacts"]));
    assert_eq!(body["protected"], false);
    assert!(body.get("secret").is_none());

    assert_eq!(h.get("packages/bare", None).await.1["surfaces"], json!([{ "id": "b", "kind": "rail" }]));
    assert_eq!(h.get("packages", None).await.1.as_array().unwrap().len(), 3);
    let (status, body) = h.get("packages/ghost", None).await;
    assert_eq!((status, body["key"].clone()), (StatusCode::NOT_FOUND, json!("sdk.package_unknown")));
}

#[tokio::test]
async fn capabilities_gate_contacts_and_appearance() {
    let h = harness(&api_manifests()).await;
    let (status, body) = h.get("p2p/contacts", Some("bare")).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["key"], "sdk.capability_missing");
    assert_eq!(body["params"], json!({ "slug": "bare", "capability": "p2p.contacts" }));

    assert_eq!(h.get("p2p/contacts", Some("scoped")).await.0, StatusCode::OK);
    assert_eq!(h.get("p2p/contacts", Some("legacy")).await.0, StatusCode::OK);
    assert_eq!(h.get("p2p/contacts", None).await.0, StatusCode::OK);

    let (status, body) = h.call(Method::DELETE, &format!("p2p/contacts/{}", "b".repeat(64)), None, Some("scoped")).await;
    assert_eq!((status, body["params"]["capability"].clone()), (StatusCode::FORBIDDEN, json!("p2p.contacts.write")));
    let (status, body) = h.post("p2p/contacts", json!({ "endpoint_id": "c".repeat(64) }), Some("scoped")).await;
    assert_eq!((status, body["params"]["capability"].clone()), (StatusCode::FORBIDDEN, json!("p2p.contacts.write")));
    let (status, body) = h.put("appearance/skin", json!({ "skin": "default" }), Some("scoped")).await;
    assert_eq!((status, body["params"]["capability"].clone()), (StatusCode::FORBIDDEN, json!("appearance.write")));
}

fn notify_manifests() -> Vec<(&'static str, Value)> {
    vec![
        ("plugins/Sender", json!({ "slug": "sender", "name": "sender", "sdk": "^1.0" })),
        ("plugins/Center", json!({ "slug": "center", "name": "center", "sdk": "^1.0", "permissions": ["notifications.manage"] })),
    ]
}

#[tokio::test]
async fn the_source_is_the_caller_not_the_body() {
    let h = harness(&notify_manifests()).await;
    let (status, body) = h.post("notifications", json!({ "kind": "ping", "title": "Hi", "source": "dchat" }), Some("sender")).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(body["created"], true);
    assert_eq!(h.post("notifications", json!({ "kind": "ping", "title": "Kernel" }), None).await.0, StatusCode::CREATED);
    let sources = h.column("SELECT source FROM sdk_notifications ORDER BY source").await;
    assert_eq!(sources, [Some("kernel".to_string()), Some("sender".to_string())]);
}

#[tokio::test]
async fn duplicate_send_reports_not_created_and_validation_fails_loudly() {
    let h = harness(&notify_manifests()).await;
    let n = json!({ "kind": "k", "title": "a", "dedupe_key": "x" });
    assert_eq!(h.post("notifications", n.clone(), Some("sender")).await.0, StatusCode::CREATED);
    let (status, body) = h.post("notifications", n, Some("sender")).await;
    assert_eq!((status, body["created"].clone(), body["id"].clone()), (StatusCode::OK, json!(false), Value::Null));
    assert_eq!(h.post("notifications", json!({ "title": "no kind" }), Some("sender")).await.0, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn reading_and_managing_need_the_manage_capability() {
    let h = harness(&notify_manifests()).await;
    for (method, path) in [
        (Method::GET, "notifications"),
        (Method::GET, "notifications/feed"),
        (Method::GET, "notifications/unread-count"),
        (Method::POST, "notifications/read"),
        (Method::GET, "notifications/prefs"),
    ] {
        let body = Some(json!({ "all": true }));
        let (status, json) = h.call(method.clone(), path, body.clone(), Some("sender")).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}");
        assert_eq!(json["params"]["capability"], "notifications.manage");
        assert_eq!(h.call(method.clone(), path, body.clone(), Some("center")).await.0, StatusCode::OK, "{path}");
        assert_eq!(h.call(method, path, body, None).await.0, StatusCode::OK, "{path}");
    }
}

fn titles(body: &Value) -> Vec<String> {
    body["items"].as_array().unwrap().iter().map(|i| i["title"].as_str().unwrap().to_string()).collect()
}

#[tokio::test]
async fn feed_walks_forward_from_a_cursor_and_boot_returns_only_missed() {
    let h = harness(&notify_manifests()).await;
    h.post("notifications", json!({ "kind": "k", "title": "one" }), None).await;
    let (status, boot) = h.get("notifications/feed", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(titles(&boot), ["one"]);
    let first = &boot["items"][0];
    assert!(first["created_at"].as_str().unwrap().ends_with("+00:00"));
    assert_eq!(first["level"], "info");
    assert_eq!(first["priority"], "normal");

    assert_eq!(h.post("notifications/delivered", json!({ "ids": [first["id"]] }), None).await.0, StatusCode::OK);
    assert!(titles(&h.get("notifications/feed", None).await.1).is_empty());

    h.post("notifications", json!({ "kind": "k", "title": "two" }), None).await;
    let cursor = boot["cursor"].as_str().unwrap();
    let (status, next) = h.get(&format!("notifications/feed?after={cursor}"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(titles(&next).contains(&"two".to_string()));
    assert!(next["cursor"].as_str().unwrap() > cursor);
    assert_eq!(next["unread"], 2);
    assert_eq!(h.get("notifications/feed?after=short", None).await.0, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn read_delete_and_list_filters() {
    let h = harness(&notify_manifests()).await;
    h.post("notifications", json!({ "kind": "k", "title": "a" }), Some("sender")).await;
    h.post("notifications", json!({ "kind": "k", "title": "b" }), None).await;

    assert_eq!(h.post("notifications/read", json!({ "all": true, "source": "sender" }), None).await.1["count"], 1);
    assert_eq!(titles(&h.get("notifications?unread=1", None).await.1), ["b"]);
    assert_eq!(titles(&h.get("notifications?source=sender", None).await.1), ["a"]);

    assert_eq!(h.post("notifications/read", json!({}), None).await.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(h.post("notifications/read", json!({ "all": false }), None).await.0, StatusCode::UNPROCESSABLE_ENTITY);

    let b = h.column("SELECT id FROM sdk_notifications WHERE title = 'b'").await[0].clone().unwrap();
    let (status, body) = h.post("notifications/read", json!({ "ids": [b] }), None).await;
    assert_eq!((status, body["count"].clone()), (StatusCode::OK, json!(0)));
    assert_eq!(h.post("notifications/delete", json!({ "all": true }), None).await.1["count"], 0);
    assert!(h.column("SELECT id FROM sdk_notifications").await.is_empty());
}

#[tokio::test]
async fn resolve_by_group_marks_a_whole_conversation_read() {
    let h = harness(&notify_manifests()).await;
    for key in ["m1", "m2"] {
        h.post("notifications", json!({ "kind": "message", "title": key, "dedupe_key": key, "group_key": "topic-a" }), Some("sender")).await;
    }
    h.post("notifications", json!({ "kind": "message", "title": "other", "group_key": "topic-b" }), Some("sender")).await;

    assert_eq!(h.post("notifications/resolve", json!({ "group_key": "topic-a" }), Some("sender")).await.0, StatusCode::OK);
    assert_eq!(h.post("notifications/resolve", json!({}), Some("sender")).await.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(h.column("SELECT title FROM sdk_notifications WHERE read_at IS NULL").await, [Some("other".to_string())]);
}

#[tokio::test]
async fn feed_resends_recent_rows_that_landed_behind_the_cursor() {
    let h = harness(&notify_manifests()).await;
    h.post("notifications", json!({ "kind": "k", "title": "newer" }), None).await;
    let cursor = h.column("SELECT MAX(id) FROM sdk_notifications").await[0].clone().unwrap();
    sqlx::query("INSERT INTO sdk_notifications (id, source, kind, title, level, priority, created_at) VALUES ('00000000000000000000000000', 'kernel', 'k', 'late commit', 'info', 'normal', datetime('now'))")
        .execute(h.db.pool().inner())
        .await
        .unwrap();

    let (_, body) = h.get(&format!("notifications/feed?after={cursor}"), None).await;
    assert!(titles(&body).contains(&"late commit".to_string()));
    assert_eq!(body["cursor"], cursor);
}

#[tokio::test]
async fn meta_present_and_sizes_are_validated() {
    let h = harness(&notify_manifests()).await;
    let send = |meta: Value| h.post("notifications", json!({ "kind": "k", "title": "t", "meta": meta }), None);
    assert_eq!(send(json!({ "present": "loud" })).await.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(send(json!({ "blob": "x".repeat(5000) })).await.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(send(json!({ "present": "sound" })).await.0, StatusCode::CREATED);
    let id = h.column("SELECT id FROM sdk_notifications").await[0].clone().unwrap();
    assert_eq!(id, id.to_lowercase());
    assert_eq!(id.len(), 26);
}

#[tokio::test]
async fn resolve_only_touches_the_callers_rows() {
    let h = harness(&notify_manifests()).await;
    h.post("notifications", json!({ "kind": "k", "title": "a", "dedupe_key": "d" }), Some("sender")).await;
    h.post("notifications", json!({ "kind": "k", "title": "b", "dedupe_key": "d" }), Some("center")).await;
    assert_eq!(h.post("notifications/resolve", json!({ "dedupe_key": "d" }), Some("sender")).await.0, StatusCode::OK);
    assert!(h.column("SELECT read_at FROM sdk_notifications WHERE source = 'sender'").await[0].is_some());
    assert!(h.column("SELECT read_at FROM sdk_notifications WHERE source = 'center'").await[0].is_none());
}

#[tokio::test]
async fn prefs_merge_and_validate() {
    let h = harness(&notify_manifests()).await;
    let (status, body) = h
        .put(
            "notifications/prefs",
            json!({ "sound": false, "dnd": { "schedule": { "enabled": true, "from": "23:00" } }, "packages": { "dchat": { "os": false } }, "bogus": 1 }),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["sound"], false);
    assert_eq!(body["toast"], true);
    assert_eq!(body["dnd"]["allow_high"], true);
    assert_eq!(body["dnd"]["manual"], false);
    assert_eq!(body["dnd"]["schedule"], json!({ "enabled": true, "from": "23:00", "to": "07:00" }));
    assert_eq!(body["packages"]["dchat"]["os"], false);
    assert!(body.get("bogus").is_none());

    assert_eq!(h.put("notifications/prefs", json!({ "dnd": { "schedule": { "from": "25:00" } } }), None).await.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(h.put("notifications/prefs", json!({ "packages": { "dchat": { "os": true } } }), None).await.1["sound"], false);
    let (_, body) = h.put("notifications/prefs", json!({ "packages": [], "dnd": [] }), None).await;
    assert_eq!(body["packages"]["dchat"]["os"], true);
    assert_eq!(body["dnd"]["schedule"]["enabled"], true);
    assert_eq!(h.get("notifications/prefs", None).await.1, body);
}

#[tokio::test]
async fn dedupe_key_makes_send_idempotent_and_broadcasts_once_with_the_id_only() {
    let h = harness(&[]).await;
    let mut events = h.state.event_bus.as_ref().unwrap().subscribe_raw();
    let pool = h.db.pool();
    let first = notify::send(&h.state, pool, "dchat", &json!({ "kind": "message", "title": "Ana", "body": "secret text", "dedupe_key": "m1" })).await;
    let again = notify::send(&h.state, pool, "dchat", &json!({ "kind": "message", "title": "Ana", "dedupe_key": "m1" })).await;
    notify::send(&h.state, pool, "dproject", &json!({ "kind": "message", "title": "Other source", "dedupe_key": "m1" })).await;

    let first = first.unwrap();
    assert!(again.is_none());
    assert_eq!(h.column("SELECT id FROM sdk_notifications").await.len(), 2);
    let mut created = Vec::new();
    while let Ok(event) = events.try_recv() {
        if event.name == "notification.created" {
            created.push(event.payload);
        }
    }
    assert_eq!(created.len(), 2);
    assert_eq!(created[0], json!({ "id": first["id"] }));
}

#[tokio::test]
async fn invalid_input_never_fails_the_caller() {
    let h = harness(&[]).await;
    let pool = h.db.pool();
    assert!(notify::send(&h.state, pool, "x", &json!({ "title": "no kind" })).await.is_none());
    assert!(notify::send(&h.state, pool, "x", &json!({ "kind": "Bad Kind", "title": "t" })).await.is_none());
    assert!(notify::send(&h.state, pool, "x", &json!({ "kind": "k", "title": "t" })).await.is_some());
}

#[tokio::test]
async fn resolve_marks_read_and_forget_deletes_only_the_own_source() {
    let h = harness(&[]).await;
    let pool = h.db.pool();
    notify::send(&h.state, pool, "a", &json!({ "kind": "k", "title": "t", "dedupe_key": "d" })).await;
    notify::send(&h.state, pool, "b", &json!({ "kind": "k", "title": "t", "dedupe_key": "d" })).await;

    notify::resolve(pool, "a", "d").await.unwrap();
    assert!(h.column("SELECT read_at FROM sdk_notifications WHERE source = 'a'").await[0].is_some());
    assert!(h.column("SELECT read_at FROM sdk_notifications WHERE source = 'b'").await[0].is_none());

    notify::forget(pool, "b", "d").await.unwrap();
    assert_eq!(h.column("SELECT source FROM sdk_notifications").await, [Some("a".to_string())]);
}

#[tokio::test]
async fn prune_drops_old_read_rows_and_caps_the_table() {
    let h = harness(&[]).await;
    let pool = h.db.pool();
    let old = notify::send(&h.state, pool, "a", &json!({ "kind": "k", "title": "old read" })).await.unwrap();
    sqlx::query("UPDATE sdk_notifications SET read_at = datetime('now', '-31 days') WHERE id = ?")
        .bind(old["id"].as_str())
        .execute(pool.inner())
        .await
        .unwrap();
    let unread_old = notify::send(&h.state, pool, "a", &json!({ "kind": "k", "title": "old unread" })).await.unwrap();
    notify::send(&h.state, pool, "a", &json!({ "kind": "k", "title": "trigger" })).await;

    let ids = h.column("SELECT id FROM sdk_notifications").await;
    assert!(!ids.contains(&old["id"].as_str().map(ToString::to_string)));
    assert!(ids.contains(&unread_old["id"].as_str().map(ToString::to_string)));
}

#[tokio::test]
async fn row_cap_keeps_the_newest() {
    let h = harness(&[]).await;
    let pool = h.db.pool();
    let total = notify::MAX_ROWS + 3;
    let mut ids = Vec::new();
    let mut tx = pool.inner().begin().await.unwrap();
    for i in 0..total {
        let id = notify::new_ulid();
        sqlx::query("INSERT INTO sdk_notifications (id, source, kind, title, level, priority, created_at) VALUES (?, 'a', 'k', ?, 'info', 'normal', datetime('now'))")
            .bind(&id)
            .bind(format!("n{i}"))
            .execute(&mut *tx)
            .await
            .unwrap();
        ids.push(id);
    }
    tx.commit().await.unwrap();

    let newest = notify::send(&h.state, pool, "a", &json!({ "kind": "k", "title": "newest" })).await.unwrap();
    let remaining = h.column("SELECT id FROM sdk_notifications").await;
    assert_eq!(remaining.len() as i64, notify::MAX_ROWS);
    assert!(remaining.contains(&newest["id"].as_str().map(ToString::to_string)));
    assert!(!remaining.contains(&Some(ids[0].clone())));
}
