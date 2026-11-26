//! Minimal Agent Client Protocol client: JSON-RPC 2.0, one message per line over a child's stdio.

use async_trait::async_trait;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{Notify, oneshot};

const STDERR_TAIL: usize = 4000;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum AcpError {
    #[error("{message}")]
    Rpc { message: String, code: Option<i64> },
    #[error("timed out")]
    Timeout,
}

impl AcpError {
    pub fn rpc(message: impl Into<String>) -> Self {
        Self::Rpc { message: message.into(), code: None }
    }
}

/// Callbacks of the agent: notifications are handled in order, requests are answered before the next line is read.
#[async_trait]
pub trait AcpHandler: Send + Sync {
    fn on_notification(&self, method: &str, params: &Value);

    async fn on_request(&self, method: &str, params: &Value) -> Result<Value, String>;
}

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, AcpError>>>>>;

impl std::fmt::Debug for AcpConnection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AcpConnection").field("alive", &self.alive()).finish_non_exhaustive()
    }
}

pub struct AcpConnection {
    child: tokio::sync::Mutex<Option<Child>>,
    stdin: Arc<tokio::sync::Mutex<Option<ChildStdin>>>,
    pending: Pending,
    next_id: AtomicU64,
    alive: Arc<AtomicBool>,
    stderr_tail: Arc<Mutex<String>>,
}

impl Default for AcpConnection {
    fn default() -> Self {
        Self::new()
    }
}

impl AcpConnection {
    pub fn new() -> Self {
        Self {
            child: tokio::sync::Mutex::new(None),
            stdin: Arc::new(tokio::sync::Mutex::new(None)),
            pending: Arc::new(Mutex::new(HashMap::new())),
            next_id: AtomicU64::new(0),
            alive: Arc::new(AtomicBool::new(false)),
            stderr_tail: Arc::new(Mutex::new(String::new())),
        }
    }

    pub async fn start(
        &self,
        argv: &[String],
        cwd: &Path,
        env: &BTreeMap<String, String>,
        handler: Arc<dyn AcpHandler>,
    ) -> Result<(), AcpError> {
        let (program, args) = argv.split_first().ok_or_else(|| AcpError::rpc("empty command"))?;
        let mut child = Command::new(program)
            .args(args)
            .current_dir(cwd)
            .envs(env)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| AcpError::rpc(format!("could not start {program}: {e}")))?;
        let stdout = child.stdout.take().ok_or_else(|| AcpError::rpc("no stdout"))?;
        let mut stderr = child.stderr.take().ok_or_else(|| AcpError::rpc("no stderr"))?;
        *self.stdin.lock().await = child.stdin.take();
        *self.child.lock().await = Some(child);
        self.alive.store(true, Ordering::SeqCst);

        let tail = self.stderr_tail.clone();
        let stderr_done = Arc::new(Notify::new());
        let stderr_signal = stderr_done.clone();
        tokio::spawn(async move {
            let mut buf = [0u8; 4096];
            while let Ok(n) = stderr.read(&mut buf).await {
                if n == 0 {
                    break;
                }
                if let Ok(mut t) = tail.lock() {
                    t.push_str(&String::from_utf8_lossy(&buf[..n]));
                    if t.len() > STDERR_TAIL {
                        let cut = t.len() - STDERR_TAIL;
                        let cut = (cut..t.len()).find(|i| t.is_char_boundary(*i)).unwrap_or(t.len());
                        t.drain(..cut);
                    }
                }
            }
            stderr_signal.notify_one();
        });

