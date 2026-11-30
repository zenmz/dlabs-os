-- Member-side organization mode: the membership this node asked for and the seats it requested from the org.
CREATE TABLE IF NOT EXISTS dmarket_org_memberships (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    org_id TEXT,
    org_name TEXT NOT NULL DEFAULT 'Organization',
    org_pubkey TEXT,
    org_endpoint_id TEXT NOT NULL,
    member_id TEXT,
    member_node_pubkey TEXT NOT NULL,
    display_name TEXT NOT NULL,
    department TEXT,
    status TEXT NOT NULL DEFAULT 'pending',
    enrolled_at TEXT,
    created_at TEXT,
    updated_at TEXT
);
CREATE INDEX IF NOT EXISTS idx_org_memberships_status ON dmarket_org_memberships(status);
CREATE INDEX IF NOT EXISTS idx_org_memberships_member ON dmarket_org_memberships(member_id);

CREATE TABLE IF NOT EXISTS dmarket_org_client_requests (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    request_id TEXT NOT NULL UNIQUE,
    org_id TEXT,
    org_endpoint_id TEXT NOT NULL,
    product_id TEXT NOT NULL,
    offer_hash TEXT,
    request_type TEXT NOT NULL DEFAULT 'issue',
    term_days INTEGER NOT NULL DEFAULT 365,
    justification TEXT,
    status TEXT NOT NULL DEFAULT 'requested',
    review_note TEXT,
    created_at TEXT,
    updated_at TEXT
);
CREATE INDEX IF NOT EXISTS idx_org_client_requests_org ON dmarket_org_client_requests(org_id);
