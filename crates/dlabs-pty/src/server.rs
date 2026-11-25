//! PTY HTTP & WebSocket server implementation matching Go termd.

use crate::config::PtyConfig;
use crate::session::{sanitize_tmux, Session};
use crate::types::{AuthQuery, ClientMsg, SessionInfo, WsQuery};
use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, Query, State,
    },
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use futures_util::{SinkExt, StreamExt};
use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use subtle::ConstantTimeEq;
use tokio::sync::oneshot;
use tracing::{debug, error, info, warn};

/// Resolves an executable binary name in the PATH environment variable.
pub fn resolve_binary_in_path(name: &str) -> Option<PathBuf> {
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(name);
            if candidate.is_file() {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    if candidate
                        .metadata()
                        .map(|m| m.permissions().mode() & 0o111 != 0)
                        .unwrap_or(false)
                    {
                        return Some(candidate);
                    }
                }
                #[cfg(not(unix))]
                return Some(candidate);
            }
        }
    }
    None
}

/// Resolves tmux binary according to mode ("auto", "on", "off").
pub fn resolve_tmux(mode: &str) -> Option<PathBuf> {
    if mode == "off" {
        return None;
    }
    match resolve_binary_in_path("tmux") {
        Some(path) => Some(path),
        None => {
            if mode == "on" {
                warn!("-tmux=on but tmux not found in PATH; falling back to direct PTY");
            }
            None
        }
    }
}

fn default_cwd() -> PathBuf {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

/// Central manager for active terminal sessions.
pub struct SessionManager {
    sessions: Mutex<HashMap<String, Arc<Session>>>,
    token: String,
    origins: HashSet<String>,
    allow_all_origins: bool,
    shell: String,
    tmux_path: Option<PathBuf>,
    max_sessions: usize,
    ring_cap: usize,
}

impl std::fmt::Debug for SessionManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionManager")
            .field("shell", &self.shell)
            .field("tmux_path", &self.tmux_path)
            .field("max_sessions", &self.max_sessions)
            .field("ring_cap", &self.ring_cap)
            .finish()
    }
}

impl SessionManager {
    /// Creates a new SessionManager from the provided config.
    pub fn new(cfg: &PtyConfig) -> Self {
        let mut origins = HashSet::new();
        let mut allow_all = false;
        for o in cfg.allow_origin.split(',') {
            let trimmed = o.trim();
            if trimmed == "*" {
                allow_all = true;
            } else if !trimmed.is_empty() {
                origins.insert(trimmed.to_string());
            }
        }

        let tmux_path = resolve_tmux(&cfg.tmux);
        if let Some(ref t) = tmux_path {
            info!(path = ?t, "backing session: tmux (durable across restarts)");
        } else {
            info!("backing session: direct PTY");
        }

        Self {
            sessions: Mutex::new(HashMap::new()),
            token: cfg.token.clone(),
            origins,
            allow_all_origins: allow_all,
            shell: cfg.shell.clone(),
            tmux_path,
            max_sessions: cfg.max_sessions,
            ring_cap: cfg.ring_cap,
        }
    }

    /// Checks if an Origin header is permitted. Non-browser requests (empty origin) are always allowed.
    pub fn check_origin(&self, origin: Option<&str>) -> bool {
        let Some(orig) = origin else {
            return true;
        };
        let trimmed = orig.trim();
        if trimmed.is_empty() {
            return true;
        }
        if self.allow_all_origins {
            return true;
        }
        self.origins.contains(trimmed)
    }

    /// Performs constant-time token comparison against the configured secret.
    pub fn check_token(&self, token: Option<&str>) -> bool {
        let Some(tok) = token else {
            return false;
        };
        let expected = self.token.as_bytes();
        let provided = tok.as_bytes();
        if expected.len() != provided.len() {
            return false;
        }
        expected.ct_eq(provided).into()
    }

