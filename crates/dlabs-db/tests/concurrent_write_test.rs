use dlabs_db::DbPool;
use sqlx::Row;
use std::error::Error;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use tempfile::NamedTempFile;

fn resolve_php_binary() -> PathBuf {
    if let Ok(php_env) = std::env::var("PHP_BINARY") {
        let p = PathBuf::from(php_env);
        if p.is_file() {
            return p;
        }
    }
    for candidate in [
        "/opt/homebrew/opt/php@8.5/bin/php",
        "/opt/homebrew/bin/php",
        "/usr/local/bin/php",
        "/usr/bin/php",
    ] {
        let p = PathBuf::from(candidate);
        if p.is_file() {
            return p;
        }
    }
    PathBuf::from("php")
}

#[tokio::test]
async fn test_concurrent_writes_between_rust_and_php_no_locked_errors() -> Result<(), Box<dyn Error>>
{
    let temp_db = NamedTempFile::new()?;
    let db_path = temp_db.path().to_path_buf();

    // 1. Initialize SQLite pool on the temp DB (WAL mode, busy_timeout=5000, foreign_keys=ON)
    let pool = Arc::new(DbPool::connect(&db_path).await?);

    // 2. Create the test table
    pool.execute_script(
        r#"
        CREATE TABLE concurrent_writes (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            writer TEXT NOT NULL,
            iteration INTEGER NOT NULL,
            payload TEXT NOT NULL,
            created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
        );
        "#,
    )
    .await?;

    let php_bin = resolve_php_binary();

    // Small inline PHP script to perform concurrent SQLite writes with busy_timeout=5000
    let php_script = r#"
        $db = $argv[1];
        $writer = $argv[2];
        $iter = (int)$argv[3];
        $pdo = new PDO('sqlite:' . $db);
        $pdo->setAttribute(PDO::ATTR_ERRMODE, PDO::ERRMODE_EXCEPTION);
        $pdo->exec('PRAGMA busy_timeout = 5000;');
        $stmt = $pdo->prepare('INSERT INTO concurrent_writes (writer, iteration, payload) VALUES (?, ?, ?)');
        $stmt->execute([$writer, $iter, 'php-payload-' . $iter]);
    "#;

    const RUST_WRITES: usize = 25;
    const PHP_WRITES: usize = 25;
    const TOTAL_WRITES: usize = RUST_WRITES + PHP_WRITES;

    // 3. Launch 25 concurrent Rust write tasks
    let mut rust_handles = Vec::with_capacity(RUST_WRITES);
    for i in 0..RUST_WRITES {
        let pool_clone = Arc::clone(&pool);
        let handle = tokio::spawn(async move {
            let writer_id = format!("rust-worker-{}", i);
            let payload = format!("rust-payload-{}", i);
            sqlx::query(
                "INSERT INTO concurrent_writes (writer, iteration, payload) VALUES ($1, $2, $3)",
            )
            .bind(&writer_id)
            .bind(i as i64)
            .bind(&payload)
            .execute(pool_clone.inner())
            .await
        });
        rust_handles.push(handle);
    }

    // 4. Launch 25 concurrent PHP write processes in parallel
    let mut php_children = Vec::with_capacity(PHP_WRITES);
    for i in 0..PHP_WRITES {
        let writer_id = format!("php-worker-{}", i);
        let child = Command::new(&php_bin)
            .arg("-r")
            .arg(php_script)
            .arg(&db_path)
            .arg(&writer_id)
            .arg(i.to_string())
            .spawn()?;
        php_children.push(child);
    }

    // 5. Await all Rust tasks and verify 0 errors
    for (i, handle) in rust_handles.into_iter().enumerate() {
        let res = handle.await?;
        assert!(
            res.is_ok(),
            "Rust worker {} failed with error: {:?}",
            i,
            res.err()
        );
    }

    // 6. Await all PHP child processes and verify exit code 0
    for (i, mut child) in php_children.into_iter().enumerate() {
        let status = child.wait()?;
        assert!(
            status.success(),
            "PHP worker {} failed with exit status {:?}",
            i,
            status.code()
        );
    }

    // 7. Verify all 50 writes completed successfully with 0 database locked errors
    let count_row = sqlx::query("SELECT COUNT(*) as total FROM concurrent_writes")
        .fetch_one(pool.inner())
        .await?;
    let total_count: i64 = count_row.get("total");
    assert_eq!(
        total_count as usize, TOTAL_WRITES,
        "Expected exactly {} writes, found {}",
        TOTAL_WRITES, total_count
    );

    // Verify both Rust and PHP writers are present
    let rust_count_row = sqlx::query(
        "SELECT COUNT(*) as count FROM concurrent_writes WHERE writer LIKE 'rust-worker-%'",
    )
    .fetch_one(pool.inner())
    .await?;
    let rust_count: i64 = rust_count_row.get("count");
    assert_eq!(rust_count as usize, RUST_WRITES);

    let php_count_row = sqlx::query(
        "SELECT COUNT(*) as count FROM concurrent_writes WHERE writer LIKE 'php-worker-%'",
    )
    .fetch_one(pool.inner())
    .await?;
    let php_count: i64 = php_count_row.get("count");
    assert_eq!(php_count as usize, PHP_WRITES);

    Ok(())
}
