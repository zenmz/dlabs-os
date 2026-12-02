-- Maps joined P2P doc topics to the owning package slug so doc `change` events route across restarts.
CREATE TABLE IF NOT EXISTS "p2p_doc_topics" (
    "topic" varchar not null primary key,
    "slug" varchar not null,
    "created_at" datetime not null default (datetime('now'))
);
CREATE INDEX IF NOT EXISTS "p2p_doc_topics_slug_index" on "p2p_doc_topics" ("slug");
