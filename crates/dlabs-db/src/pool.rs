use std::path::Path;
use std::time::Duration;

use sqlx::sqlite::{
    SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions, SqliteSynchronous,
};

use crate::error::DbError;

/// Configuration options for creating a SQLite connection pool.
#[derive(Debug, Clone)]
pub struct DbPoolOptions {
    /// Maximum connections in the pool. Default is 50.
    pub max_connections: u32,
    /// Minimum idle connections. Default is 1.
    pub min_connections: u32,
    /// SQLite busy timeout. Default is 5000ms (5 seconds).
    pub busy_timeout: Duration,
    /// Whether to enable WAL mode. Default is true.
    pub wal_mode: bool,
    /// Whether to enforce foreign keys. Default is true.
    pub foreign_keys: bool,
    /// Create the database file if missing. Default is true.
    pub create_if_missing: bool,
    /// Idle connection timeout. Default is 300 seconds.
    pub idle_timeout: Option<Duration>,
}

impl Default for DbPoolOptions {
    fn default() -> Self {
        Self {
            max_connections: 50,
            min_connections: 1,
            busy_timeout: Duration::from_millis(5000),
            wal_mode: true,
            foreign_keys: true,
            create_if_missing: true,
            idle_timeout: Some(Duration::from_secs(300)),
        }
    }
}

/// Managed SQLite database pool wrapper.
#[derive(Debug, Clone)]
pub struct DbPool {
    pool: SqlitePool,
}

impl DbPool {
    /// Creates a new `DbPool` from an existing `SqlitePool`.
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    /// Connects to a SQLite database file using default options (WAL, busy_timeout=5000, foreign_keys=ON).
    pub async fn connect(path: impl AsRef<Path>) -> Result<Self, DbError> {
        Self::connect_with_options(path, &DbPoolOptions::default()).await
    }

    /// Connects to a legacy SQLite database file with default options.
    /// Fails if the file does not exist when `create_if_missing` is false.
    pub async fn connect_legacy(path: impl AsRef<Path>) -> Result<Self, DbError> {
        let path = path.as_ref();
        if !path.exists() {
            return Err(DbError::FileNotFound(path.to_path_buf()));
        }
        let opts = DbPoolOptions {
            create_if_missing: false,
            ..Default::default()
        };
        Self::connect_with_options(path, &opts).await
    }

    /// Connects to an in-memory SQLite database with shared cache (primarily for testing).
    pub async fn connect_in_memory() -> Result<Self, DbError> {
        use std::str::FromStr;
        let connect_opts = SqliteConnectOptions::from_str("sqlite::memory:?cache=shared")
            .map_err(|e| DbError::General(format!("Failed to parse sqlite in-memory URL: {e}")))?
            .busy_timeout(Duration::from_millis(5000))
            .foreign_keys(true);

        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .connect_with(connect_opts)
            .await?;

        Ok(Self { pool })
    }

    /// Connects to a SQLite database file with custom options.
    pub async fn connect_with_options(
        path: impl AsRef<Path>,
        options: &DbPoolOptions,
    ) -> Result<Self, DbError> {
        let path = path.as_ref();
        let mut connect_opts = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(options.create_if_missing)
            .busy_timeout(options.busy_timeout)
            .foreign_keys(options.foreign_keys);

        if options.wal_mode {
            connect_opts = connect_opts
                .journal_mode(SqliteJournalMode::Wal)
                .synchronous(SqliteSynchronous::Normal);
        }

        let mut pool_builder = SqlitePoolOptions::new()
            .max_connections(options.max_connections)
            .min_connections(options.min_connections);

        if let Some(idle) = options.idle_timeout {
            pool_builder = pool_builder.idle_timeout(idle);
        }

        let pool = pool_builder.connect_with(connect_opts).await?;
        Ok(Self { pool })
    }

    /// Returns a reference to the underlying `SqlitePool`.
    pub fn inner(&self) -> &SqlitePool {
        &self.pool
    }

    /// Executes raw SQL script containing multiple semicolon-separated statements.
    pub async fn execute_script(&self, sql: &str) -> Result<(), DbError> {
        for statement in sql.split(';') {
            let stmt = statement.trim();
            if stmt.is_empty()
                || stmt.starts_with("--")
                || stmt.starts_with("CREATE TABLE sqlite_sequence")
            {
                continue;
            }
            sqlx::query(stmt).execute(&self.pool).await?;
        }
        Ok(())
    }

    /// Closes the pool.
    pub async fn close(&self) {
        self.pool.close().await;
    }
}
