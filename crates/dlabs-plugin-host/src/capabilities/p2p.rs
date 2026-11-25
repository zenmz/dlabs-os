use dlabs_p2p::P2pHandle;
use std::sync::Arc;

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

/// Retrieves this node's public P2P endpoint identity.
pub fn p2p_identity(handle: Option<&Arc<P2pHandle>>) -> String {
    if let Some(p2p) = handle {
        p2p.endpoint_id().to_string()
    } else {
        "mock-p2p-node-identity".to_string()
    }
}
