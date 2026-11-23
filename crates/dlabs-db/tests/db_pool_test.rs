use dlabs_db::{DbPool, TestDatabase};
use sqlx::Row;
use std::error::Error;

#[tokio::test]
async fn test_pool_connect_in_memory() -> Result<(), Box<dyn Error>> {
    let pool = DbPool::connect_in_memory().await?;
    pool.execute_script("CREATE TABLE foo (id INTEGER PRIMARY KEY, val TEXT);")
        .await?;
    pool.execute_script("INSERT INTO foo (val) VALUES ('hello');")
        .await?;

    let row = sqlx::query("SELECT val FROM foo WHERE id = 1")
        .fetch_one(pool.inner())
        .await?;

    let val: String = row.get("val");
    assert_eq!(val, "hello");
    Ok(())
}

#[tokio::test]
async fn test_pool_connect_file_pragmas() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::NamedTempFile::new()?;
    let pool = DbPool::connect(temp.path()).await?;

    // Check WAL mode
    let row = sqlx::query("PRAGMA journal_mode;")
        .fetch_one(pool.inner())
        .await?;
    let journal_mode: String = row.get(0);
    assert_eq!(journal_mode.to_lowercase(), "wal");

    // Check foreign keys
    let row = sqlx::query("PRAGMA foreign_keys;")
        .fetch_one(pool.inner())
        .await?;
    let foreign_keys: i32 = row.get(0);
    assert_eq!(foreign_keys, 1);

    // Check busy timeout
    let row = sqlx::query("PRAGMA busy_timeout;")
        .fetch_one(pool.inner())
        .await?;
    let busy_timeout: i32 = row.get(0);
    assert_eq!(busy_timeout, 5000);

    Ok(())
}

#[tokio::test]
async fn test_pool_foreign_key_enforcement() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::NamedTempFile::new()?;
    let pool = DbPool::connect(temp.path()).await?;

    pool.execute_script(
        r#"
        CREATE TABLE parents (id INTEGER PRIMARY KEY, name TEXT);
        CREATE TABLE children (id INTEGER PRIMARY KEY, parent_id INTEGER REFERENCES parents(id));
        "#,
    )
    .await?;

    // Inserting child with nonexistent parent must fail with foreign key violation
    let result = pool
        .execute_script("INSERT INTO children (parent_id) VALUES (999);")
        .await;

    let Err(err) = result else {
        return Err("expected foreign key violation error".into());
    };
    let err_msg = err.to_string();
    assert!(err_msg.contains("FOREIGN KEY") || err_msg.contains("foreign key"));

    Ok(())
}

#[tokio::test]
async fn test_test_database_from_legacy_schema() -> Result<(), Box<dyn Error>> {
    let fixture = "INSERT INTO settings (key, value) VALUES ('app_locale', '\"en\"');";
    let test_db = TestDatabase::create_from_legacy_schema(Some(fixture)).await?;

    // Verify settings row exists
    let row = sqlx::query("SELECT value FROM settings WHERE key = 'app_locale'")
        .fetch_one(test_db.pool().inner())
        .await?;

    let val: String = row.get("value");
    assert_eq!(val, "\"en\"");

    // Verify core tables exist (e.g. projects, users)
    let count_row = sqlx::query("SELECT count(*) as count FROM projects")
        .fetch_one(test_db.pool().inner())
        .await?;
    let count: i64 = count_row.get("count");
    assert_eq!(count, 0);

    Ok(())
}
