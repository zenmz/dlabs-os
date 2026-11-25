-- Baseline migration for AiChat widget backend
-- Generated from Laravel migrations for sessions, messages, and agent confirmations

CREATE TABLE IF NOT EXISTS ai_chat_sessions (
    id TEXT PRIMARY KEY,
    claude_session_id TEXT NOT NULL,
    started INTEGER NOT NULL DEFAULT 0,
    message_count INTEGER NOT NULL DEFAULT 0,
    total_cost_usd REAL NOT NULL DEFAULT 0.0,
    last_message_at TEXT,
    peer_data_at TEXT,
    scope TEXT,
    created_at TEXT,
    updated_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_ai_chat_sessions_started ON ai_chat_sessions (started);

CREATE TABLE IF NOT EXISTS ai_chat_messages (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL,
    role TEXT NOT NULL,
    content TEXT NOT NULL,
    created_at TEXT,
    updated_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_ai_chat_messages_session_time ON ai_chat_messages (session_id, created_at);

CREATE TABLE IF NOT EXISTS ai_chat_agent_confirmations (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL DEFAULT 'action',
    target TEXT NOT NULL,
    peer TEXT,
    capability TEXT NOT NULL,
    project_ref TEXT,
    args TEXT NOT NULL,
    question TEXT,
    thread_id TEXT,
    summary TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    corr_id TEXT,
    result TEXT,
    decided_at TEXT,
    created_at TEXT,
    updated_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_ai_chat_confirmations_status ON ai_chat_agent_confirmations (status);
