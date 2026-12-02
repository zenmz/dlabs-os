use dlabs_p2p::P2pHandle;
use sqlx::{Row, SqlitePool};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

/// Tracks `topic -> slug` ownership for joined P2P topic docs, persisted in the core SQLite DB.
#[derive(Debug, Default)]
pub struct DocTopicStore {
    owners: RwLock<HashMap<String, String>>,
    core_db: RwLock<Option<SqlitePool>>,
}

impl DocTopicStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Attaches the core SQLite pool, creates `p2p_doc_topics` if absent, and loads persisted ownership rows.
    pub async fn attach_db(&self, pool: SqlitePool) -> Result<(), String> {
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS \"p2p_doc_topics\" (
                \"topic\" varchar not null primary key,
                \"slug\" varchar not null,
                \"created_at\" datetime not null default (datetime('now'))
            )",
        )
        .execute(&pool)
        .await
        .map_err(|e| format!("p2p-doc-topics-init: {e}"))?;
        sqlx::query(
            "CREATE INDEX IF NOT EXISTS \"p2p_doc_topics_slug_index\" on \"p2p_doc_topics\" (\"slug\")",
        )
        .execute(&pool)
        .await
        .map_err(|e| format!("p2p-doc-topics-index: {e}"))?;

        let rows = sqlx::query("SELECT topic, slug FROM p2p_doc_topics")
            .fetch_all(&pool)
            .await
            .map_err(|e| format!("p2p-doc-topics-load: {e}"))?;
        let mut loaded = HashMap::with_capacity(rows.len());
        for row in rows {
            let topic: String = row.try_get("topic").map_err(|e| format!("p2p-doc-topics-row: {e}"))?;
            let slug: String = row.try_get("slug").map_err(|e| format!("p2p-doc-topics-row: {e}"))?;
            loaded.insert(topic, slug);
        }
        *self.owners.write().await = loaded;
        *self.core_db.write().await = Some(pool);
        Ok(())
    }

    /// Records `topic -> slug` in memory and in the attached core DB.
    pub async fn record_join(&self, topic: &str, slug: &str) -> Result<(), String> {
        if let Some(pool) = self.core_db.read().await.clone() {
            sqlx::query(
                "INSERT INTO p2p_doc_topics (topic, slug) VALUES (?, ?)
                 ON CONFLICT(topic) DO UPDATE SET slug = excluded.slug",
            )
            .bind(topic)
            .bind(slug)
            .execute(&pool)
            .await
            .map_err(|e| format!("p2p-doc-topics-save: {e}"))?;
        }
        self.owners
            .write()
            .await
            .insert(topic.to_string(), slug.to_string());
        Ok(())
    }

    pub async fn owner(&self, topic: &str) -> Option<String> {
        self.owners.read().await.get(topic).cloned()
    }

    /// Drops every doc topic owned by `slug` (called on package uninstall).
    pub async fn drop_slug(&self, slug: &str) -> Result<(), String> {
        if let Some(pool) = self.core_db.read().await.clone() {
            drop_doc_topics_in_db(&pool, slug).await?;
        }
        self.owners.write().await.retain(|_, owner| owner != slug);
        Ok(())
    }
}

/// Removes persisted doc-topic ownership rows for `slug` when uninstalling a package.
pub async fn drop_doc_topics_in_db(pool: &SqlitePool, slug: &str) -> Result<(), String> {
    let exists: i64 = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'p2p_doc_topics')",
    )
    .fetch_one(pool)
    .await
    .unwrap_or(0);
    if exists != 0 {
        sqlx::query("DELETE FROM p2p_doc_topics WHERE slug = ?")
            .bind(slug)
            .execute(pool)
            .await
            .map_err(|e| format!("p2p-doc-topics-delete: {e}"))?;
    }
    Ok(())
}

/// Sends a direct mailbox message to a peer endpoint.
pub async fn p2p_mailbox_send(
    handle: Option<&Arc<P2pHandle>>,
    caller_slug: &str,
    recipient: &str,
    kind: &str,
    payload: &[u8],
) -> Result<(), String> {
    if let Some(p2p) = handle {
        let msg_id = uuid::Uuid::new_v4().to_string();
        let payload_str = String::from_utf8_lossy(payload);
        p2p.mailbox_send(recipient, caller_slug, kind, &msg_id, &payload_str)
            .await
            .map_err(|e| format!("p2p-mailbox-send-failed: {e}"))?;
    }
    Ok(())
}

