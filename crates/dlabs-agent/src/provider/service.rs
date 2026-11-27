//! aichatd's non-Claude path: driver registry, session pool and model cache behind the HTTP routes.

use super::{
    ProviderDriver, ProviderTurn, SessionPool, SessionSpec, TurnCode, TurnError, WriteGuard, agy, cap_names, isolated_ok, registry, require,
};
use crate::types::ModelInfo;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;

impl std::fmt::Debug for Providers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Providers").field("drivers", &self.drivers.keys().collect::<Vec<_>>()).finish_non_exhaustive()
    }
}

pub struct Providers {
    drivers: HashMap<&'static str, Arc<dyn ProviderDriver>>,
    pub pool: SessionPool,
    models: Mutex<HashMap<String, Vec<ModelInfo>>>,
}

impl Default for Providers {
    fn default() -> Self {
        Self::new(registry(), SessionPool::default())
    }
}

/// One turn's request, as `/messages` carries it.
#[derive(Debug, Default)]
pub struct TurnRequest {
    pub key: String,
    pub text: String,
    pub started: bool,
    pub ephemeral: bool,
    pub spec: SessionSpec,
}

impl Providers {
    pub fn new(drivers: HashMap<&'static str, Arc<dyn ProviderDriver>>, pool: SessionPool) -> Self {
        Self { drivers, pool, models: Mutex::new(HashMap::new()) }
    }

    pub fn driver(&self, provider: &str) -> Option<Arc<dyn ProviderDriver>> {
        self.drivers.get(provider).cloned()
    }

    /// `/healthz` `providers` entries for every non-Claude driver.
    pub fn health(&self) -> serde_json::Map<String, Value> {
        let mut names: Vec<&&str> = self.drivers.keys().collect();
        names.sort();
        names
            .into_iter()
            .map(|name| {
                let d = &self.drivers[*name];
                let binary = d.binary().map(|p| p.to_string_lossy().into_owned());
                let reason = d.unavailable_reason();
                (
                    (*name).to_string(),
                    json!({
                        "available": reason.is_none(),
                        "reason": reason,
                        "binary": binary,
                        "capabilities": cap_names(&d.capabilities()),
                        "isolated_ok": isolated_ok(d.as_ref()),
                        "experimental": d.experimental(),
                    }),
                )
            })
            .collect()
    }

    fn unavailable(provider: &str) -> TurnError {
        TurnError::new(TurnCode::ProviderUnavailable, format!("The {provider} CLI was not found by aichatd."))
    }

    /// The CLI's model list; an empty answer is not cached.
    pub async fn models(&self, provider: &str) -> Result<Vec<ModelInfo>, TurnError> {
        if let Some(found) = self.models.lock().await.get(provider) {
            return Ok(found.clone());
        }
        let driver = self.driver(provider).ok_or_else(|| Self::unavailable(provider))?;
        if let Some(reason) = driver.unavailable_reason() {
            return Err(TurnError::new(TurnCode::ProviderUnavailable, reason));
        }
        let found = driver.models().await;
        if !found.is_empty() {
            self.models.lock().await.insert(provider.to_string(), found.clone());
        }
        Ok(found)
    }

    /// Refuses an isolated turn unless the driver has every isolation guarantee; no non-Claude isolated path exists yet.
    pub fn refuse_isolated(&self, provider: &str, key: &str, cwd: &std::path::Path) -> TurnError {
        let Some(driver) = self.driver(provider) else { return Self::unavailable(provider) };
        let spec = SessionSpec { isolated: true, ..SessionSpec::new(key, cwd) };
        match require(driver.as_ref(), &spec) {
            Err(e) => e,
            // never fall through to Claude under another provider's name
            Ok(()) => TurnError::new(TurnCode::IsolationUnsupported, format!("{provider} answers for peers are not implemented.")),
        }
    }

    pub async fn run(&self, provider: &str, mut req: TurnRequest) -> Result<ProviderTurn, TurnError> {
        let driver = self.driver(provider).ok_or_else(|| Self::unavailable(provider))?;
        if let Some(reason) = driver.unavailable_reason() {
            return Err(TurnError::new(TurnCode::ProviderUnavailable, reason));
        }
        if !req.started {
            req.spec.resume_handle = None;
        }
        if provider == "agy" && agy::is_slash_command(&req.text) {
            return Err(TurnError::new(TurnCode::CapabilityMissing, "Slash commands are not available with Antigravity in this chat."));
        }
        require(driver.as_ref(), &req.spec)?;
        let entry = self
            .pool
            .entry(&req.key, provider)
            .await
            .map_err(|_| TurnError::new(TurnCode::ProviderConflict, "The session is live under another provider."))?;

        let outcome = {
            let mut state = entry.lock().await;
            let result = match self.pool.session(&entry, &mut state, driver.as_ref(), &req.spec).await {
                Ok(session) => session.run_turn(&req.text).await,
                Err(e) => Err(e),
            };
            if let Err(e) = &result
                && !matches!(e.code, TurnCode::Cancelled | TurnCode::CapabilityMissing)
            {
                self.pool.drop_session(&mut state).await;
            }
            entry.touch();
            result
        };
        if req.ephemeral {
            self.pool.discard(&req.key).await;
        }
        outcome
    }

    pub async fn invalidate(&self) -> usize {
        self.models.lock().await.clear();
        self.pool.invalidate().await
    }

    /// Periodic idle eviction of pooled provider sessions.
    pub fn start_sweeper(self: &Arc<Self>) -> tokio::task::JoinHandle<()> {
        let providers = Arc::downgrade(self);
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(60));
            tick.tick().await;
            loop {
                tick.tick().await;
                let Some(p) = providers.upgrade() else { break };
                p.pool.sweep().await;
            }
        })
    }
}

/// Same rule as the Claude write guard: unknown state counts as tainted.
pub fn peer_guard(url: String) -> WriteGuard {
    let checker = Arc::new(crate::permission::WriteGuardPermissionChecker::new(Some(url)));
    Arc::new(move || {
        let checker = checker.clone();
        Box::pin(async move { checker.writes_allowed().await })
    })
}
