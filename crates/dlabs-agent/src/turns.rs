//! Background owner turns: an HTTP request starts a turn, the result is polled and announced over a loopback callback.
//!
//! The web request must not wait for the CLI: an owner turn can outlive every host timeout the widget has.

use serde_json::{Value, json};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A finished turn is kept this long, so a late poll still sees the reply.
pub const FINISHED_TTL: Duration = Duration::from_secs(3600);
const CALLBACK_TIMEOUT: Duration = Duration::from_secs(10);
const CALLBACK_DELAYS: [Duration; 3] = [Duration::ZERO, Duration::from_secs(2), Duration::from_secs(10)];

pub const DUPLICATE: &str = "This turn_id is already in use.";
pub const UNKNOWN: &str = "Unknown turn; aichatd may have restarted since it began.";

/// 8-64 letters, digits or dashes; it is also used as the callback path segment.
pub fn valid_turn_id(id: &str) -> bool {
    (8..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

pub type NotifyFn = Arc<dyn Fn(String) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send>> + Send + Sync>;
type Work = Pin<Box<dyn Future<Output = (u16, Value)> + Send>>;

#[derive(Debug, Clone)]
struct Turn {
    status: &'static str,
    http_status: u16,
    body: Value,
    finished_at: Option<Instant>,
}

/// What a poll returns; `body` is exactly what `/messages` would have answered.
#[derive(Debug, Clone)]
pub struct TurnView {
    pub running: bool,
    pub http_status: u16,
    pub body: Value,
}

pub struct TurnRegistry {
    turns: Mutex<HashMap<String, Turn>>,
    notify: NotifyFn,
    ttl: Duration,
    delays: Vec<Duration>,
}

impl std::fmt::Debug for TurnRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TurnRegistry").field("turns", &self.turns.lock().map(|t| t.len()).unwrap_or(0)).finish()
    }
}

impl TurnRegistry {
    pub fn new(notify: NotifyFn) -> Self {
        Self { turns: Mutex::new(HashMap::new()), notify, ttl: FINISHED_TTL, delays: CALLBACK_DELAYS.to_vec() }
    }

    /// Real callback: an empty POST to the core's turn-done endpoint; the result is read back from here.
    pub fn with_http_notify() -> Self {
        Self::new(Arc::new(|url: String| {
            Box::pin(async move {
                let response = reqwest::Client::new()
                    .post(&url)
                    .header("Content-Type", "application/json")
                    .header("Accept", "application/json")
                    .header("X-DLabsOS-Request", "aichatd")
                    .body("{}")
                    .timeout(CALLBACK_TIMEOUT)
                    .send()
                    .await
                    .map_err(|e| e.to_string())?;
                response.error_for_status().map(|_| ()).map_err(|e| e.to_string())
            })
        }))
    }

    /// Injected clock and retry delays, so tests never wait on the real ones.
    pub fn with_timing(notify: NotifyFn, ttl: Duration, delays: Vec<Duration>) -> Self {
        Self { turns: Mutex::new(HashMap::new()), notify, ttl, delays }
    }

    /// Starts the turn now; the id is single-use and a duplicate is refused.
    pub fn start(self: &Arc<Self>, id: &str, work: Work, callback: Option<String>) -> Result<(), String> {
        self.prune();
        {
            let mut turns = self.turns.lock().map_err(|_| "the turn registry is poisoned".to_string())?;
            if turns.contains_key(id) {
                return Err(DUPLICATE.to_string());
            }
            turns.insert(id.to_string(), Turn { status: "running", http_status: 0, body: Value::Null, finished_at: None });
        }

        let registry = Arc::clone(self);
        let key = id.to_string();
        tokio::spawn(async move {
            let (http_status, body) = match tokio::spawn(work).await {
                Ok(result) => result,
                Err(e) => (500, json!({ "error": format!("aichatd failed to process the message: {e}") })),
            };
            if let Ok(mut turns) = registry.turns.lock()
                && let Some(turn) = turns.get_mut(&key)
            {
                turn.status = "done";
                turn.http_status = http_status;
                turn.body = body;
                turn.finished_at = Some(Instant::now());
            }
            if let Some(url) = callback {
                for delay in &registry.delays {
                    if !delay.is_zero() {
                        tokio::time::sleep(*delay).await;
                    }
                    if (registry.notify)(url.clone()).await.is_ok() {
                        break;
                    }
                }
            }
        });
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<TurnView> {
        let turns = self.turns.lock().ok()?;
        let turn = turns.get(id)?;
        Some(TurnView { running: turn.status == "running", http_status: turn.http_status, body: turn.body.clone() })
    }

    /// Drops finished turns past the TTL; running turns are never pruned.
    pub fn prune(&self) {
        let Ok(mut turns) = self.turns.lock() else { return };
        let ttl = self.ttl;
        turns.retain(|_, turn| turn.finished_at.is_none_or(|at| at.elapsed() < ttl));
    }
}

impl Default for TurnRegistry {
    fn default() -> Self {
        Self::with_http_notify()
    }
}

/// The callback must be the core's loopback turn-done endpoint for this same turn.
pub fn callback_url(url: &str, turn_id: &str) -> Result<String, String> {
    let invalid = || "callback_url must be the loopback /api/ai-chat/turns/{turn_id}/done endpoint of this turn.".to_string();
    let parsed = reqwest::Url::parse(url).map_err(|_| invalid())?;
    let host_ok = matches!(parsed.host_str(), Some("127.0.0.1" | "localhost" | "[::1]" | "::1"));
    let segments: Vec<&str> = parsed.path().trim_start_matches('/').split('/').collect();
    let path_ok = matches!(segments.as_slice(), ["api", "ai-chat", "turns", id, "done"] if *id == turn_id);
    (parsed.scheme() == "http" && host_ok && path_ok).then(|| url.to_string()).ok_or_else(invalid)
}
