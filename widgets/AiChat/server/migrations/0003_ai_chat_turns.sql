-- Owner turns run in the background: the row is the turn's state, so a long reply never holds the web request.
-- `closing` is the claim between the poll and the bookkeeping; `review_before` restores the MEMORY guard when the
-- turn brought member data in, and is cleared once applied.

CREATE TABLE ai_chat_turns (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL,
    provider TEXT NOT NULL DEFAULT 'claude',
    status TEXT NOT NULL DEFAULT 'running',
    text TEXT NOT NULL,
    review_before TEXT,
    reply TEXT,
    usage TEXT,
    cost_usd REAL,
    error TEXT,
    peer_data INTEGER NOT NULL DEFAULT 0,
    finished_at TEXT,
    created_at TEXT,
    updated_at TEXT
);

CREATE INDEX idx_ai_chat_turns_session ON ai_chat_turns(session_id);
CREATE INDEX idx_ai_chat_turns_status ON ai_chat_turns(status);
