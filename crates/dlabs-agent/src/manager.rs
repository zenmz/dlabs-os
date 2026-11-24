//! Session pool lifecycle management and automatic driver fallback selection.

use crate::driver::anthropic_api::AnthropicApiDriver;
use crate::driver::claude_cli::ClaudeCliDriver;
use crate::driver::AgentDriver;
use crate::error::AgentError;
use crate::permission::PermissionChecker;
use crate::session::AgentSession;
use crate::types::{ModelInfo, SessionConfig};
use dlabs_config::Config;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{Mutex, RwLock};

/// Thread-safe manager coordinating in-memory agent sessions and driver selection.
pub struct AgentManager {
    sessions: Arc<RwLock<HashMap<String, Arc<Mutex<AgentSession>>>>>,
    driver: Arc<dyn AgentDriver>,
    fallback_driver: Option<Arc<dyn AgentDriver>>,
    default_permission_checker: Option<Arc<dyn PermissionChecker>>,
    max_sessions: usize,
}

impl std::fmt::Debug for AgentManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentManager")
            .field("max_sessions", &self.max_sessions)
            .finish_non_exhaustive()
    }
}

impl AgentManager {
    pub const DEFAULT_MAX_SESSIONS: usize = 50;

    pub fn new(driver: Arc<dyn AgentDriver>) -> Self {
        Self {
            sessions: Arc::new(RwLock::new(HashMap::new())),
            driver,
            fallback_driver: None,
            default_permission_checker: None,
            max_sessions: Self::DEFAULT_MAX_SESSIONS,
        }
    }

    pub fn with_fallback(mut self, fallback: Arc<dyn AgentDriver>) -> Self {
        self.fallback_driver = Some(fallback);
        self
    }

    pub fn with_permission_checker(mut self, checker: Arc<dyn PermissionChecker>) -> Self {
        self.default_permission_checker = Some(checker);
        self
    }

    pub fn with_max_sessions(mut self, max: usize) -> Self {
        self.max_sessions = max;
        self
    }

    /// Creates an AgentManager resolving driver priority from host environment.
    pub fn for_config(_config: &Config) -> Self {
        let cli = ClaudeCliDriver::new();
        let api_key = std::env::var("ANTHROPIC_API_KEY").ok();
        let fallback_api = AnthropicApiDriver::new(api_key);

        if cli.is_available() {
            Self::new(Arc::new(cli)).with_fallback(Arc::new(fallback_api))
        } else {
            Self::new(Arc::new(fallback_api))
        }
    }

    pub fn driver(&self) -> Arc<dyn AgentDriver> {
        self.driver.clone()
    }

    pub fn fallback_driver(&self) -> Option<Arc<dyn AgentDriver>> {
        self.fallback_driver.clone()
    }

    pub async fn active_count(&self) -> usize {
        self.sessions.read().await.len()
    }

    /// Clears all cached sessions (e.g. after plugin install/uninstall or memory reset).
    pub async fn invalidate_all(&self) -> usize {
        let mut map = self.sessions.write().await;
        let count = map.len();
        for (_, session_mutex) in map.drain() {
            let mut session = session_mutex.lock().await;
            session.cancel_active_turn();
        }
        count
    }

    /// Removes an individual session.
    pub async fn remove_session(&self, session_id: &str) -> bool {
        let mut map = self.sessions.write().await;
        if let Some(session_mutex) = map.remove(session_id) {
            let mut session = session_mutex.lock().await;
            session.cancel_active_turn();
            true
        } else {
            false
        }
    }

    /// Retrieves an existing session or creates a new one, evicting the least-recently-used if capacity is reached.
    pub async fn get_or_create(
        &self,
        config: SessionConfig,
    ) -> Result<Arc<Mutex<AgentSession>>, AgentError> {
        let session_id = config.session_id.clone();
        let is_isolated = config.isolated;

        // Check if session already exists
        {
            let map = self.sessions.read().await;
            if let Some(existing) = map.get(&session_id) {
                let sess = existing.lock().await;
                if sess.is_isolated() != is_isolated {
                    return Err(AgentError::SessionModeConflict(session_id));
                }
                drop(sess);
                return Ok(existing.clone());
            }
        }

        // Acquire write lock to insert new session
        let mut map = self.sessions.write().await;
        if let Some(existing) = map.get(&session_id) {
            let sess = existing.lock().await;
            if sess.is_isolated() != is_isolated {
                return Err(AgentError::SessionModeConflict(session_id));
            }
            drop(sess);
            return Ok(existing.clone());
        }

        // LRU eviction if full
        if map.len() >= self.max_sessions {
            let mut oldest_id = None;
            let mut oldest_time = std::time::Instant::now();

            for (id, sess_mutex) in map.iter() {
                let sess = sess_mutex.lock().await;
                if sess.last_used() <= oldest_time {
                    oldest_time = sess.last_used();
                    oldest_id = Some(id.clone());
                }
            }

            if let Some(ref evict_id) = oldest_id
                && let Some(evicted) = map.remove(evict_id) {
                    let mut sess = evicted.lock().await;
                    sess.cancel_active_turn();
                }
        }

        let session = AgentSession::new(
            config,
            self.driver.clone(),
            self.default_permission_checker.clone(),
        );
        let arc_session = Arc::new(Mutex::new(session));
        map.insert(session_id, arc_session.clone());

        Ok(arc_session)
    }

    /// Probes supported models using the active driver.
    pub async fn probe_models(&self) -> Result<Vec<ModelInfo>, AgentError> {
        self.driver.probe_models().await
    }
}
