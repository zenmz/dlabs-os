# `dlabs-db`

The database layer for DLabsOS: SQLite connection pooling via `sqlx`, WAL pragma configuration, legacy database compatibility, and test helpers.

## Features

- **Connection Pool**: Wrapper around `sqlx::SqlitePool` with optimal SQLite defaults:
  - `PRAGMA journal_mode = WAL`
  - `PRAGMA busy_timeout = 5000` (avoids `database is locked` during concurrent writes)
  - `PRAGMA foreign_keys = ON` (enforces relational integrity)
  - `PRAGMA synchronous = NORMAL`
- **Legacy Compatibility**: Safely connects to the legacy database file in legacy mode without modifying authoritative schema.
- **Test Helpers**: `TestDatabase` sets up isolated SQLite databases from `tests/contract/schema/legacy.sql` and optional fixtures with automatic cleanup on drop.
- **Schema Dump**: `cargo xtask dump-schema` generates `tests/contract/schema/legacy.sql` from `php artisan migrate:fresh` on a temporary file.

## `cargo sqlx prepare` Workflow

To ensure compile-time verified queries (`sqlx::query!` and `sqlx::query_as!`) work in CI and offline environments without an active database:

### 1. Install `sqlx-cli`
```bash
cargo install sqlx-cli --no-default-features --features sqlite
```

### 2. Prepare Offline Query Metadata
Whenever query macros are added or altered against the SQLite schema:
```bash
# 1. Ensure latest schema is dumped
cargo xtask dump-schema

# 2. Prepare query cache
DATABASE_URL="sqlite:tests/contract/schema/legacy.sql" cargo sqlx prepare --workspace
```
This generates or updates `.sqlx/` metadata directories for each crate.

### 3. Verify in CI / `make rust-check`
In CI and standard verification:
```bash
make rust-check
```
If `cargo-sqlx` is present, it verifies that `.sqlx` query metadata is strictly up-to-date with `cargo sqlx prepare --check --workspace`.