    /// Gets an existing active session or spawns a new one.
    pub fn get_or_create(
        &self,
        id: &str,
        cwd: Option<&str>,
        cols: Option<u16>,
        rows: Option<u16>,
    ) -> anyhow::Result<Arc<Session>> {
        let mut map = self.sessions.lock().unwrap_or_else(|p| p.into_inner());

        if let Some(existing) = map.get(id).filter(|s| s.is_alive()) {
            return Ok(Arc::clone(existing));
        }

        let resolved_cwd = if let Some(c) = cwd {
            let p = PathBuf::from(c);
            if p.is_dir() {
                p
            } else {
                default_cwd()
            }
        } else {
            default_cwd()
        };

        let cols = cols.unwrap_or(80).max(1);
        let rows = rows.unwrap_or(24).max(1);

        // Evict if over capacity
        if map.len() >= self.max_sessions {
            let mut victim_id: Option<String> = None;
            let mut oldest_time = std::time::Instant::now();

            // Prefer idle sessions with 0 subscribers
            for (sid, s) in map.iter() {
                if s.subscriber_count() == 0 {
                    let la = s.last_active();
                    if victim_id.is_none() || la < oldest_time {
                        victim_id = Some(sid.clone());
                        oldest_time = la;
                    }
                }
            }

            // Fallback to least recently active session
            if victim_id.is_none() {
                for (sid, s) in map.iter() {
                    let la = s.last_active();
                    if victim_id.is_none() || la < oldest_time {
                        victim_id = Some(sid.clone());
                        oldest_time = la;
                    }
                }
            }

            if let Some(victim) = victim_id.as_deref().and_then(|vid| {
                debug!(session = %vid, "evicted idle terminal session");
                map.remove(vid)
            }) {
                victim.evict();
            }
        }

        let sess = Session::spawn(
            id,
            resolved_cwd,
            cols,
            rows,
            &self.shell,
            self.tmux_path.as_deref(),
            self.ring_cap,
        )?;

        map.insert(id.to_string(), Arc::clone(&sess));
        Ok(sess)
    }

    /// Closes an active session. If backed by tmux, explicitly terminates the tmux session.
    pub fn close_session(&self, id: &str) -> bool {
        let sess = {
            let mut map = self.sessions.lock().unwrap_or_else(|p| p.into_inner());
            map.remove(id)
        };

        if let Some(s) = sess {
            s.close(self.tmux_path.as_deref());
            true
        } else {
            if let Some(tmux) = &self.tmux_path {
                let tmux_name = format!("dcode_{}", sanitize_tmux(id));
                let _ = std::process::Command::new(tmux)
                    .args(["kill-session", "-t", &tmux_name])
                    .output();
            }
            false
        }
    }

    /// Returns status information for all in-memory sessions.
    pub fn list_sessions(&self) -> Vec<SessionInfo> {
        let map = self.sessions.lock().unwrap_or_else(|p| p.into_inner());
        let mut list = Vec::with_capacity(map.len());
        for sess in map.values() {
            list.push(SessionInfo {
                id: sess.id.clone(),
                cwd: sess.cwd.to_string_lossy().into_owned(),
                created: sess.created.to_rfc3339(),
                alive: sess.is_alive(),
            });
        }
        list
    }
}

// ---- HTTP Handlers ----

async fn healthz_handler() -> &'static str {
    "ok"
}

fn set_cors_headers(resp: &mut Response, origin: Option<&str>) {
    if let Some(val) = origin.and_then(|o| HeaderValue::from_str(o).ok()) {
        resp.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, val);
    }
}

async fn sessions_handler(
    State(mgr): State<Arc<SessionManager>>,
    headers: HeaderMap,
    Query(query): Query<AuthQuery>,
) -> Response {
    let origin = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok());
    if !mgr.check_origin(origin) {
        return (StatusCode::FORBIDDEN, "ditolak").into_response();
    }
    if !mgr.check_token(query.token.as_deref()) {
        return (StatusCode::FORBIDDEN, "ditolak").into_response();
    }

    let list = mgr.list_sessions();
    let body = serde_json::json!({ "sessions": list });
    let mut resp = Json(body).into_response();
    set_cors_headers(&mut resp, origin);
    resp
}

async fn close_session_handler(
    State(mgr): State<Arc<SessionManager>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Query(query): Query<AuthQuery>,
) -> Response {
    let origin = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok());
    if !mgr.check_origin(origin) {
        return (StatusCode::FORBIDDEN, "ditolak").into_response();
    }
    if !mgr.check_token(query.token.as_deref()) {
        return (StatusCode::FORBIDDEN, "ditolak").into_response();
    }

    mgr.close_session(&id);

    let mut resp = StatusCode::NO_CONTENT.into_response();
    set_cors_headers(&mut resp, origin);
    resp
}

