use dlabs_db::{is_migrated, migrate, split_legacy_database, DbPool};
use sqlx::Row;
use tempfile::tempdir;

#[tokio::test]
async fn test_core_baseline_migration_applies_cleanly() -> Result<(), Box<dyn std::error::Error>> {
    let pool = DbPool::connect_in_memory().await?;
    assert!(!is_migrated(&pool).await?);

    migrate(&pool).await?;
    assert!(is_migrated(&pool).await?);

    // Verify core tables exist
    let row = sqlx::query("SELECT count(*) as cnt FROM sqlite_master WHERE type='table';")
        .fetch_one(pool.inner())
        .await?;
    let count: i32 = row.try_get("cnt")?;
    // At least 25 core tables + _dlabs_migrations
    assert!(count >= 26);

    // Re-running migration is idempotent
    migrate(&pool).await?;
    assert!(is_migrated(&pool).await?);

    Ok(())
}

#[tokio::test]
async fn test_split_legacy_database() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempdir()?;
    let legacy_db_path = temp.path().join("database.sqlite");
    let output_dir = temp.path().join("storage");

    // 1. Build mock legacy database with framework, core, and package tables
    let legacy_pool = DbPool::connect(&legacy_db_path).await?;
    sqlx::query(
        "CREATE TABLE migrations (id INTEGER PRIMARY KEY, migration VARCHAR, batch INT);
         INSERT INTO migrations VALUES (1, '0001_init', 1);

         CREATE TABLE users (id INTEGER PRIMARY KEY, name VARCHAR, email VARCHAR);
         INSERT INTO users VALUES (1, 'Admin', 'admin@dlabs.id');

         CREATE TABLE settings (id INTEGER PRIMARY KEY AUTOINCREMENT, key VARCHAR UNIQUE, value TEXT, created_at DATETIME, updated_at DATETIME);
         INSERT INTO settings (key, value) VALUES ('app_name', '\"DLabsOS\"'), ('theme', '\"dark\"');

         CREATE TABLE projects (id INTEGER PRIMARY KEY AUTOINCREMENT, name VARCHAR, slug VARCHAR UNIQUE, path VARCHAR, created_at DATETIME, updated_at DATETIME, php_version VARCHAR DEFAULT '8.5', db_name VARCHAR, db_user VARCHAR, db_password VARCHAR, db_engine VARCHAR DEFAULT 'mariadb', db_host VARCHAR, db_port INT, redis_enabled INT DEFAULT 0, redis_prefix VARCHAR, description TEXT, icon_path VARCHAR, hero_image_path VARCHAR, types TEXT);
         INSERT INTO projects (name, slug, path) VALUES ('Alpha', 'alpha-proj', '/tmp/alpha');

         CREATE TABLE project_processes (id INTEGER PRIMARY KEY, project_id INT REFERENCES projects(id) ON DELETE CASCADE, name VARCHAR, command TEXT);
         INSERT INTO project_processes VALUES (1, 1, 'worker', 'php artisan queue:work');

         CREATE TABLE ai_chat_sessions (id VARCHAR PRIMARY KEY, claude_session_id VARCHAR, started INT DEFAULT 0, created_at DATETIME, updated_at DATETIME, message_count INT DEFAULT 0, total_cost_usd NUMERIC DEFAULT 0, last_message_at DATETIME, peer_data_at DATETIME, scope TEXT);
         INSERT INTO ai_chat_sessions (id, claude_session_id) VALUES ('sess-1', 'claude-uuid-1');
         CREATE TABLE dnote_pages (id INTEGER PRIMARY KEY, title TEXT);
         INSERT INTO dnote_pages VALUES (1, 'Note');"
    )
    .execute(legacy_pool.inner())
    .await?;
    legacy_pool.close().await;

    // 2. Perform split
    let report = split_legacy_database(&legacy_db_path, &output_dir).await?;

    // 3. Assertions on report
    assert_eq!(report.dropped_framework_tables.len(), 2); // migrations, users
    assert!(report.dropped_framework_tables.contains(&"migrations".to_string()));
    assert!(report.dropped_framework_tables.contains(&"users".to_string()));

    assert_eq!(report.core_tables.get("settings"), Some(&2));
    assert_eq!(report.core_tables.get("projects"), Some(&1));

    assert_eq!(
        report.packages.get("dwebenv").and_then(|m| m.get("project_processes")),
        Some(&1)
    );
    assert_eq!(
        report.packages.get("ai-chat").and_then(|m| m.get("ai_chat_sessions")),
        Some(&1)
    );
    assert_eq!(
        report.packages.get("dnote").and_then(|m| m.get("dnote_pages")),
        Some(&1)
    );
    // 4. Connect to generated core.sqlite
    let core_pool = DbPool::connect(&report.core_db_path).await?;
    assert!(is_migrated(&core_pool).await?);

    // Framework tables dropped from core
    let users_check = sqlx::query("SELECT 1 FROM sqlite_master WHERE type='table' AND name='users';")
        .fetch_optional(core_pool.inner())
        .await?;
    assert!(users_check.is_none());

    // Core rows preserved
    let s_cnt: i64 = sqlx::query("SELECT count(*) as cnt FROM settings;")
        .fetch_one(core_pool.inner())
        .await?
        .try_get("cnt")?;
    assert_eq!(s_cnt, 2);

    let p_cnt: i64 = sqlx::query("SELECT count(*) as cnt FROM projects;")
        .fetch_one(core_pool.inner())
        .await?
        .try_get("cnt")?;
    assert_eq!(p_cnt, 1);

    // Package database checked
    let dwebenv_db = output_dir.join("packages").join("dwebenv").join("db.sqlite");
    assert!(dwebenv_db.is_file());
    let pkg_pool = DbPool::connect(&dwebenv_db).await?;
    let proc_cnt: i64 = sqlx::query("SELECT count(*) as cnt FROM project_processes;")
        .fetch_one(pkg_pool.inner())
        .await?
        .try_get("cnt")?;
    assert_eq!(proc_cnt, 1);

    // FK parent mirrored into the package DB so its rows insert under foreign_keys=ON
    let mirrored: String = sqlx::query("SELECT slug FROM projects WHERE id = 1;")
        .fetch_one(pkg_pool.inner())
        .await?
        .try_get("slug")?;
    assert_eq!(mirrored, "alpha-proj");

    Ok(())
}
