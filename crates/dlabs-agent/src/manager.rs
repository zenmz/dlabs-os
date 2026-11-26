//! Session pool (port of aichatd session_manager.py): LRU cap, idle eviction, model-list cache.

use crate::driver::AgentDriver;
use crate::driver::anthropic_api::AnthropicApiDriver;
use crate::driver::claude_cli::ClaudeCliDriver;
use crate::error::AgentError;
use crate::permission::PermissionChecker;
use crate::session::AgentSession;
use crate::provider::{self, Providers, SessionPool};
use crate::types::{McpServerConfig, ModelInfo, SessionConfig};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, RwLock};
use async_trait::async_trait;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;


const MODELS_PROBE_TIMEOUT: Duration = Duration::from_secs(15);
const MODELS_EMPTY_TTL: Duration = Duration::from_secs(60);

struct FallbackDriver {
    primary: Arc<dyn AgentDriver>,
    fallback: Arc<dyn AgentDriver>,
}

#[async_trait]
impl AgentDriver for FallbackDriver {
    async fn run_turn(
        &self,
        config: &SessionConfig,
        history: &[crate::types::Message],
        prompt: &str,
        event_tx: mpsc::Sender<crate::types::AgentEvent>,
        cancel: CancellationToken,
        permission_checker: Option<Arc<dyn PermissionChecker>>,
    ) -> Result<crate::types::TurnResult, AgentError> {
        match self.primary.run_turn(
            config,
            history,
            prompt,
            event_tx.clone(),
            cancel.clone(),
            permission_checker.clone(),
        ).await {
            Ok(result) => Ok(result),
            Err(primary_error) if !cancel.is_cancelled() => {
                tracing::debug!("Primary agent driver failed: {primary_error}; trying fallback");
                self.fallback.run_turn(config, history, prompt, event_tx, cancel, permission_checker).await
            }
            Err(error) => Err(error),
        }
    }

    async fn probe_models(&self) -> Result<Vec<ModelInfo>, AgentError> {
        match self.primary.probe_models().await {
            Ok(models) => Ok(models),
            Err(primary_error) => {
                tracing::debug!("Primary model probe failed: {primary_error}; trying fallback");
                self.fallback.probe_models().await
            }
        }
    }
}

#[derive(Default)]
struct ModelCache {
    models: Option<Vec<ModelInfo>>,
    empty_until: Option<Instant>,
}

/// The core's own `dlabs` MCP endpoint and its bearer token.
#[derive(Clone)]
struct DlabsMcp {
    url: String,
    token: String,
}

/// Thread-safe manager coordinating agent sessions over one execution driver.
pub struct AgentManager {
    sessions: Arc<RwLock<HashMap<String, Arc<Mutex<AgentSession>>>>>,
    driver: Arc<dyn AgentDriver>,
    cli: Option<ClaudeCliDriver>,
    default_permission_checker: Option<Arc<dyn PermissionChecker>>,
    max_sessions: usize,
    idle_ttl: Option<Duration>,
    models: Mutex<ModelCache>,
    providers: Arc<Providers>,
    dlabs_mcp: Option<DlabsMcp>,
}

impl std::fmt::Debug for AgentManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentManager")
            .field("max_sessions", &self.max_sessions)
            .finish_non_exhaustive()
    }
}

impl AgentManager {
    pub const DEFAULT_MAX_SESSIONS: usize = 20;
    pub const DEFAULT_IDLE_TTL_SECONDS: u64 = 1800;

    pub fn new(driver: Arc<dyn AgentDriver>) -> Self {
        let max_sessions = env_number("AICHATD_MAX_SESSIONS").unwrap_or(Self::DEFAULT_MAX_SESSIONS as i64).max(1) as usize;
        let idle_ttl = match env_number("AICHATD_IDLE_TTL_SECONDS").unwrap_or(Self::DEFAULT_IDLE_TTL_SECONDS as i64) {
            n if n > 0 => Some(Duration::from_secs(n as u64)),
            _ => None,
        };
        let pool = SessionPool::new(max_sessions, idle_ttl.unwrap_or(Duration::from_secs(Self::DEFAULT_IDLE_TTL_SECONDS)));
        Self {
            sessions: Arc::new(RwLock::new(HashMap::new())),
            driver,
            cli: None,
            default_permission_checker: None,
            max_sessions,
            idle_ttl,
            models: Mutex::new(ModelCache::default()),
            providers: Arc::new(Providers::new(provider::registry(), pool)),
            dlabs_mcp: None,
        }
    }

