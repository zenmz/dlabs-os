//! HTTP and SSE API server for the runner matching drunnerd.

use crate::runner::SupervisorManager;
use axum::{
    extract::{Path as AxumPath, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Response,
    },
    routing::{get, post},
    Json, Router,
};
use rand::RngCore;
use serde::Deserialize;
use serde_json::json;
use std::collections::HashSet;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use subtle::ConstantTimeEq;
use tokio::sync::oneshot;
use tracing::error;

/// Authentication and parameter query.
#[derive(Debug, Clone, Deserialize)]
pub struct ApiQuery {
    pub token: Option<String>,
    pub tail: Option<usize>,
    pub n: Option<usize>,
}

/// Central state shared across HTTP handlers.
pub struct ApiState {
    pub manager: Arc<SupervisorManager>,
    pub token: String,
    pub origins: HashSet<String>,
    pub allow_all_origins: bool,
}

impl std::fmt::Debug for ApiState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ApiState")
            .field("allow_all_origins", &self.allow_all_origins)
            .finish()
    }
}

impl ApiState {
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

    pub fn check_token(&self, headers: &HeaderMap, query: &ApiQuery) -> bool {
        let token = headers
            .get("X-Drunner-Token")
            .and_then(|v| v.to_str().ok())
            .or_else(|| {
                headers
                    .get(header::AUTHORIZATION)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|h| h.strip_prefix("Bearer "))
            })
            .or(query.token.as_deref());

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
}

// ---- Handlers ----

async fn healthz_handler(State(state): State<Arc<ApiState>>) -> Response {
    let units = state.manager.all().await;
    (
        StatusCode::OK,
        Json(json!({
            "status": "ok",
            "unit": units.len()
        })),
    )
        .into_response()
}

fn set_cors(resp: &mut Response, origin: Option<&str>) {
    if let Some(val) = origin.and_then(|o| HeaderValue::from_str(o).ok()) {
        resp.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, val);
        resp.headers_mut().insert(header::VARY, HeaderValue::from_static("Origin"));
    }
}

async fn list_units_handler(
    State(state): State<Arc<ApiState>>,
    headers: HeaderMap,
    Query(query): Query<ApiQuery>,
) -> Response {
    let origin = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok());
    if !state.check_origin(origin) {
        return (StatusCode::FORBIDDEN, "forbidden").into_response();
    }
    if !state.check_token(&headers, &query) {
        return (StatusCode::UNAUTHORIZED, "wrong token").into_response();
    }

    let units = state.manager.all().await;
    let missing = state.manager.missing().await;

    let mut resp = Json(json!({
        "unit": units,
        "requires_hilang": missing,
    }))
    .into_response();
    set_cors(&mut resp, origin);
    resp
}

async fn one_unit_handler(
    State(state): State<Arc<ApiState>>,
    AxumPath(slug): AxumPath<String>,
    headers: HeaderMap,
    Query(query): Query<ApiQuery>,
) -> Response {
    let origin = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok());
    if !state.check_origin(origin) {
        return (StatusCode::FORBIDDEN, "forbidden").into_response();
    }
    if !state.check_token(&headers, &query) {
        return (StatusCode::UNAUTHORIZED, "wrong token").into_response();
    }

    if let Some(summary) = state.manager.summary(&slug).await {
        let mut resp = Json(summary).into_response();
        set_cors(&mut resp, origin);
        resp
    } else {
        (StatusCode::NOT_FOUND, "unknown unit").into_response()
    }
}

async fn unit_logs_handler(
    State(state): State<Arc<ApiState>>,
    AxumPath(slug): AxumPath<String>,
    headers: HeaderMap,
    Query(query): Query<ApiQuery>,
) -> Response {
    let origin = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok());
    if !state.check_origin(origin) {
        return (StatusCode::FORBIDDEN, "forbidden").into_response();
    }
    if !state.check_token(&headers, &query) {
        return (StatusCode::UNAUTHORIZED, "wrong token").into_response();
    }

    let tail = query.tail.unwrap_or(200).clamp(1, 5000);
    let baris = state.manager.logs(&slug, tail).await;

    let mut resp = Json(json!({
        "slug": slug,
        "baris": baris,
    }))
    .into_response();
    set_cors(&mut resp, origin);
    resp
}

