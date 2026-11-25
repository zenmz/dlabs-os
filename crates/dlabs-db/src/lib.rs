//! Database layer for DLabsOS: SQLite connection pooling, pragmas, baseline migrations, and schema splitting.

pub mod error;
pub mod migration;
pub mod pool;
pub mod split;
pub mod test_helper;

pub use error::DbError;
pub use migration::{is_migrated, migrate, migrate_pool, BASELINE_SQL};
pub use pool::{DbPool, DbPoolOptions};
pub use split::{split_legacy_database, SplitReport, CORE_TABLES, FRAMEWORK_TABLES};
pub use test_helper::TestDatabase;