    /// Replaces the non-Claude provider registry (tests point it at fake CLIs).
    pub fn with_providers(mut self, providers: Providers) -> Self {
        self.providers = Arc::new(providers);
        self
    }

    pub fn providers(&self) -> Arc<Providers> {
        self.providers.clone()
    }

    /// Uses fallback driver when primary turn execution or model probing fails.
    pub fn with_fallback(mut self, fallback: Arc<dyn AgentDriver>) -> Self {
        self.driver = Arc::new(FallbackDriver {
            primary: self.driver,
            fallback,
        });
        self
    }

    /// Claude CLI when installed (keeps the owner's subscription login), else the direct API driver (plan D9).
    pub fn detect() -> Self {
        let cli = ClaudeCliDriver::new();
        if cli.is_available() {
            let mut manager = Self::new(Arc::new(cli.clone()));
            manager.cli = Some(cli);
            manager
        } else {
            Self::new(Arc::new(AnthropicApiDriver::new(std::env::var("ANTHROPIC_API_KEY").ok())))
        }
    }

    pub fn for_config(config: &dlabs_config::Config) -> Self {
        let url = format!("http://127.0.0.1:{}/mcp/dlabs", config.ports.core);
        Self::detect().with_dlabs_mcp(url, config.secrets.mcp_token.clone())
    }

    /// The core's `dlabs` MCP endpoint; owner turns that name it get its token here, so packages never hold it.
    pub fn with_dlabs_mcp(mut self, url: impl Into<String>, token: Option<String>) -> Self {
        self.dlabs_mcp = token.filter(|t| !t.is_empty()).map(|token| DlabsMcp { url: url.into(), token });
        self
    }

    /// Adds the bearer token to each server of an owner turn that points at the core's `dlabs` endpoint.
    pub fn authorize_mcp(&self, servers: &mut HashMap<String, McpServerConfig>) {
        let Some(dlabs) = &self.dlabs_mcp else { return };
        for server in servers.values_mut().filter(|s| s.url.as_deref() == Some(dlabs.url.as_str())) {
            server
                .headers
                .get_or_insert_with(HashMap::new)
                .insert("Authorization".to_string(), format!("Bearer {}", dlabs.token));
        }
    }

    pub fn with_permission_checker(mut self, checker: Arc<dyn PermissionChecker>) -> Self {
        self.default_permission_checker = Some(checker);
        self
    }

    pub fn with_max_sessions(mut self, max: usize) -> Self {
        self.max_sessions = max.max(1);
        self
    }

    pub fn with_idle_ttl(mut self, ttl: Option<Duration>) -> Self {
        self.idle_ttl = ttl;
        self
    }

    pub fn driver(&self) -> Arc<dyn AgentDriver> {
        self.driver.clone()
    }

    /// The CLI driver when this manager drives the Claude CLI.
    pub fn cli(&self) -> Option<&ClaudeCliDriver> {
        self.cli.as_ref()
    }

    pub async fn active_count(&self) -> usize {
        self.sessions.read().await.len()
    }

    /// Drops every cached session and the model cache (after plugin install/uninstall).
    pub async fn invalidate_all(&self) -> usize {
        *self.models.lock().await = ModelCache::default();
        let mut map = self.sessions.write().await;
        let count = map.len();
        for (_, session) in map.drain() {
            session.lock().await.cancel_active_turn();
        }
        count
    }

    pub async fn remove_session(&self, session_id: &str) -> bool {
        let removed = self.sessions.write().await.remove(session_id);
        match removed {
            Some(session) => {
                session.lock().await.cancel_active_turn();
                true
            }
            None => false,
        }
    }