        let stdin = self.stdin.clone();
        let pending = self.pending.clone();
        let alive = self.alive.clone();
        let tail = self.stderr_tail.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let Ok(message) = serde_json::from_str::<Value>(&line) else { continue };
                dispatch(&message, &handler, &stdin, &pending).await;
            }
            // nobody reads its output any more, so a live process would only hang the next request
            alive.store(false, Ordering::SeqCst);
            let _ = tokio::time::timeout(Duration::from_secs(1), stderr_done.notified()).await;
            let tail = tail.lock().map(|t| t.clone()).unwrap_or_default();
            let start = tail.len().saturating_sub(500);
            let start = (start..tail.len()).find(|i| tail.is_char_boundary(*i)).unwrap_or(tail.len());
            fail_pending(&pending, AcpError::rpc(format!("agent process exited: {}", &tail[start..]).trim().to_string()));
            if let Some(mut s) = stdin.lock().await.take() {
                let _ = s.shutdown().await;
            }
        });
        Ok(())
    }

    pub fn alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    pub fn stderr_tail(&self) -> String {
        self.stderr_tail.lock().map(|t| t.clone()).unwrap_or_default()
    }

    pub async fn request(&self, method: &str, params: Value, timeout: Option<Duration>) -> Result<Value, AcpError> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        let (tx, rx) = oneshot::channel();
        if let Ok(mut p) = self.pending.lock() {
            p.insert(id, tx);
        }
        let sent = send(&self.stdin, &self.alive, &json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})).await;
        if let Err(e) = sent {
            self.forget(id);
            return Err(e);
        }
        let outcome = match timeout {
            Some(t) => match tokio::time::timeout(t, rx).await {
                Ok(r) => r.unwrap_or_else(|_| Err(AcpError::rpc("agent process closed"))),
                Err(_) => Err(AcpError::Timeout),
            },
            None => rx.await.unwrap_or_else(|_| Err(AcpError::rpc("agent process closed"))),
        };
        self.forget(id);
        outcome
    }

    pub async fn notify(&self, method: &str, params: Value) -> Result<(), AcpError> {
        send(&self.stdin, &self.alive, &json!({"jsonrpc": "2.0", "method": method, "params": params})).await
    }

    pub async fn close(&self) {
        self.alive.store(false, Ordering::SeqCst);
        if let Some(mut child) = self.child.lock().await.take() {
            let _ = child.start_kill();
            let _ = tokio::time::timeout(Duration::from_secs(5), child.wait()).await;
        }
        self.stdin.lock().await.take();
        fail_pending(&self.pending, AcpError::rpc("agent process closed"));
    }

    fn forget(&self, id: u64) {
        if let Ok(mut p) = self.pending.lock() {
            p.remove(&id);
        }
    }
}

async fn send(stdin: &tokio::sync::Mutex<Option<ChildStdin>>, alive: &AtomicBool, message: &Value) -> Result<(), AcpError> {
    if !alive.load(Ordering::SeqCst) {
        return Err(AcpError::rpc("agent process is not running"));
    }
    let mut guard = stdin.lock().await;
    let pipe = guard.as_mut().ok_or_else(|| AcpError::rpc("agent process is not running"))?;
    let mut line = message.to_string();
    line.push('\n');
    pipe.write_all(line.as_bytes()).await.map_err(|e| AcpError::rpc(e.to_string()))?;
    pipe.flush().await.map_err(|e| AcpError::rpc(e.to_string()))
}

async fn dispatch(
    message: &Value,
    handler: &Arc<dyn AcpHandler>,
    stdin: &tokio::sync::Mutex<Option<ChildStdin>>,
    pending: &Pending,
) {
    let method = message.get("method").and_then(Value::as_str);
    let id = message.get("id");
    let params = message.get("params").cloned().filter(|p| !p.is_null()).unwrap_or_else(|| json!({}));
    match (method, id) {
        (Some(method), Some(id)) => {
            let reply = match handler.on_request(method, &params).await {
                Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
                Err(e) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32603, "message": e}}),
            };
            let always = AtomicBool::new(true);
            let _ = send(stdin, &always, &reply).await;
        }
        (Some(method), None) => handler.on_notification(method, &params),
        (None, Some(id)) => {
            let Some(id) = id.as_u64() else { return };
            let Some(tx) = pending.lock().ok().and_then(|mut p| p.remove(&id)) else { return };
            let outcome = match message.get("error") {
                Some(err) if !err.is_null() => Err(AcpError::Rpc {
                    message: err.get("message").and_then(Value::as_str).unwrap_or("error").to_string(),
                    code: err.get("code").and_then(Value::as_i64),
                }),
                _ => Ok(message.get("result").cloned().filter(|r| !r.is_null()).unwrap_or_else(|| json!({}))),
            };
            let _ = tx.send(outcome);
        }
        (None, None) => {}
    }
}

fn fail_pending(pending: &Pending, error: AcpError) {
    if let Ok(mut p) = pending.lock() {
        for (_, tx) in p.drain() {
            let _ = tx.send(Err(error.clone()));
        }
    }
}
