//! Live sessions of non-Claude drivers, one per session key; a changed spec reopens the session from its resume handle.

use super::{ProviderDriver, ProviderSession, SessionSpec, TurnError};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, OwnedMutexGuard};

type ServerPrint = (String, String, Vec<(String, String)>);

/// The system prompt is left out: it is fixed when the session is created, and a reopen resumes the old one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fingerprint {
    model: Option<String>,
    effort: Option<String>,
    cwd: std::path::PathBuf,
    tools: Option<Vec<String>>,
    servers: Vec<ServerPrint>,
    isolated: bool,
    guarded: bool,
}

pub fn fingerprint(spec: &SessionSpec) -> Fingerprint {
    Fingerprint {
        model: spec.model.clone(),
        effort: spec.effort.clone(),
        cwd: spec.cwd.clone(),
        tools: spec.tools.clone(),
        servers: spec
            .mcp_servers
            .iter()
            .map(|(name, s)| (name.clone(), s.url.clone(), s.headers.iter().map(|(k, v)| (k.clone(), v.clone())).collect()))
            .collect(),
        isolated: spec.isolated,
        guarded: spec.write_guard.is_some(),
    }
}

#[derive(Default)]
pub struct EntryState {
    pub session: Option<Arc<dyn ProviderSession>>,
    fingerprint: Option<Fingerprint>,
    resume_handle: Option<String>,
}

impl std::fmt::Debug for EntryState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EntryState")
            .field("live", &self.session.is_some())
            .field("resume_handle", &self.resume_handle)
            .finish_non_exhaustive()
    }
}

/// One session key; its lock is held for a whole turn.
#[derive(Debug)]
pub struct PoolEntry {
    pub provider: String,
    state: Arc<Mutex<EntryState>>,
    last_used: std::sync::Mutex<Instant>,
}

impl PoolEntry {
    pub async fn lock(&self) -> OwnedMutexGuard<EntryState> {
        self.state.clone().lock_owned().await
    }

    pub fn locked(&self) -> bool {
        self.state.try_lock().is_err()
    }

    pub fn touch(&self) {
        if let Ok(mut t) = self.last_used.lock() {
            *t = Instant::now();
        }
    }

    fn last_used(&self) -> Instant {
        self.last_used.lock().map(|t| *t).unwrap_or_else(|_| Instant::now())
    }
}

/// The session key is live under another provider in this process.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("session {0} is live under another provider")]
pub struct ProviderConflict(pub String);

#[derive(Debug)]
pub struct SessionPool {
    entries: Mutex<HashMap<String, Arc<PoolEntry>>>,
    pub max_sessions: usize,
    pub idle_ttl: Duration,
}

impl Default for SessionPool {
    fn default() -> Self {
        Self::new(20, Duration::from_secs(1800))
    }
}

impl SessionPool {
    pub fn new(max_sessions: usize, idle_ttl: Duration) -> Self {
        Self { entries: Mutex::new(HashMap::new()), max_sessions: max_sessions.max(1), idle_ttl }
    }

    pub async fn entry(&self, key: &str, provider: &str) -> Result<Arc<PoolEntry>, ProviderConflict> {
        let mut victims = Vec::new();
        let entry = {
            let mut map = self.entries.lock().await;
            match map.get(key) {
                Some(e) => e.clone(),
                None => {
                    victims = make_room(&mut map, self.max_sessions);
                    let e = Arc::new(PoolEntry {
                        provider: provider.to_string(),
                        state: Arc::new(Mutex::new(EntryState::default())),
                        last_used: std::sync::Mutex::new(Instant::now()),
                    });
                    map.insert(key.to_string(), e.clone());
                    e
                }
            }
        };
        for session in victims {
            session.close().await;
        }
        if entry.provider != provider {
            return Err(ProviderConflict(key.to_string()));
        }
        Ok(entry)
    }

    /// Caller holds the entry lock. The core's handle seeds a fresh process; a live entry keeps its own.
    pub async fn session(
        &self,
        entry: &PoolEntry,
        state: &mut EntryState,
        driver: &dyn ProviderDriver,
        spec: &SessionSpec,
    ) -> Result<Arc<dyn ProviderSession>, TurnError> {
        let fp = fingerprint(spec);
        if let Some(live) = &state.session
            && state.fingerprint.as_ref() != Some(&fp)
        {
            state.resume_handle = live.resume_handle().or(state.resume_handle.take());
            live.close().await;
            state.session = None;
        }
        let session = match &state.session {
            Some(s) => s.clone(),
            None => {
                let mut spec = spec.clone();
                spec.resume_handle = state.resume_handle.clone().or(spec.resume_handle);
                let opened = driver.open(spec).await?;
                state.session = Some(opened.clone());
                state.fingerprint = Some(fp);
                opened
            }
        };
        entry.touch();
        Ok(session)
    }

    /// A broken session: close it; the next turn reopens from the last handle.
    pub async fn drop_session(&self, state: &mut EntryState) {
        if let Some(live) = state.session.take() {
            state.resume_handle = live.resume_handle().or(state.resume_handle.take());
            live.close().await;
        }
    }

    pub async fn sweep(&self) {
        let ttl = self.idle_ttl;
        let stale: Vec<Arc<dyn ProviderSession>> = {
            let mut map = self.entries.lock().await;
            let keys: Vec<String> =
                map.iter().filter(|(_, e)| !e.locked() && e.last_used().elapsed() > ttl).map(|(k, _)| k.clone()).collect();
            keys.iter()
                .filter_map(|k| map.remove(k))
                .filter_map(|e| e.state.try_lock().ok().and_then(|mut s| s.session.take()))
                .collect()
        };
        for session in stale {
            session.close().await;
        }
    }

    /// Close idle sessions so the next turn reopens them (new MCP tool list); their handles are kept.
    pub async fn invalidate(&self) -> usize {
        let entries: Vec<Arc<PoolEntry>> = self.entries.lock().await.values().cloned().collect();
        let mut count = 0;
        for entry in entries {
            // a turn holding the lock keeps its process; it rebuilds on a later invalidate or a spec change
            let Ok(mut state) = entry.state.clone().try_lock_owned() else { continue };
            if state.session.is_some() {
                self.drop_session(&mut state).await;
                count += 1;
            }
        }
        count
    }

    /// Forget a one-shot session right after its turn instead of keeping its process until idle eviction.
    pub async fn discard(&self, key: &str) {
        let entry = self.entries.lock().await.remove(key);
        if let Some(entry) = entry {
            let session = entry.state.lock().await.session.take();
            if let Some(session) = session {
                session.close().await;
            }
        }
    }

    pub async fn active_count(&self) -> usize {
        self.entries.lock().await.len()
    }

    pub async fn shutdown(&self) {
        let entries: Vec<Arc<PoolEntry>> = self.entries.lock().await.drain().map(|(_, e)| e).collect();
        for entry in entries {
            let session = entry.state.lock().await.session.take();
            if let Some(session) = session {
                session.close().await;
            }
        }
    }
}

fn make_room(map: &mut HashMap<String, Arc<PoolEntry>>, max: usize) -> Vec<Arc<dyn ProviderSession>> {
    let mut victims = Vec::new();
    while map.len() >= max {
        let oldest = map.iter().filter(|(_, e)| !e.locked()).min_by_key(|(_, e)| e.last_used()).map(|(k, _)| k.clone());
        let Some(key) = oldest else { break };
        if let Some(entry) = map.remove(&key)
            && let Ok(mut state) = entry.state.try_lock()
            && let Some(session) = state.session.take()
        {
            victims.push(session);
        }
    }
    victims
}
