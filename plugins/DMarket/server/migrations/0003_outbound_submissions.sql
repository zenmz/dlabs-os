-- Publisher -> signer submissions: the zip travels as a pinned blob, the row records where it went and why.
CREATE TABLE IF NOT EXISTS dmarket_outbound_submissions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    submission_id TEXT NOT NULL UNIQUE,
    target_signer_endpoint_id TEXT,
    product_id TEXT NOT NULL,
    display_name TEXT NOT NULL,
    payload_json TEXT NOT NULL,
    artifact_path TEXT,
    artifact_sha256 TEXT,
    artifact_size INTEGER,
    status TEXT NOT NULL DEFAULT 'pending_review',
    delivery TEXT NOT NULL DEFAULT 'local',
    reviewer_note TEXT,
    reviewed_at TEXT,
    created_at TEXT,
    updated_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_dmarket_submissions_status ON dmarket_outbound_submissions (status, created_at);
