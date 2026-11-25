-- DChat baseline migration
CREATE TABLE IF NOT EXISTS dchat_groups (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    owner_endpoint_id TEXT NOT NULL,
    topic TEXT NOT NULL,
    gid TEXT NOT NULL,
    title TEXT NOT NULL,
    members TEXT NOT NULL,
    admins TEXT DEFAULT '[]',
    avatar TEXT,
    keys TEXT NOT NULL,
    key_rotated_ms INTEGER DEFAULT 0,
    created_ms INTEGER DEFAULT 0,
    updated_ms INTEGER DEFAULT 0,
    created_at TEXT,
    updated_at TEXT,
    UNIQUE(owner_endpoint_id, topic)
);

CREATE TABLE IF NOT EXISTS dchat_package_jobs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    job_id TEXT UNIQUE NOT NULL,
    direction TEXT NOT NULL,
    peer_endpoint_id TEXT NOT NULL,
    slug TEXT NOT NULL,
    type TEXT NOT NULL,
    name TEXT,
    version TEXT,
    artifact_sha256 TEXT NOT NULL,
    artifact_path TEXT,
    size INTEGER NOT NULL,
    state TEXT NOT NULL,
    reason TEXT,
    offer_expires_at TEXT,
    decided_at TEXT,
    created_at TEXT,
    updated_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_dchat_package_jobs_dir_state ON dchat_package_jobs(direction, state);

CREATE TABLE IF NOT EXISTS dchat_auto_senders (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    endpoint_id TEXT UNIQUE NOT NULL,
    label TEXT,
    enabled_at TEXT NOT NULL,
    created_at TEXT,
    updated_at TEXT
);
