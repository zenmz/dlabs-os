use std::collections::HashMap;
use tokio::sync::RwLock;

/// Retrieve a setting value by key.
pub async fn settings_get(settings: &RwLock<HashMap<String, String>>, key: &str) -> Option<String> {
    settings.read().await.get(key).cloned()
}
