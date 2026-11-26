-- Core notifications (reference migration 2026_11_26_100000_create_sdk_notifications_table).
CREATE TABLE IF NOT EXISTS "sdk_notifications" ("id" varchar not null, "source" varchar not null, "kind" varchar not null, "dedupe_key" varchar, "group_key" varchar, "title" varchar, "body" text, "title_key" varchar, "body_key" varchar, "params" text, "level" varchar not null default 'info', "priority" varchar not null default 'normal', "icon" varchar, "intent" text, "meta" text, "created_at" datetime not null, "read_at" datetime, "delivered_at" datetime, primary key ("id"));
CREATE UNIQUE INDEX IF NOT EXISTS "sdk_notifications_source_dedupe_key_unique" on "sdk_notifications" ("source", "dedupe_key");
CREATE INDEX IF NOT EXISTS "sdk_notifications_read_at_id_index" on "sdk_notifications" ("read_at", "id");
CREATE INDEX IF NOT EXISTS "sdk_notifications_source_kind_index" on "sdk_notifications" ("source", "kind");
