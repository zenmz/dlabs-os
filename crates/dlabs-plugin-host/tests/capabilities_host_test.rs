#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{HashMap, HashSet};
use tokio::sync::RwLock;

use dlabs_crypt::{Encrypter, Key};
use dlabs_db::DbPool;
use dlabs_i18n::I18n;
use dlabs_plugin_host::capabilities::bindings::dlabsos::plugin::log::Level;
use dlabs_plugin_host::capabilities::db::{
    batch_sqlite, execute_sqlite, init_db, query_sqlite, run_migrations,
};
use dlabs_plugin_host::capabilities::files::{
    files_delete, files_list, files_read, files_write, resolve_scoped_path,
};
use dlabs_plugin_host::capabilities::i18n::i18n_translate;
use dlabs_plugin_host::capabilities::kv::{kv_delete, kv_get, kv_set};
use dlabs_plugin_host::capabilities::log::plugin_log;
use dlabs_plugin_host::capabilities::secrets::{secrets_decrypt, secrets_encrypt};
use dlabs_plugin_host::capabilities::settings::settings_get;
use dlabs_plugin_host::permissions::{FileAccess, FileScopePermission, PackagePermissions};

#[tokio::test]
async fn test_db_migrations_and_query_execute_batch() {
    let pool = DbPool::connect_in_memory().await.unwrap();
    let sqlite_pool = pool.inner().clone();
    init_db(&sqlite_pool).await.unwrap();

    let temp_dir = tempfile::tempdir().unwrap();
    let mig_file = temp_dir.path().join("0001_create_items.sql");
    tokio::fs::write(
        &mig_file,
        "CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT NOT NULL, count INTEGER NOT NULL);",
    )
    .await
    .unwrap();

    let applied = run_migrations(&sqlite_pool, temp_dir.path()).await.unwrap();
    assert_eq!(applied, 1);

    // Running again applies 0 (already tracked in _migrations)
    let applied_again = run_migrations(&sqlite_pool, temp_dir.path()).await.unwrap();
    assert_eq!(applied_again, 0);

    // Execute mutation
    let rows_affected = execute_sqlite(
        &sqlite_pool,
        "INSERT INTO items (name, count) VALUES (?, ?);",
        &["widget".to_string(), "42".to_string()],
    )
    .await
    .unwrap();
    assert_eq!(rows_affected, 1);

    // Query rows
    let rows = query_sqlite(
        &sqlite_pool,
        "SELECT id, name, count FROM items WHERE name = ?;",
        &["widget".to_string()],
    )
    .await
    .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].columns, vec!["id", "name", "count"]);
    assert_eq!(rows[0].values, vec!["1", "widget", "42"]);

    // Batch transaction
    batch_sqlite(
        &sqlite_pool,
        &[
            "INSERT INTO items (name, count) VALUES ('item_a', 10);".to_string(),
            "INSERT INTO items (name, count) VALUES ('item_b', 20);".to_string(),
        ],
    )
    .await
    .unwrap();

    let all_rows = query_sqlite(&sqlite_pool, "SELECT name FROM items ORDER BY id ASC;", &[])
        .await
        .unwrap();
    assert_eq!(all_rows.len(), 3);
    assert_eq!(all_rows[1].values[0], "item_a");
    assert_eq!(all_rows[2].values[0], "item_b");
}

#[test]
fn test_db_permission_denied() {
    let mut perms = PackagePermissions {
        db: false,
        ..Default::default()
    };
    let err = perms.check_db().unwrap_err();
    assert_eq!(err, "permission-denied: db");

    perms.db = true;
    assert!(perms.check_db().is_ok());
}

