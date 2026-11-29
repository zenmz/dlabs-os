//! Blob pulls for storefront images: a buyer without the bytes asks the seller through the package job queue.

use dlabs_plugin_sdk::capabilities::{bus, kv, p2p};
use serde_json::{Value, json};

/// Guest job name registered in `lib.rs`; the queue type is `dmarket.pull-blob`.
pub const PULL_JOB: &str = "pull-blob";
/// One pull per peer and blob within this window: a repeated 404 must not spam the queue.
const PULL_TTL_SECONDS: u64 = 120;

fn pull_key(peer: &str, blob_id: &str) -> String {
    format!("dmarket:blob-pull:{peer}:{blob_id}")
}

/// Requests `blob_id` from `peer` unless it is here already or a pull is queued; pins it when it lands.
pub fn queue_pull(peer: &str, blob_id: &str) {
    if peer.is_empty() || !crate::storefront::is_sha256(blob_id) {
        return;
    }
    if p2p::blob::has(blob_id) {
        let _ = p2p::blob::pin(blob_id, true);
        return;
    }
    let key = pull_key(peer, blob_id);
    if kv::get(&key).is_some() {
        return;
    }
    let _ = kv::set(&key, "queued", Some(PULL_TTL_SECONDS));
    if let Err(error) = bus::enqueue_json(PULL_JOB, &json!({ "peer": peer, "blob_id": blob_id }), None) {
        dlabs_plugin_sdk::capabilities::log::warn(&format!("dmarket: blob pull enqueue failed: {error}"));
    }
}

/// Entry point of the `pull-blob` job: a still-missing blob returns `Err`, so the worker retries with backoff.
pub fn run_pull(payload_json: &str) -> Result<String, String> {
    let payload: Value = serde_json::from_str(payload_json).map_err(|e| format!("pull-blob payload: {e}"))?;
    let peer = payload.get("peer").and_then(Value::as_str).unwrap_or_default();
    let blob_id = payload.get("blob_id").and_then(Value::as_str).unwrap_or_default();
    if !crate::storefront::is_sha256(blob_id) {
        return Err("pull-blob needs a sha256 blob_id".to_string());
    }
    if !p2p::blob::has(blob_id) {
        p2p::blob::pull(peer, blob_id)?;
    }
    if !p2p::blob::has(blob_id) {
        return Err(format!("blob {blob_id} is still missing after the pull"));
    }
    p2p::blob::pin(blob_id, true)?;
    let _ = kv::delete(&pull_key(peer, blob_id));
    Ok(json!({ "blob_id": blob_id, "pinned": true }).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_malformed_pull_is_refused_before_touching_the_network() {
        assert!(run_pull(r#"{"peer":"p","blob_id":"nope"}"#).is_err());
        assert!(run_pull("not json").is_err());
    }

    #[test]
    fn the_pull_key_names_the_peer_and_the_blob() {
        assert_eq!(pull_key("peer-1", "ab"), "dmarket:blob-pull:peer-1:ab");
    }
}
