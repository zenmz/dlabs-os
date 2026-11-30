-- Reseller and influencer mode: a store's reseller policy, each agreement, and the sales they record.
CREATE TABLE IF NOT EXISTS dmarket_reseller_store_policies (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    store_pubkey TEXT NOT NULL UNIQUE,
    open_for_reseller INTEGER NOT NULL DEFAULT 1,
    auto_approve INTEGER NOT NULL DEFAULT 0,
    default_settlement_mode TEXT NOT NULL DEFAULT 'consignment',
    default_commission_type TEXT NOT NULL DEFAULT 'percent',
    default_commission_value INTEGER NOT NULL DEFAULT 20,
    default_quota_limit INTEGER,
    created_at TEXT,
    updated_at TEXT
);

CREATE TABLE IF NOT EXISTS dmarket_reseller_agreements (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    agreement_id TEXT NOT NULL UNIQUE,
    reseller_node_pubkey TEXT NOT NULL,
    reseller_endpoint_id TEXT NOT NULL,
    reseller_name TEXT NOT NULL,
    target_store_pubkey TEXT NOT NULL,
    target_endpoint_id TEXT NOT NULL,
    target_name TEXT NOT NULL,
    role TEXT NOT NULL DEFAULT 'reseller',
    settlement_mode TEXT NOT NULL DEFAULT 'consignment',
    commission_type TEXT NOT NULL DEFAULT 'percent',
    commission_value INTEGER NOT NULL DEFAULT 20,
    proposed_by TEXT NOT NULL DEFAULT 'reseller',
    dynamic_quota INTEGER,
    used_quota INTEGER NOT NULL DEFAULT 0,
    product_scope_json TEXT,
    reseller_cert_id TEXT,
    status TEXT NOT NULL DEFAULT 'pending_store',
    terms_note TEXT,
    created_at TEXT,
    updated_at TEXT
);
CREATE INDEX IF NOT EXISTS idx_reseller_agreements_reseller ON dmarket_reseller_agreements(reseller_node_pubkey);
CREATE INDEX IF NOT EXISTS idx_reseller_agreements_store ON dmarket_reseller_agreements(target_store_pubkey);

CREATE TABLE IF NOT EXISTS dmarket_reseller_sales (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    sale_id TEXT NOT NULL UNIQUE,
    agreement_id TEXT NOT NULL,
    order_id TEXT,
    buyer_node_pubkey TEXT NOT NULL,
    product_id TEXT NOT NULL,
    license_id TEXT,
    gross_amount_minor INTEGER NOT NULL DEFAULT 0,
    reseller_share_minor INTEGER NOT NULL DEFAULT 0,
    store_share_minor INTEGER NOT NULL DEFAULT 0,
    settlement_status TEXT NOT NULL DEFAULT 'pending',
    created_at TEXT,
    updated_at TEXT
);
CREATE INDEX IF NOT EXISTS idx_reseller_sales_agreement ON dmarket_reseller_sales(agreement_id);
