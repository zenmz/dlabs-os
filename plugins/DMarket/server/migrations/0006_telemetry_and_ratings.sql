-- What buyers report back to a store: installs, sanitized error bursts, and real-buyer ratings.
CREATE TABLE IF NOT EXISTS dmarket_install_reports (
    report_id TEXT PRIMARY KEY,
    order_id TEXT,
    store_pubkey TEXT NOT NULL,
    product_id TEXT NOT NULL,
    version TEXT NOT NULL,
    status TEXT NOT NULL,
    os TEXT,
    dlabsos_version TEXT,
    error_code TEXT,
    error_detail TEXT,
    buyer_node_pubkey TEXT NOT NULL,
    reported_at INTEGER NOT NULL,
    created_at TEXT,
    updated_at TEXT
);

CREATE TABLE IF NOT EXISTS dmarket_error_reports (
    report_id TEXT PRIMARY KEY,
    store_pubkey TEXT NOT NULL,
    product_id TEXT NOT NULL,
    version TEXT NOT NULL,
    runtime TEXT,
    error_class TEXT NOT NULL,
    message TEXT NOT NULL,
    sanitized_stack_trace TEXT NOT NULL,
    fingerprint TEXT NOT NULL,
    buyer_node_pubkey TEXT NOT NULL,
    occurred_at INTEGER NOT NULL,
    created_at TEXT,
    updated_at TEXT
);
CREATE INDEX IF NOT EXISTS idx_dmarket_error_fingerprint ON dmarket_error_reports (buyer_node_pubkey, fingerprint, occurred_at);

CREATE TABLE IF NOT EXISTS dmarket_product_ratings (
    license_id TEXT PRIMARY KEY,
    rating_id TEXT NOT NULL,
    product_id TEXT NOT NULL,
    store_pubkey TEXT NOT NULL,
    buyer_node_pubkey TEXT NOT NULL,
    stars INTEGER NOT NULL,
    comment TEXT,
    rated_at INTEGER NOT NULL,
    rating_json TEXT NOT NULL,
    created_at TEXT,
    updated_at TEXT
);
