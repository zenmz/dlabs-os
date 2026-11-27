use async_trait::async_trait;

/// Host side of the `notify` hostcalls: the core notification store, shared with a package's own HTTPS calls.
#[async_trait]
pub trait NotifySink: Send + Sync {
    /// Stores a notification for `source`; returns its id (empty when a dedupe key already exists).
    async fn send(&self, source: &str, payload_json: &str) -> Result<String, String>;

    async fn stop_ringtone(&self) -> Result<(), String>;
}
