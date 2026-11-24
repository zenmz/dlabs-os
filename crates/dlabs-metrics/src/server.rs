//! Axum HTTP router, SSE streaming, and server lifecycle management for metrics.

use crate::collector::{Collector, SubscriberGuard};
use crate::config::MetricsConfig;
use crate::store::MetricsStore;
use crate::types::{parse_duration, HostInfo, Sample};
use axum::extract::{Query, State};
use axum::http::{HeaderValue, Method, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::json;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;
use thiserror::Error;
use tokio::sync::{oneshot, Mutex};
use tokio_stream::wrappers::BroadcastStream;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tracing::info;

#[derive(Debug, Error)]
pub enum MetricsServerError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("store error: {0}")]
    Store(#[from] crate::store::StoreError),
}

/// Shared router state.
#[derive(Clone, Debug)]
struct AppState {
    collector: Arc<Collector>,
    store: Arc<MetricsStore>,
}

/// Query parameters for GET /history.
#[derive(Debug, Deserialize)]
pub struct HistoryQuery {
    pub range: Option<String>,
    pub step: Option<String>,
}

/// Stream wrapper ensuring `SubscriberGuard` is dropped only when the SSE client disconnects.
struct GuardedStream<S> {
    stream: S,
    _guard: SubscriberGuard,
}

impl<S: futures_util::Stream<Item = Result<Event, Infallible>> + Unpin> futures_util::Stream
    for GuardedStream<S>
{
    type Item = Result<Event, Infallible>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        Pin::new(&mut self.stream).poll_next(cx)
    }
}

/// Running metrics daemon/service handle.
#[derive(Clone, Debug)]
pub struct MetricsHandle {
    local_addr: SocketAddr,
    collector: Arc<Collector>,
    store: Arc<MetricsStore>,
    shutdown_tx: Arc<Mutex<Option<oneshot::Sender<()>>>>,
    collector_shutdown_tx: Arc<Mutex<Option<oneshot::Sender<()>>>>,
    retention_shutdown_tx: Arc<Mutex<Option<oneshot::Sender<()>>>>,
    server_task: Arc<Mutex<Option<tokio::task::JoinHandle<()>>>>,
}

impl MetricsHandle {
    /// Returns the bound local socket address.
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Returns the static host info.
    pub fn host_info(&self) -> &HostInfo {
        self.collector.host_info()
    }

    /// Returns the latest metrics sample.
    pub async fn latest(&self) -> Option<Sample> {
        self.collector.latest().await
    }

    /// Returns the in-memory ring buffer samples.
    pub async fn history(&self) -> Vec<Sample> {
        self.collector.history().await
    }

    /// Queries the SQLite store for downsampled history.
    pub async fn query_history(
        &self,
        range: Duration,
        step: Duration,
    ) -> Result<Vec<Sample>, crate::store::StoreError> {
        self.store.query(range, step).await
    }

    /// Returns reference to collector.
    pub fn collector(&self) -> &Arc<Collector> {
        &self.collector
    }

    /// Returns reference to store.
    pub fn store(&self) -> &Arc<MetricsStore> {
        &self.store
    }

    /// Gracefully shuts down the metrics HTTP server and background sampling tasks.
    pub async fn shutdown(&self) {
        if let Some(tx) = self.shutdown_tx.lock().await.take() {
            let _ = tx.send(());
        }
        if let Some(tx) = self.collector_shutdown_tx.lock().await.take() {
            let _ = tx.send(());
        }
        if let Some(tx) = self.retention_shutdown_tx.lock().await.take() {
            let _ = tx.send(());
        }
        let task = self.server_task.lock().await.take();
        if let Some(handle) = task {
            let _ = handle.await;
        }
    }
}

#[derive(Debug)]
pub struct MetricsServer;

