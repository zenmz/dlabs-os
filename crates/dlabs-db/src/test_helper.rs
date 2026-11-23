use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

use crate::error::DbError;
use crate::pool::DbPool;

/// A test SQLite database initialized with schema and optional fixtures.
/// Automatically cleans up temporary files on drop.
#[derive(Debug)]
pub struct TestDatabase {
    pool: DbPool,
    temp_file: NamedTempFile,
}

impl TestDatabase {
    /// Creates a fresh test database with the provided schema SQL and optional fixture SQL.
    pub async fn create(schema_sql: &str, fixture_sql: Option<&str>) -> Result<Self, DbError> {
        let temp_file = NamedTempFile::new().map_err(DbError::Io)?;
        let path = temp_file.path();

        let pool: DbPool = DbPool::connect(path).await?;

        if !schema_sql.trim().is_empty() {
            pool.execute_script(schema_sql).await?;
        }

        if let Some(fixture) = fixture_sql
            && !fixture.trim().is_empty()
        {
            pool.execute_script(fixture).await?;
        }

        Ok(Self { pool, temp_file })
    }

    /// Creates a fresh test database by loading the legacy schema from `tests/contract/schema/legacy.sql`.
    pub async fn create_from_legacy_schema(fixture_sql: Option<&str>) -> Result<Self, DbError> {
        let schema_path = find_legacy_schema_path()?;
        let schema_sql = std::fs::read_to_string(&schema_path).map_err(DbError::Io)?;
        Self::create(&schema_sql, fixture_sql).await
    }

    /// Returns a reference to the `DbPool`.
    pub fn pool(&self) -> &DbPool {
        &self.pool
    }

    /// Returns the filesystem path to the temporary database file.
    pub fn path(&self) -> &Path {
        self.temp_file.path()
    }
}

/// Locates `tests/contract/schema/legacy.sql` starting from manifest dir or current dir.
fn find_legacy_schema_path() -> Result<PathBuf, DbError> {
    let mut candidates = Vec::new();

    if let Ok(cargo_dir) = std::env::var("CARGO_MANIFEST_DIR") {
        let mut cur = PathBuf::from(cargo_dir);
        for _ in 0..5 {
            candidates.push(cur.join("tests/contract/schema/legacy.sql"));
            if !cur.pop() {
                break;
            }
        }
    }

    if let Ok(cur_dir) = std::env::current_dir() {
        let mut cur = cur_dir;
        for _ in 0..5 {
            candidates.push(cur.join("tests/contract/schema/legacy.sql"));
            if !cur.pop() {
                break;
            }
        }
    }

    for candidate in candidates {
        if candidate.exists() {
            return Ok(candidate);
        }
    }

    Err(DbError::FileNotFound(PathBuf::from(
        "tests/contract/schema/legacy.sql",
    )))
}