#[tokio::test]
async fn test_kv_lifecycle_and_ttl() {
    let pool = DbPool::connect_in_memory().await.unwrap();
    let sqlite_pool = pool.inner().clone();
    init_db(&sqlite_pool).await.unwrap();

    // Set without TTL
    kv_set(&sqlite_pool, "config_mode", "advanced", None)
        .await
        .unwrap();
    let val = kv_get(&sqlite_pool, "config_mode").await;
    assert_eq!(val, Some("advanced".to_string()));

    // Set with 1s TTL
    kv_set(&sqlite_pool, "ephemeral", "flash", Some(1))
        .await
        .unwrap();
    let val_flash = kv_get(&sqlite_pool, "ephemeral").await;
    assert_eq!(val_flash, Some("flash".to_string()));

    // Delete key
    kv_delete(&sqlite_pool, "config_mode").await.unwrap();
    let deleted_val = kv_get(&sqlite_pool, "config_mode").await;
    assert_eq!(deleted_val, None);

    // Wait for TTL expiration
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    let expired_val = kv_get(&sqlite_pool, "ephemeral").await;
    assert_eq!(expired_val, None);
}

#[test]
fn test_kv_permission_denied() {
    let mut perms = PackagePermissions {
        kv: false,
        ..Default::default()
    };
    let err = perms.check_kv().unwrap_err();
    assert_eq!(err, "permission-denied: kv");

    perms.kv = true;
    assert!(perms.check_kv().is_ok());
}

#[tokio::test]
async fn test_settings_read_and_permission() {
    let mut map = HashMap::new();
    map.insert("node_id".to_string(), "node-987".to_string());
    map.insert("theme".to_string(), "dark".to_string());
    let settings = RwLock::new(map);

    let val = settings_get(&settings, "node_id").await;
    assert_eq!(val, Some("node-987".to_string()));

    let mut perms = PackagePermissions::default();
    let mut allowed = HashSet::new();
    allowed.insert("node_id".to_string());
    perms.settings = allowed;

    assert!(perms.check_settings("node_id").is_ok());
    let denied = perms.check_settings("secret_key").unwrap_err();
    assert_eq!(denied, "permission-denied: settings");
}

#[test]
fn test_log_emits_structured_logs() {
    plugin_log("test-pkg", Level::Trace, "trace message");
    plugin_log("test-pkg", Level::Debug, "debug message");
    plugin_log("test-pkg", Level::Info, "info message");
    plugin_log("test-pkg", Level::Warn, "warn message");
    plugin_log("test-pkg", Level::Error, "error message");

    let mut perms = PackagePermissions::default();
    assert!(perms.check_log().is_ok());
    perms.log = false;
    assert_eq!(perms.check_log().unwrap_err(), "permission-denied: log");
}

#[test]
fn test_i18n_translation() {
    let i18n = I18n::default();
    let res = i18n_translate(&i18n, "en", "unknown.key", None, Some("en"));
    assert_eq!(res, "unknown.key");

    let mut perms = PackagePermissions::default();
    assert!(perms.check_i18n().is_ok());
    perms.i18n = false;
    assert_eq!(perms.check_i18n().unwrap_err(), "permission-denied: i18n");
    perms.i18n = true;
    assert!(perms.check_i18n().is_ok());
}

#[tokio::test]
async fn test_files_scopes_and_path_traversal() {
    let temp_root = tempfile::tempdir().unwrap();
    let root = temp_root.path();

    // Basic write, read, list, delete
    files_write(root, "subdir/notes.txt", b"hello scoped filesystem")
        .await
        .unwrap();

    let bytes = files_read(root, "subdir/notes.txt").await.unwrap();
    assert_eq!(bytes, b"hello scoped filesystem");

    let entries = files_list(root, "subdir").await.unwrap();
    assert_eq!(entries, vec!["notes.txt"]);

    files_delete(root, "subdir/notes.txt").await.unwrap();
    let exists = files_read(root, "subdir/notes.txt").await;
    assert!(exists.is_err());

    // Path traversal rejection
    let traversal_1 = resolve_scoped_path(root, "../secret.txt");
    assert!(traversal_1.is_err());
    assert!(traversal_1.unwrap_err().contains("path traversal rejected"));

    let traversal_2 = resolve_scoped_path(root, "foo/bar/../../../../etc/passwd");
    assert!(traversal_2.is_err());
    assert!(traversal_2.unwrap_err().contains("path traversal rejected"));
}

