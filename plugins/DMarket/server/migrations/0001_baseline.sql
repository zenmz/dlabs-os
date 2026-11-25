-- DMarket Baseline Migration
-- Generated from existing Laravel migrations for DMarket catalog, orders, and packages

CREATE TABLE IF NOT EXISTS dmarket_catalog_products (
    content_hash TEXT PRIMARY KEY,
    schema_version INTEGER NOT NULL,
    network_id TEXT NOT NULL,
    product_id TEXT NOT NULL,
    display_name TEXT NOT NULL,
    description TEXT,
    available_kinds TEXT NOT NULL,
    allowed_terms_days TEXT,
    min_kernel TEXT NOT NULL,
    max_kernel TEXT,
    terms_version TEXT NOT NULL,
    terms_hash TEXT NOT NULL,
    status TEXT NOT NULL,
    catalog_version INTEGER NOT NULL,
    published_at INTEGER NOT NULL,
    publisher_cert_id TEXT NOT NULL,
    signature TEXT NOT NULL,
    verify_status TEXT DEFAULT 'quarantined',
    missing_refs TEXT,
    created_at TEXT,
    updated_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_products_id_version ON dmarket_catalog_products (product_id, catalog_version);
CREATE INDEX IF NOT EXISTS idx_products_id_verify ON dmarket_catalog_products (product_id, verify_status);

CREATE TABLE IF NOT EXISTS dmarket_catalog_offers (
    content_hash TEXT PRIMARY KEY,
    schema_version INTEGER NOT NULL,
    network_id TEXT NOT NULL,
    offer_id TEXT NOT NULL,
    seller_signer_pubkey TEXT NOT NULL,
    seller_cert_id TEXT NOT NULL,
    signer_endpoint_binding_hash TEXT NOT NULL,
    seller_endpoint_id TEXT NOT NULL,
    seller_encryption_pubkey TEXT NOT NULL,
    product_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    term_days INTEGER,
    currency TEXT NOT NULL,
    amount_minor INTEGER NOT NULL,
    valid_from INTEGER NOT NULL,
    valid_until INTEGER NOT NULL,
    note TEXT,
    signature TEXT NOT NULL,
    signer_endpoint_binding_json TEXT NOT NULL,
    verify_status TEXT DEFAULT 'quarantined',
    missing_refs TEXT,
    created_at TEXT,
    updated_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_offers_product_verify ON dmarket_catalog_offers (product_id, verify_status);
CREATE INDEX IF NOT EXISTS idx_offers_id ON dmarket_catalog_offers (offer_id);

CREATE TABLE IF NOT EXISTS dmarket_package_releases (
    content_hash TEXT PRIMARY KEY,
    schema_version INTEGER NOT NULL,
    network_id TEXT NOT NULL,
    release_id TEXT NOT NULL,
    product_id TEXT NOT NULL,
    version TEXT NOT NULL,
    artifact_hash TEXT NOT NULL,
    artifact_size INTEGER NOT NULL,
    artifact_format TEXT NOT NULL,
    platform TEXT NOT NULL,
    min_kernel TEXT NOT NULL,
    max_kernel TEXT,
    manifest_hash TEXT NOT NULL,
    source_protection TEXT NOT NULL,
    release_signer_cert_id TEXT NOT NULL,
    issued_at INTEGER NOT NULL,
    signature TEXT NOT NULL,
    verify_status TEXT DEFAULT 'quarantined',
    missing_refs TEXT,
    created_at TEXT,
    updated_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_releases_product_verify ON dmarket_package_releases (product_id, verify_status);
CREATE INDEX IF NOT EXISTS idx_releases_id ON dmarket_package_releases (release_id);
CREATE INDEX IF NOT EXISTS idx_releases_artifact ON dmarket_package_releases (artifact_hash);

CREATE TABLE IF NOT EXISTS dmarket_package_withdrawals (
    content_hash TEXT PRIMARY KEY,
    schema_version INTEGER NOT NULL,
    network_id TEXT NOT NULL,
    withdrawal_id TEXT NOT NULL,
    release_id TEXT NOT NULL,
    reason_code TEXT NOT NULL,
    issued_at INTEGER NOT NULL,
    release_signer_cert_id TEXT NOT NULL,
    signature TEXT NOT NULL,
    verify_status TEXT DEFAULT 'quarantined',
    missing_refs TEXT,
    created_at TEXT,
    updated_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_withdrawals_release_verify ON dmarket_package_withdrawals (release_id, verify_status);

CREATE TABLE IF NOT EXISTS license_bundle_vault (
    license_commitment TEXT PRIMARY KEY,
    license_id TEXT NOT NULL,
    payload TEXT NOT NULL,
    created_at TEXT,
    updated_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_bundle_vault_license ON license_bundle_vault (license_id);

CREATE TABLE IF NOT EXISTS dmarket_orders (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    order_id TEXT NOT NULL,
    role TEXT NOT NULL,
    vertical TEXT DEFAULT 'license',
    counterparty_endpoint_id TEXT,
    seller_cert_id TEXT,
    status TEXT NOT NULL,
    request_json TEXT NOT NULL,
    accepted_json TEXT,
    payment_reported_json TEXT,
    approved_json TEXT,
    fulfillment_json TEXT,
    receipt_issued_at INTEGER,
    license_id TEXT,
    license_event_hash TEXT,
    payment_note TEXT,
    reason_code TEXT,
    created_at TEXT,
    updated_at TEXT,
    UNIQUE(order_id, role)
);

CREATE INDEX IF NOT EXISTS idx_dmarket_orders_inbox ON dmarket_orders (role, vertical, seller_cert_id);
