//! Database layer for DLabsOS: SQLite connection pooling, pragmas, and test helpers.

pub mod error;
pub mod pool;
pub mod test_helper;

pub use error::DbError;
pub use pool::{DbPool, DbPoolOptions};
pub use test_helper::TestDatabase;