async fn unit_history_handler(
    State(state): State<Arc<ApiState>>,
    AxumPath(slug): AxumPath<String>,
    headers: HeaderMap,
    Query(query): Query<ApiQuery>,
) -> Response {
    let origin = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok());
    if !state.check_origin(origin) {
        return (StatusCode::FORBIDDEN, "forbidden").into_response();
    }
    if !state.check_token(&headers, &query) {
        return (StatusCode::UNAUTHORIZED, "wrong token").into_response();
    }

    let n = query.n.unwrap_or(20).clamp(1, 100);
    let history = state.manager.history(&slug, n).await;

    let mut resp = Json(json!({
        "slug": slug,
        "riwayat": history,
    }))
    .into_response();
    set_cors(&mut resp, origin);
    resp
}

async fn unit_action_handler(
    State(state): State<Arc<ApiState>>,
    AxumPath((slug, action)): AxumPath<(String, String)>,
    headers: HeaderMap,
    Query(query): Query<ApiQuery>,
) -> Response {
    let origin = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok());
    if !state.check_origin(origin) {
        return (StatusCode::FORBIDDEN, "forbidden").into_response();
    }
    if !state.check_token(&headers, &query) {
        return (StatusCode::UNAUTHORIZED, "wrong token").into_response();
    }

    let result = match action.as_str() {
        "start" => state.manager.start(&slug).await,
        "stop" => state.manager.stop(&slug).await,
        "restart" => state.manager.restart(&slug).await,
        "run" => state.manager.run_oneshot(&slug).await.map(|_| ()),
        _ => return (StatusCode::BAD_REQUEST, "unknown action").into_response(),
    };

    if let Err(e) = result {
        return (StatusCode::BAD_REQUEST, e.to_string()).into_response();
    }

    if let Some(summary) = state.manager.summary(&slug).await {
        let mut resp = Json(summary).into_response();
        set_cors(&mut resp, origin);
        resp
    } else {
        (StatusCode::NOT_FOUND, "unknown unit").into_response()
    }
}

async fn reload_handler(
    State(state): State<Arc<ApiState>>,
    headers: HeaderMap,
    Query(query): Query<ApiQuery>,
) -> Response {
    let origin = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok());
    if !state.check_origin(origin) {
        return (StatusCode::FORBIDDEN, "forbidden").into_response();
    }
    if !state.check_token(&headers, &query) {
        return (StatusCode::UNAUTHORIZED, "wrong token").into_response();
    }

    if let Err(e) = state.manager.load().await {
        return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response();
    }

    let units = state.manager.all().await;
    let mut resp = Json(json!({ "unit": units })).into_response();
    set_cors(&mut resp, origin);
    resp
}

async fn stream_handler(
    State(state): State<Arc<ApiState>>,
    headers: HeaderMap,
    Query(query): Query<ApiQuery>,
) -> Response {
    let origin = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok());
    if !state.check_origin(origin) {
        return (StatusCode::FORBIDDEN, "forbidden").into_response();
    }
    if !state.check_token(&headers, &query) {
        return (StatusCode::UNAUTHORIZED, "wrong token").into_response();
    }

    let (tx, rx) = tokio::sync::mpsc::channel(16);
    let mgr_bg = Arc::clone(&state.manager);

    tokio::spawn(async move {
        let initial_units = mgr_bg.all().await;
        let initial_json = serde_json::to_string(&initial_units).unwrap_or_default();
        if tx
            .send(Ok::<_, Infallible>(
                Event::default().event("keadaan").data(initial_json),
            ))
            .await
            .is_err()
        {
            return;
        }

        let mut interval = tokio::time::interval(Duration::from_secs(20));
        loop {
            interval.tick().await;
            let current = mgr_bg.all().await;
            let data = serde_json::to_string(&current).unwrap_or_default();
            if tx
                .send(Ok::<_, Infallible>(
                    Event::default().event("keadaan").data(data),
                ))
                .await
                .is_err()
            {
                break;
            }
        }
    });

    let stream = tokio_stream::wrappers::ReceiverStream::new(rx);
    let mut resp = Sse::new(stream)
        .keep_alive(KeepAlive::default())
        .into_response();
    set_cors(&mut resp, origin);
    resp
}

