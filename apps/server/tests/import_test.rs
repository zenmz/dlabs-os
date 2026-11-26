use dlabs_core::importer::{run_import, validate_source, ImportOptions};
use dlabs_db::{is_migrated, DbPool};
use sqlx::Row;
use tempfile::tempdir;

#[tokio::test]
async fn test_importer_validation_fails_on_empty_dir() {
    let temp = tempdir().unwrap();
    let res = validate_source(temp.path());
    assert!(res.is_err());
}

#[tokio::test]
async fn test_full_importer_lifecycle_and_verification() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempdir()?;
    let source_dir = temp.path().join("legacy-core");
    let target_dir = temp.path().join("native-node");

    std::fs::create_dir_all(source_dir.join("database"))?;
    std::fs::create_dir_all(source_dir.join("storage").join("daemons").join("p2p"))?;
    std::fs::create_dir_all(source_dir.join("storage").join("dvault"))?;
    std::fs::create_dir_all(source_dir.join("storage").join("app").join("dwebenv"))?;

    // 1. Create artisan and .env
    std::fs::write(source_dir.join("artisan"), b"#!/usr/bin/env php\n<?php\n")?;

    let valid_app_key = "base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
    let env_content = format!(
        "APP_NAME=DLabsOS\nAPP_KEY={valid_app_key}\nREVERB_APP_KEY=reverb-key-123\n"
    );
    std::fs::write(source_dir.join(".env"), env_content)?;

    // 2. Create legacy SQLite database
    let legacy_db = source_dir.join("database").join("database.sqlite");
    let pool = DbPool::connect(&legacy_db).await?;
    sqlx::query(
        "CREATE TABLE migrations (id INTEGER PRIMARY KEY, migration VARCHAR, batch INT);
         INSERT INTO migrations VALUES (1, '0001_init', 1);

         CREATE TABLE users (id INTEGER PRIMARY KEY, name VARCHAR, email VARCHAR);
         INSERT INTO users VALUES (1, 'Test User', 'test@dlabs.id');

         CREATE TABLE settings (id INTEGER PRIMARY KEY AUTOINCREMENT, key VARCHAR UNIQUE, value TEXT, created_at DATETIME, updated_at DATETIME);
         INSERT INTO settings (key, value) VALUES ('imported_flag', '\"true\"');

         CREATE TABLE projects (id INTEGER PRIMARY KEY AUTOINCREMENT, name VARCHAR, slug VARCHAR UNIQUE, path VARCHAR, created_at DATETIME, updated_at DATETIME, php_version VARCHAR DEFAULT '8.5', db_name VARCHAR, db_user VARCHAR, db_password VARCHAR, db_engine VARCHAR DEFAULT 'mariadb', db_host VARCHAR, db_port INT, redis_enabled INT DEFAULT 0, redis_prefix VARCHAR, description TEXT, icon_path VARCHAR, hero_image_path VARCHAR, types TEXT);
         INSERT INTO projects (name, slug, path) VALUES ('Imported Project', 'imported-proj', '/home/dlabs/imported');"
    )
    .execute(pool.inner())
    .await?;
    pool.close().await;

    // 3. Create mock P2P, DVault, and app storage files
    std::fs::write(
        source_dir.join("storage").join("daemons").join("p2p").join("node_id"),
        b"mock-node-identity-12345",
    )?;
    std::fs::write(
        source_dir.join("storage").join("dvault").join("vault.seal"),
        b"mock-encrypted-vault-payload",
    )?;
    std::fs::write(
        source_dir.join("storage").join("app").join("dwebenv").join("projects.json"),
        b"{\"projects\": []}",
    )?;

    // 4. Run import
    let opts = ImportOptions {
        source_path: source_dir.clone(),
        target_data_dir: target_dir.clone(),
        dry_run: false,
        skip_verify: false,
        stop_legacy_processes: false,
    };

    let summary = run_import(&opts).await?;

    // 5. Assertions on import summary
    assert!(summary.verification_passed);
    assert!(summary.p2p_state_copied);
    assert!(summary.vault_copied);
    assert!(summary.env_keys_imported.contains(&"APP_KEY".to_string()));
    assert!(summary.env_keys_imported.contains(&"REVERB_APP_KEY".to_string()));
    assert_eq!(summary.core_tables_migrated.get("settings"), Some(&1));
    assert_eq!(summary.core_tables_migrated.get("projects"), Some(&1));
    assert!(summary.dropped_framework_tables.contains(&"users".to_string()));

    // 6. Verify core.sqlite in target
    let core_db = target_dir.join("core.sqlite");
    assert!(core_db.is_file());
    let core_pool = DbPool::connect(&core_db).await?;
    assert!(is_migrated(&core_pool).await?);

    let setting_row = sqlx::query("SELECT value FROM settings WHERE key = 'imported_flag';")
        .fetch_one(core_pool.inner())
        .await?;
    let val: String = setting_row.try_get("value")?;
    assert_eq!(val, "\"true\"");

    // 7. Verify files copied
    assert!(target_dir.join("config.toml").is_file());
    let loaded = dlabs_config::Config::load(None, Some(&target_dir.join("config.toml")))?;
    assert_eq!(loaded.secrets.app_key.as_deref(), Some(valid_app_key));
    assert_eq!(loaded.realtime.app_key, "reverb-key-123");
    assert!(target_dir.join("p2p").join("node_id").is_file());
    assert!(target_dir.join("storage").join("dvault").join("vault.seal").is_file());
    assert!(target_dir.join("packages").join("dwebenv").join("files").join("projects.json").is_file());

    Ok(())
}
