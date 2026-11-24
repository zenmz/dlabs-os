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

impl Default for RealtimeConfig {
    fn default() -> Self {
        Self {
            app_id: "3493283".to_string(),
            app_key: "d3db9562f9cf85ce0d29".to_string(),
            app_secret: "bbf9d8130bcdf235c8c4".to_string(),
            host: "127.0.0.1".to_string(),
            port: 8081,
            activity_timeout_secs: 30,
        }
    }
}

impl RealtimeConfig {
    /// Loads configuration from environment variables with built-in fallbacks.
    #[must_use]
    pub fn from_env() -> Self {
        let app_id = std::env::var("REVERB_APP_ID")
            .or_else(|_| std::env::var("PUSHER_APP_ID"))
            .unwrap_or_else(|_| "3493283".to_string());

        let app_key = std::env::var("REVERB_APP_KEY")
            .or_else(|_| std::env::var("PUSHER_APP_KEY"))
            .unwrap_or_else(|_| "d3db9562f9cf85ce0d29".to_string());

        let app_secret = std::env::var("REVERB_APP_SECRET")
            .or_else(|_| std::env::var("PUSHER_APP_SECRET"))
            .unwrap_or_else(|_| "bbf9d8130bcdf235c8c4".to_string());

        let host = std::env::var("REVERB_SERVER_HOST")
            .or_else(|_| std::env::var("REVERB_HOST"))
            .unwrap_or_else(|_| "127.0.0.1".to_string());

        let port = std::env::var("REVERB_SERVER_PORT")
            .or_else(|_| std::env::var("REVERB_PORT"))
            .ok()
            .and_then(|p| p.parse::<u16>().ok())
            .unwrap_or(8081);

        Self {
            app_id,
            app_key,
            app_secret,
            host,
            port,
            activity_timeout_secs: 30,
        }
    }
}