impl MetricsServer {
    /// Starts the metrics service, binds the HTTP listener, and launches background tasks.
    pub async fn start(config: MetricsConfig) -> Result<MetricsHandle, MetricsServerError> {
        let store = Arc::new(MetricsStore::open(&config.db_path, config.retention).await?);
        let (collector, wake_rx) = Collector::new(config.mountpoint, config.history_size);

        let (collector_shutdown_tx, collector_shutdown_rx) = oneshot::channel::<()>();
        let (retention_shutdown_tx, mut retention_shutdown_rx) = oneshot::channel::<()>();
        let (server_shutdown_tx, server_shutdown_rx) = oneshot::channel::<()>();

        // Spawn background collector loop
        let col_clone = Arc::clone(&collector);
        let store_clone = Arc::clone(&store);
        tokio::spawn(async move {
            col_clone
                .run_loop(
                    wake_rx,
                    Some(store_clone),
                    config.interval,
                    config.idle_interval,
                    config.persist_interval,
                    collector_shutdown_rx,
                )
                .await;
        });

        // Spawn background retention loop (runs every hour)
        let store_retention = Arc::clone(&store);
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_secs(3600));
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    _ = &mut retention_shutdown_rx => break,
                    _ = ticker.tick() => {
                        let _ = store_retention.cleanup_retention().await;
                    }
                }
            }
        });

        // Build Axum HTTP Router
        let app_state = AppState {
            collector: Arc::clone(&collector),
            store: Arc::clone(&store),
        };

        let app = Router::new()
            .route("/healthz", get(healthz))
            .route("/info", get(handle_info))
            .route("/snapshot", get(handle_snapshot))
            .route("/history", get(handle_history))
            .route("/stream", get(handle_stream))
            .layer(cors_layer(&config.allow_origin))
            .with_state(app_state);

        let listener = tokio::net::TcpListener::bind(config.addr).await?;
        let local_addr = listener.local_addr()?;
        info!(addr = %local_addr, "metricsd HTTP server listening");

        let server_task = tokio::spawn(async move {
            let _ = axum::serve(listener, app)
                .with_graceful_shutdown(async move {
                    let _ = server_shutdown_rx.await;
                })
                .await;
        });

        Ok(MetricsHandle {
            local_addr,
            collector,
            store,
            shutdown_tx: Arc::new(Mutex::new(Some(server_shutdown_tx))),
            collector_shutdown_tx: Arc::new(Mutex::new(Some(collector_shutdown_tx))),
            retention_shutdown_tx: Arc::new(Mutex::new(Some(retention_shutdown_tx))),
            server_task: Arc::new(Mutex::new(Some(server_task))),
        })
    }
}

// --- Route Handlers ---

async fn healthz() -> &'static str {
    "ok\n"
}

async fn handle_info(State(state): State<AppState>) -> impl IntoResponse {
    Json(state.collector.host_info().clone())
}

async fn handle_snapshot(State(state): State<AppState>) -> impl IntoResponse {
    if let Some(sample) = state.collector.latest().await {
        (StatusCode::OK, Json(json!(sample))).into_response()
    } else {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "error": "no data yet" })),
        )
            .into_response()
    }
}

async fn handle_history(
    State(state): State<AppState>,
    Query(q): Query<HistoryQuery>,
) -> impl IntoResponse {
    let range_str = q.range.as_deref().unwrap_or("").trim();
    if range_str.is_empty() {
        // Return live in-memory ring buffer
        return (StatusCode::OK, Json(json!(state.collector.history().await))).into_response();
    }

    let range_dur = match parse_duration(range_str) {
        Ok(d) => d,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "bad range" })),
            )
                .into_response();
        }
    };

    let step_dur = q
        .step
        .as_deref()
        .and_then(|s| parse_duration(s).ok())
        .unwrap_or(Duration::from_secs(60));

    match state.store.query(range_dur, step_dur).await {
        Ok(samples) => (StatusCode::OK, Json(json!(samples))).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("query failed: {e}") })),
        )
            .into_response(),
    }
}

async fn handle_stream(
    State(state): State<AppState>,
) -> Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>> {
    let (rx, guard) = state.collector.subscribe();
    let latest = state.collector.latest().await;

    let head_events: Vec<Result<Event, Infallible>> = match latest {
        Some(sample) => {
            let data = serde_json::to_string(&sample).unwrap_or_default();
            vec![Ok(Event::default().data(data))]
        }
        None => vec![],
    };

    let head_stream = tokio_stream::iter(head_events);
    let tail_stream = BroadcastStream::new(rx).filter_map(|res| {
        std::future::ready(match res {
            Ok(sample) => {
                let data = serde_json::to_string(&sample).unwrap_or_default();
                Some(Ok(Event::default().data(data)))
            }
            Err(_) => None,
        })
    });

    let combined = head_stream.chain(tail_stream);
    let guarded = GuardedStream {
        stream: combined,
        _guard: guard,
    };

    Sse::new(guarded).keep_alive(KeepAlive::default())
}

fn cors_layer(allow_origin: &str) -> CorsLayer {
    if allow_origin == "*" || allow_origin.split(',').any(|o| o.trim() == "*") {
        CorsLayer::new()
            .allow_origin(AllowOrigin::any())
            .allow_methods([Method::GET, Method::OPTIONS])
    } else {
        let origins: Vec<HeaderValue> = allow_origin
            .split(',')
            .filter_map(|s| {
                let clean = s.trim();
                if clean.is_empty() {
                    None
                } else {
                    clean.parse::<HeaderValue>().ok()
                }
            })
            .collect();

        if origins.is_empty() {
            CorsLayer::new().allow_origin(AllowOrigin::any())
        } else {
            CorsLayer::new()
                .allow_origin(origins)
                .allow_methods([Method::GET, Method::OPTIONS])
        }
    }
}