/// Retrieves document entries or contents from the P2P document store.
pub async fn p2p_doc_get(handle: Option<&Arc<P2pHandle>>, doc_id: &str) -> Option<Vec<u8>> {
    if let Some(p2p) = handle
        && let Ok(entries) = p2p.doc_get_entries(doc_id).await
    {
        return serde_json::to_vec(&entries).ok();
    }
    None
}

/// Retrieves raw blob bytes from the P2P blob store by hash.
pub async fn p2p_blob_get(handle: Option<&Arc<P2pHandle>>, hash: &str) -> Option<Vec<u8>> {
    if let Some(p2p) = handle {
        return p2p.blob_get(hash).await.map(|b| b.to_vec());
    }
    None
}

/// This node's public P2P endpoint identity; empty without a node.
pub fn p2p_identity(handle: Option<&Arc<P2pHandle>>) -> String {
    handle.map(|p2p| p2p.endpoint_id().to_string()).unwrap_or_default()
}

/// Writes one doc key; values are encrypted by the node when the topic has a key.
pub async fn p2p_doc_put(handle: Option<&Arc<P2pHandle>>, topic: &str, key: &str, value: &str) -> Result<(), String> {
    let p2p = handle.ok_or("p2p-unavailable")?;
    p2p.doc_put(topic, key, value).await.map_err(|e| format!("p2p-doc-put-failed: {e}"))
}

/// Registers a topic encryption key (1:1 ECDH with `peer`, or a group `key_hex`).
pub async fn p2p_doc_set_key(
    handle: Option<&Arc<P2pHandle>>,
    topic: &str,
    peer: Option<&str>,
    key_hex: Option<&str>,
) -> Result<(), String> {
    let p2p = handle.ok_or("p2p-unavailable")?;
    p2p.doc_set_key(topic, peer, key_hex).await.map_err(|e| format!("p2p-doc-set-key-failed: {e}"))
}

/// Subscribes to `topic` with bootstrap `peers` and records package `slug` as its owner.
pub async fn p2p_doc_join(
    handle: Option<&Arc<P2pHandle>>,
    doc_topics: &DocTopicStore,
    slug: &str,
    topic: &str,
    peers: &[String],
) -> Result<(), String> {
    let p2p = handle.ok_or("p2p-unavailable")?;
    if topic.is_empty() {
        return Err("doc-join needs a topic".to_string());
    }
    p2p.doc_join(topic, peers)
        .await
        .map_err(|e| format!("p2p-doc-join-failed: {e}"))?;
    doc_topics.record_join(topic, slug).await?;
    Ok(())
}

/// Deletes one entry from `topic`.
pub async fn p2p_doc_delete(handle: Option<&Arc<P2pHandle>>, topic: &str, key: &str) -> Result<(), String> {
    let p2p = handle.ok_or("p2p-unavailable")?;
    p2p.doc_delete(topic, key)
        .await
        .map_err(|e| format!("p2p-doc-delete-failed: {e}"))
}

/// Writes many `(key, value)` entries to `topic` in one snapshot and broadcast, chunked at 100 entries.
pub async fn p2p_doc_put_many(
    handle: Option<&Arc<P2pHandle>>,
    topic: &str,
    entries: Vec<(String, String)>,
) -> Result<(), String> {
    let p2p = handle.ok_or("p2p-unavailable")?;
    for chunk in entries.chunks(100) {
        p2p.doc_put_many(topic, chunk.to_vec())
            .await
            .map_err(|e| format!("p2p-doc-put-many-failed: {e}"))?;
    }
    Ok(())
}

/// Returns all decrypted `(key, value)` entries of `topic`, sorted by key.
pub async fn p2p_doc_entries(
    handle: Option<&Arc<P2pHandle>>,
    topic: &str,
) -> Result<Vec<(String, String)>, String> {
    let p2p = handle.ok_or("p2p-unavailable")?;
    let map = p2p
        .doc_get_entries(topic)
        .await
        .map_err(|e| format!("p2p-doc-entries-failed: {e}"))?;
    let mut entries: Vec<(String, String)> = map.into_iter().collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(entries)
}

pub fn p2p_blob_has(handle: Option<&Arc<P2pHandle>>, hash: &str) -> bool {
    handle.is_some_and(|p2p| p2p.blob_has(hash))
}

pub async fn p2p_blob_pull(handle: Option<&Arc<P2pHandle>>, peer: &str, hash: &str) -> Result<(), String> {
    let p2p = handle.ok_or("p2p-unavailable")?;
    p2p.blob_pull(peer, hash).await.map_err(|e| format!("p2p-blob-pull-failed: {e}"))
}