/// Token loading or creation helper for supervisor secret.
pub fn load_or_create_runner_token(path: Option<&Path>) -> std::io::Result<String> {
    let Some(path) = path else {
        return Ok(generate_secret_token());
    };

    if let Ok(content) = std::fs::read_to_string(path) {
        let trimmed = content.trim();
        if trimmed.len() >= 16 {
            return Ok(trimmed.to_string());
        }
    }

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let token = generate_secret_token();
    std::fs::write(path, token.as_bytes())?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = std::fs::Permissions::from_mode(0o600);
        let _ = std::fs::set_permissions(path, perms);
    }

    Ok(token)
}

fn generate_secret_token() -> String {
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

/// Handle to running supervisor server.
pub struct SupervisorHandle {
    addr: SocketAddr,
    token: String,
    manager: Arc<SupervisorManager>,
    shutdown_tx: Option<oneshot::Sender<()>>,
    server_task: Option<tokio::task::JoinHandle<()>>,
}

impl std::fmt::Debug for SupervisorHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SupervisorHandle")
            .field("addr", &self.addr)
            .finish()
    }
}

impl SupervisorHandle {
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    pub fn manager(&self) -> &Arc<SupervisorManager> {
        &self.manager
    }

    pub async fn shutdown(mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        self.manager.shutdown().await;
        if let Some(task) = self.server_task.take() {
            let _ = task.await;
        }
    }
}

/// Configuration options for the supervisor HTTP runner server.
#[derive(Debug, Clone)]
pub struct SupervisorConfig {
    pub addr: SocketAddr,
    pub root: PathBuf,
    /// Further roots whose `plugins/` + `widgets/` hold installed packages (the writable install root).
    pub package_roots: Vec<PathBuf>,
    pub log_dir: PathBuf,
    pub token: String,
    pub allow_origin: String,
    /// Unit slugs the host already runs in-process; their manifests are not spawned.
    pub in_process: Vec<String>,
}

/// Starts the supervisor HTTP API and manager background loops.
pub async fn start_supervisor_server(
    config: SupervisorConfig,
) -> anyhow::Result<SupervisorHandle> {
    let mut origins = HashSet::new();
    let mut allow_all = false;
    for o in config.allow_origin.split(',') {
        let trimmed = o.trim();
        if trimmed == "*" {
            allow_all = true;
        } else if !trimmed.is_empty() {
            origins.insert(trimmed.to_string());
        }
    }

    // Bind first: a taken port (another runner) must fail before any unit is spawned.
    let listener = tokio::net::TcpListener::bind(config.addr).await?;
    let manager = SupervisorManager::new(
        config.root,
        config.package_roots,
        config.log_dir,
        config.in_process.into_iter().collect(),
    );
    manager.load().await?;

    let state = Arc::new(ApiState {
        manager: Arc::clone(&manager),
        token: config.token.clone(),
        origins,
        allow_all_origins: allow_all,
    });

    let app = Router::new()
        .route("/healthz", get(healthz_handler))
        .route("/units", get(list_units_handler))
        .route("/units/{slug}", get(one_unit_handler))
        .route("/units/{slug}/logs", get(unit_logs_handler))
        .route("/units/{slug}/riwayat", get(unit_history_handler))
        .route("/units/{slug}/{action}", post(unit_action_handler))
        .route("/reload", post(reload_handler))
        .route("/stream", get(stream_handler))
        .with_state(state);

    let local_addr = listener.local_addr()?;
    let (shutdown_tx, shutdown_rx) = oneshot::channel();

    let server_task = tokio::spawn(async move {
        if let Err(e) = axum::serve(listener, app)
            .with_graceful_shutdown(async move {
                let _ = shutdown_rx.await;
            })
            .await
        {
            error!(error = %e, "supervisor HTTP server terminated with error");
        }
    });

    Ok(SupervisorHandle {
        addr: local_addr,
        token: config.token,
        manager,
        shutdown_tx: Some(shutdown_tx),
        server_task: Some(server_task),
    })
}
