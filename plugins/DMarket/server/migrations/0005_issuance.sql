-- The seller's own issuer forest: the chain head it must continue, the events it published,
-- and the private payload vault a bundle is assembled from.
CREATE TABLE IF NOT EXISTS dmarket_issuer_state (
    issuer_pubkey TEXT PRIMARY KEY,
    sequence INTEGER NOT NULL DEFAULT 0,
    prev_event_hash TEXT,
    issue_counter INTEGER NOT NULL DEFAULT 0,
    updated_at TEXT
);

CREATE TABLE IF NOT EXISTS dmarket_issuer_events (
    event_hash TEXT PRIMARY KEY,
    issuer_pubkey TEXT NOT NULL,
    sequence INTEGER NOT NULL,
    event_json TEXT NOT NULL,
    created_at TEXT
);

CREATE TABLE IF NOT EXISTS dmarket_license_payloads (
    commitment TEXT PRIMARY KEY,
    license_id TEXT NOT NULL,
    issuer_pubkey TEXT NOT NULL,
    order_ref_hash TEXT,
    payload_json TEXT NOT NULL,
    created_at TEXT
);
