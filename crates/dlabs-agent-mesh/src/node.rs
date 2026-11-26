use async_trait::async_trait;
use serde_json::Value;

/// What the mesh needs from the embedded P2P node and the realtime server.
#[async_trait]
pub trait MeshNode: Send + Sync {
    /// This node's endpoint id; empty when the node is not running.
    fn endpoint_id(&self) -> String;

    /// Sends one mailbox message (`payload` is JSON-encoded on the wire).
    async fn send(&self, to: &str, app: &str, msg_type: &str, id: &str, payload: &Value) -> Result<(), String>;

    /// Endpoint ids of the contact directory, stale contacts included; an error means the directory is unreadable.
    async fn contacts(&self) -> Result<Vec<String>, String>;

    /// Pushes a browser event; a no-op when realtime is not running.
    async fn broadcast(&self, channel: &str, event: &str, data: &Value);
}
