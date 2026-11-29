-- A store's signed identity (one row per store key) and the buyer's explicit trust of a community store.
CREATE TABLE IF NOT EXISTS dmarket_store_profiles (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    store_pubkey TEXT NOT NULL UNIQUE,
    endpoint_id TEXT NOT NULL,
    display_name TEXT NOT NULL,
    description TEXT,
    logo_blob_sha256 TEXT,
    contact_method TEXT,
    store_version INTEGER NOT NULL,
    profile_json TEXT NOT NULL,
    created_at TEXT,
    updated_at TEXT
);

CREATE TABLE IF NOT EXISTS dmarket_store_trusts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    store_pubkey TEXT NOT NULL UNIQUE,
    trusted_at TEXT NOT NULL,
    created_at TEXT,
    updated_at TEXT
);