/// The contact directory as a JSON array, stale contacts excluded; empty without a node.
pub async fn p2p_contacts(handle: Option<&Arc<P2pHandle>>) -> String {
    let contacts = match handle {
        Some(p2p) => p2p.contact_list(false).await,
        None => Vec::new(),
    };
    serde_json::Value::Array(contacts).to_string()
}

/// Sends a mailbox frame with an explicit app and message id; errors when no node runs.
pub async fn p2p_mailbox_send_frame(
    handle: Option<&Arc<P2pHandle>>,
    recipient: &str,
    app: &str,
    msg_type: &str,
    id: &str,
    payload_json: &str,
) -> Result<(), String> {
    let p2p = handle.ok_or("p2p-unavailable")?;
    p2p.mailbox_send(recipient, app, msg_type, id, payload_json)
        .await
        .map(|_| ())
        .map_err(|e| format!("p2p-mailbox-send-failed: {e}"))
}

/// Stores the bytes locally and streams them to `peer`; returns the blob id.
pub async fn p2p_blob_send(handle: Option<&Arc<P2pHandle>>, peer: &str, bytes: Vec<u8>, mime: &str) -> Result<String, String> {
    let p2p = handle.ok_or("p2p-unavailable")?;
    p2p.blob_send(peer, mime, bytes.into()).await.map_err(|e| format!("p2p-blob-send-failed: {e}"))
}

/// Stores bytes in this node's blob store under their sha256; returns the id.
pub fn p2p_blob_put_local(handle: Option<&Arc<P2pHandle>>, mime: &str, bytes: &[u8]) -> Result<String, String> {
    let p2p = handle.ok_or("p2p-unavailable")?;
    p2p.blob_put_local(mime, bytes)
}

/// The mime a stored blob was saved with, when it has one.
pub fn p2p_blob_mime(handle: Option<&Arc<P2pHandle>>, hash: &str) -> Option<String> {
    handle?.blob_mime(hash)
}

/// LAN neighbours as a JSON array (empty without a node).
pub async fn p2p_lan_neighbors(handle: Option<&Arc<P2pHandle>>) -> String {
    let Some(p2p) = handle else { return "[]".to_string() };
    serde_json::Value::Array(p2p.lan_neighbors().await).to_string()
}

/// Endpoint ids online right now as a JSON array.
pub async fn p2p_online_peers(handle: Option<&Arc<P2pHandle>>) -> String {
    let Some(p2p) = handle else { return "[]".to_string() };
    serde_json::json!(p2p.online_peer_ids().await).to_string()
}

/// Adds a contact; trust is never granted from a guest, only from an mDNS neighbor or a verified QR.
pub async fn p2p_contact_upsert(handle: Option<&Arc<P2pHandle>>, endpoint: &str, trusted: bool) -> Result<(), String> {
    let p2p = handle.ok_or("p2p-unavailable")?;
    if trusted {
        return Err("trusted contacts come from an mDNS neighbor or a verified QR, not from a package".to_string());
    }
    p2p.contact_add(endpoint, false, None).await.map_err(|e| format!("p2p-contact-upsert-failed: {e}"))
}

pub async fn p2p_feed_subscribe(handle: Option<&Arc<P2pHandle>>, feed_id: &str, members: &[String]) -> Result<(), String> {
    let p2p = handle.ok_or("p2p-unavailable")?;
    if feed_id.is_empty() {
        return Err("feed-subscribe needs a feed id".to_string());
    }
    p2p.feed_subscribe(feed_id, members).await.map_err(|e| format!("p2p-feed-subscribe-failed: {e}"))
}

pub async fn p2p_feed_append(handle: Option<&Arc<P2pHandle>>, app: &str, feed_id: &str, payload: &[u8]) -> Result<String, String> {
    let p2p = handle.ok_or("p2p-unavailable")?;
    if feed_id.is_empty() {
        return Err("feed-append needs a feed id".to_string());
    }
    p2p.feed_append(app, feed_id, payload, &[]).await.map_err(|e| format!("p2p-feed-append-failed: {e}"))
}

pub fn p2p_blob_pin(handle: Option<&Arc<P2pHandle>>, hash: &str, pinned: bool) -> Result<(), String> {
    let p2p = handle.ok_or("p2p-unavailable")?;
    p2p.blob_pin(hash, pinned).map(|_| ()).map_err(|e| format!("p2p-blob-pin-failed: {e}"))
}