#[test]
fn test_files_permission_denied() {
    let mut perms = PackagePermissions::default();
    // Scope "data" is always granted
    assert!(perms.check_files("data", true).is_ok());

    // Scope "projects" denied when not configured
    let denied = perms.check_files("projects", false).unwrap_err();
    assert_eq!(denied, "permission-denied: files:projects");

    // Add read-only projects
    perms.files.push(FileScopePermission {
        scope: "projects".to_string(),
        access: FileAccess::Read,
    });
    assert!(perms.check_files("projects", false).is_ok());
    let write_denied = perms.check_files("projects", true).unwrap_err();
    assert_eq!(write_denied, "permission-denied: files:projects");

    // Add read-write home
    perms.files.push(FileScopePermission {
        scope: "home".to_string(),
        access: FileAccess::ReadWrite,
    });
    assert!(perms.check_files("home", true).is_ok());
}

#[test]
fn test_secrets_encrypt_decrypt() {
    let key = Key::from_bytes([0x77; 32]);
    let encrypter = Encrypter::new(key, Vec::new());

    let plain = "sensitive-api-token-12345";
    let encrypted = secrets_encrypt(&encrypter, plain).unwrap();
    assert_ne!(plain, encrypted);

    let decrypted = secrets_decrypt(&encrypter, &encrypted).unwrap();
    assert_eq!(plain, decrypted);
}

#[test]
fn test_secrets_permission_denied() {
    let mut perms = PackagePermissions::default();
    assert_eq!(
        perms.check_secrets_encrypt().unwrap_err(),
        "permission-denied: secrets:encrypt"
    );
    assert_eq!(
        perms.check_secrets_decrypt().unwrap_err(),
        "permission-denied: secrets:decrypt"
    );

    perms.secrets.insert("encrypt".to_string());
    assert!(perms.check_secrets_encrypt().is_ok());
    assert_eq!(
        perms.check_secrets_decrypt().unwrap_err(),
        "permission-denied: secrets:decrypt"
    );
}

/// A `;` in a comment or a string literal is SQL text, not a statement boundary (AiChat 0003 failed on one).
#[tokio::test]
async fn migrations_keep_semicolons_inside_comments_and_strings() {
    let pool = DbPool::connect_in_memory().await.unwrap();
    let sqlite_pool = pool.inner().clone();
    let temp_dir = tempfile::tempdir().unwrap();
    tokio::fs::write(
        temp_dir.path().join("0001_notes.sql"),
        "-- `closing` is the claim; `review_before` restores the guard\n\
         CREATE TABLE notes (id INTEGER PRIMARY KEY, body TEXT NOT NULL);\n\
         INSERT INTO notes (body) VALUES ('a; b');\n\
         CREATE INDEX idx_notes_body ON notes(body);\n",
    )
    .await
    .unwrap();

    assert_eq!(run_migrations(&sqlite_pool, temp_dir.path()).await.unwrap(), 1);
    let body: String = sqlx::query_scalar("SELECT body FROM notes").fetch_one(&sqlite_pool).await.unwrap();
    assert_eq!(body, "a; b");
}

/// A failing statement rolls the whole file back and leaves it unrecorded, so a fixed file applies on the next boot.
#[tokio::test]
async fn a_failed_migration_rolls_back_and_is_not_recorded() {
    let pool = DbPool::connect_in_memory().await.unwrap();
    let sqlite_pool = pool.inner().clone();
    let temp_dir = tempfile::tempdir().unwrap();
    let file = temp_dir.path().join("0001_half.sql");
    tokio::fs::write(&file, "CREATE TABLE half (id INTEGER);\nTHIS IS NOT SQL;\n").await.unwrap();

    assert!(run_migrations(&sqlite_pool, temp_dir.path()).await.is_err());
    let tables: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sqlite_master WHERE name = 'half'").fetch_one(&sqlite_pool).await.unwrap();
    assert_eq!(tables, 0, "the half-applied file is rolled back");

    tokio::fs::write(&file, "CREATE TABLE half (id INTEGER);\n").await.unwrap();
    assert_eq!(run_migrations(&sqlite_pool, temp_dir.path()).await.unwrap(), 1);
}
