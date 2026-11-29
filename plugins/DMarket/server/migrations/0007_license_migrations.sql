-- Moving one license to a new device: the old device answers, or a 3-day silent wait lets the new one claim.
CREATE TABLE IF NOT EXISTS dmarket_license_migrations (
    migration_id TEXT PRIMARY KEY,
    license_id TEXT NOT NULL,
    product_id TEXT NOT NULL,
    store_pubkey TEXT NOT NULL,
    old_node_pubkey TEXT NOT NULL,
    new_node_pubkey TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    requested_at INTEGER NOT NULL,
    claimable_after INTEGER NOT NULL,
    grace_expires_at INTEGER,
    resolved_at INTEGER,
    request_json TEXT NOT NULL,
    created_at TEXT,
    updated_at TEXT
);