    /// Existing session (mode must match) or a new one; idle LRU sessions make room, busy ones are never evicted.
    pub async fn get_or_create(&self, config: SessionConfig) -> Result<Arc<Mutex<AgentSession>>, AgentError> {
        let session_id = config.session_id.clone();
        let mut map = self.sessions.write().await;
        if let Some(existing) = map.get(&session_id) {
            let isolated = match existing.try_lock() {
                Ok(s) => s.is_isolated(),
                Err(_) => existing.lock().await.is_isolated(),
            };
            if isolated != config.isolated {
                return Err(AgentError::SessionModeConflict(session_id));
            }
            let existing = existing.clone();
            existing.lock().await.refresh_config(config);
            return Ok(existing);
        }
        while map.len() >= self.max_sessions {
            let oldest = map
                .iter()
                .filter_map(|(id, s)| s.try_lock().ok().map(|s| (id.clone(), s.last_used())))
                .min_by_key(|(_, t)| *t)
                .map(|(id, _)| id);
            match oldest {
                Some(id) => {
                    map.remove(&id);
                }
                None => break,
            }
        }
        let session = Arc::new(Mutex::new(AgentSession::new(
            config,
            self.driver.clone(),
            self.default_permission_checker.clone(),
        )));
        map.insert(session_id, session.clone());
        Ok(session)
    }

    /// Evicts sessions idle longer than the TTL; a session mid-turn holds its lock and is skipped.
    pub async fn sweep_idle(&self) -> usize {
        let Some(ttl) = self.idle_ttl else { return 0 };
        let mut map = self.sessions.write().await;
        let stale: Vec<String> = map
            .iter()
            .filter_map(|(id, s)| s.try_lock().ok().filter(|s| s.last_used().elapsed() > ttl).map(|_| id.clone()))
            .collect();
        for id in &stale {
            map.remove(id);
        }
        stale.len()
    }

    /// Periodic idle eviction, like aichatd's eviction loop.
    pub fn start_eviction_loop(self: &Arc<Self>) -> Option<tokio::task::JoinHandle<()>> {
        let ttl = self.idle_ttl?;
        let manager = Arc::downgrade(self);
        let period = (ttl / 4).clamp(Duration::from_secs(1), Duration::from_secs(60));
        Some(tokio::spawn(async move {
            let mut tick = tokio::time::interval(period);
            loop {
                tick.tick().await;
                let Some(m) = manager.upgrade() else { break };
                m.sweep_idle().await;
            }
        }))
    }

    /// Model menu from the driver; cached until invalidated, an empty or failed probe is not retried for a minute.
    pub async fn models(&self) -> Result<Vec<ModelInfo>, AgentError> {
        let mut cache = self.models.lock().await;
        if let Some(models) = &cache.models {
            return Ok(models.clone());
        }
        if cache.empty_until.is_some_and(|t| Instant::now() < t) {
            return Ok(Vec::new());
        }
        let probed = tokio::time::timeout(MODELS_PROBE_TIMEOUT, self.driver.probe_models())
            .await
            .unwrap_or_else(|_| Err(AgentError::Process("TimeoutError()".into())));
        match probed {
            Ok(found) if !found.is_empty() => {
                cache.models = Some(found.clone());
                Ok(found)
            }
            Ok(_) => {
                cache.empty_until = Some(Instant::now() + MODELS_EMPTY_TTL);
                Ok(Vec::new())
            }
            Err(e) => {
                cache.empty_until = Some(Instant::now() + MODELS_EMPTY_TTL);
                Err(e)
            }
        }
    }

    pub async fn probe_models(&self) -> Result<Vec<ModelInfo>, AgentError> {
        self.models().await
    }
}

fn env_number(key: &str) -> Option<i64> {
    let raw = std::env::var(key).ok()?;
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    raw.parse().map_err(|_| tracing::warn!("{key}={raw:?} is not a valid integer; using the default.")).ok()
}
