-- Sessions are no longer Claude-only: the daemon key is provider-neutral, the provider is locked once a chat runs,
-- and the provider's own session id (agy, Codex) is kept to resume the conversation.

ALTER TABLE ai_chat_sessions RENAME COLUMN claude_session_id TO agent_session_id;
ALTER TABLE ai_chat_sessions ADD COLUMN provider TEXT NOT NULL DEFAULT 'claude';
ALTER TABLE ai_chat_sessions ADD COLUMN provider_session_id TEXT;
UPDATE ai_chat_sessions SET provider_session_id = agent_session_id;