async fn ws_handler(
    State(mgr): State<Arc<SessionManager>>,
    headers: HeaderMap,
    Query(query): Query<WsQuery>,
    ws: WebSocketUpgrade,
) -> Response {
    let origin = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok());
    if !mgr.check_origin(origin) {
        return (StatusCode::FORBIDDEN, "origin ditolak").into_response();
    }
    if !mgr.check_token(Some(&query.token)) {
        return (StatusCode::UNAUTHORIZED, "token salah").into_response();
    }
    if query.session.trim().is_empty() {
        return (StatusCode::BAD_REQUEST, "session wajib").into_response();
    }

    ws.on_upgrade(move |socket| handle_ws_socket(socket, mgr, query))
}

async fn handle_ws_socket(
    socket: WebSocket,
    mgr: Arc<SessionManager>,
    query: WsQuery,
) {
    let sess = match mgr.get_or_create(
        &query.session,
        query.cwd.as_deref(),
        query.cols,
        query.rows,
    ) {
        Ok(s) => s,
        Err(e) => {
            error!(error = %e, session = %query.session, "failed to get or create session");
            return;
        }
    };

    let (sub_id, mut sub_rx) = sess.add_subscriber();
    let (mut ws_tx, mut ws_rx) = socket.split();

    // Writer task: PTY output -> WebSocket
    let mut writer_task = tokio::spawn(async move {
        while let Some(chunk) = sub_rx.recv().await {
            if ws_tx.send(Message::Binary(chunk.into())).await.is_err() {
                break;
            }
        }
    });

    // Reader task: WebSocket -> PTY input / resize
    let sess_clone = Arc::clone(&sess);
    let mut reader_task = tokio::spawn(async move {
        while let Some(Ok(msg)) = ws_rx.next().await {
            match msg {
                Message::Text(text) => {
                    if let Ok(client_msg) = serde_json::from_str::<ClientMsg>(&text) {
                        match client_msg.msg_type.as_str() {
                            "input" => {
                                sess_clone.write_input(client_msg.data.as_bytes());
                            }
                            "resize" => {
                                sess_clone.resize(client_msg.cols, client_msg.rows);
                            }
                            _ => {}
                        }
                    }
                }
                Message::Binary(bin) => {
                    sess_clone.write_input(&bin);
                }
                Message::Close(_) => break,
                _ => {}
            }
        }
    });

    // Disconnect when client disconnects or writer channel closed
    tokio::select! {
        _ = (&mut writer_task) => {
            reader_task.abort();
        }
        _ = (&mut reader_task) => {
            writer_task.abort();
        }
    }

    sess.remove_subscriber(sub_id);
}

/// Handle to a running PtyServer allowing address querying and graceful shutdown.
pub struct PtyHandle {
    addr: SocketAddr,
    token: String,
    shutdown_tx: Option<oneshot::Sender<()>>,
    server_task: Option<tokio::task::JoinHandle<()>>,
}

impl std::fmt::Debug for PtyHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PtyHandle")
            .field("addr", &self.addr)
            .finish()
    }
}

impl PtyHandle {
    /// Returns the bound local address of the PTY server.
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Returns the authentication token configured on the server.
    pub fn token(&self) -> &str {
        &self.token
    }

    /// Initiates graceful shutdown of the server.
    pub async fn shutdown(mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(task) = self.server_task.take() {
            let _ = task.await;
        }
    }
}

/// Starts the PTY HTTP & WebSocket server in the background.
pub async fn start_pty_server(config: PtyConfig) -> anyhow::Result<PtyHandle> {
    let token = config.token.clone();
    let addr = config.addr;
    let mgr = Arc::new(SessionManager::new(&config));

    let app = Router::new()
        .route("/healthz", get(healthz_handler))
        .route("/sessions", get(sessions_handler))
        .route("/sessions/{id}/close", post(close_session_handler))
        .route("/ws", get(ws_handler))
        .with_state(mgr);

    let listener = tokio::net::TcpListener::bind(addr).await?;
    let local_addr = listener.local_addr()?;

    let (shutdown_tx, shutdown_rx) = oneshot::channel();

    let server_task = tokio::spawn(async move {
        if let Err(e) = axum::serve(listener, app)
            .with_graceful_shutdown(async move {
                let _ = shutdown_rx.await;
            })
            .await
        {
            error!(error = %e, "pty server stopped with error");
        }
    });

    Ok(PtyHandle {
        addr: local_addr,
        token,
        shutdown_tx: Some(shutdown_tx),
        server_task: Some(server_task),
    })
}