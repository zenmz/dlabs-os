//! Configuration for the Pusher-compatible realtime server.

#[derive(Debug, Clone)]
pub struct RealtimeConfig {
    pub app_id: String,
    pub app_key: String,
    pub app_secret: String,
    pub host: String,
    pub port: u16,
    pub activity_timeout_secs: u64,
}

/// Local placeholder credentials for tests; nodes pass their generated `[realtime]` keys from `config.toml`.
impl Default for RealtimeConfig {
    fn default() -> Self {
        Self {
            app_id: "1000000".to_string(),
            app_key: "local-app-key".to_string(),
            app_secret: "local-app-secret".to_string(),
            host: "127.0.0.1".to_string(),
            port: 8081,
            activity_timeout_secs: 30,
        }
    }
}
