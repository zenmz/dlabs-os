//! Axum HTTP router, SSE streaming, and server lifecycle management for metrics.

use crate::collector::{Collector, Frame, SubscriberGuard};
use crate::config::MetricsConfig;
use crate::recorder::{Evaluator, Metric, Recorder, Rule};
use crate::store::MetricsStore;
use crate::types::{history_step, parse_range, HostInfo, Sample};
use axum::extract::{Query, State};
use axum::http::{HeaderValue, Method, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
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
use tokio::sync::{watch, Mutex};
use tokio::task::JoinHandle;
use tokio_stream::wrappers::BroadcastStream;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tracing::info;

/// Keeps idle proxies from closing the stream and lets the client notice a dead daemon.
const SSE_HEARTBEAT: Duration = Duration::from_secs(15);
const EVENTS_DEFAULT_RANGE: Duration = Duration::from_secs(24 * 3600);
const EVENTS_LIMIT: i64 = 200;
/// Time below `threshold - hysteresis` before an event closes.
const ALERT_CLEAR: Duration = Duration::from_secs(30);

#[derive(Debug, Error)]
pub enum MetricsServerError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("store error: {0}")]
    Store(#[from] crate::store::StoreError),
}

#[derive(Clone, Debug)]
struct AppState {
    collector: Arc<Collector>,
    store: Arc<MetricsStore>,
    persist_every: Duration,
}

/// Query parameters for GET /history.
#[derive(Debug, Deserialize)]
pub struct HistoryQuery {
    pub range: Option<String>,
    pub step: Option<String>,
}

#[derive(Debug, Deserialize)]
struct EventsQuery {
    range: Option<String>,
}

#[derive(Debug, Deserialize)]
struct StreamQuery {
    detail: Option<String>,
}

/// Keeps the subscriber counted until the SSE client disconnects.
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
    shutdown_tx: watch::Sender<bool>,
    tasks: Arc<Mutex<Vec<JoinHandle<()>>>>,
}

impl MetricsHandle {
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    pub fn host_info(&self) -> HostInfo {
        self.collector.host_info()
    }

    pub fn latest(&self) -> Option<Sample> {
        self.collector.latest()
    }

    pub fn history(&self) -> Vec<Sample> {
        self.collector.history()
    }

    pub async fn query_history(
        &self,
        range: Duration,
        step: Duration,
    ) -> Result<Vec<Sample>, crate::store::StoreError> {
        self.store.query(range, step).await
    }

    pub fn collector(&self) -> &Arc<Collector> {
        &self.collector
    }

    pub fn store(&self) -> &Arc<MetricsStore> {
        &self.store
    }

    /// Stops the HTTP server and background tasks; the partial history window is flushed first.
    pub async fn shutdown(&self) {
        let _ = self.shutdown_tx.send(true);
        let tasks = std::mem::take(&mut *self.tasks.lock().await);
        for task in tasks {
            let _ = task.await;
        }
    }
}

fn alert_rules(cfg: &MetricsConfig) -> Vec<Rule> {
    let rule = |metric, threshold, hysteresis| Rule {
        metric,
        threshold,
        hysteresis,
        sustain: cfg.alert_sustain,
        clear: ALERT_CLEAR,
    };
    vec![
        rule(Metric::Cpu, cfg.alert_cpu, 10.0),
        rule(Metric::Ram, cfg.alert_ram, 10.0),
        rule(Metric::Swap, cfg.alert_swap, 10.0),
        rule(Metric::Disk, cfg.alert_disk, 2.0),
    ]
}

#[derive(Debug)]
pub struct MetricsServer;

impl MetricsServer {
    /// Binds the listener first (a busy port fails loudly), then starts sampling, processes and retention.
    pub async fn start(config: MetricsConfig) -> Result<MetricsHandle, MetricsServerError> {
        let listener = tokio::net::TcpListener::bind(config.addr).await?;
        let local_addr = listener.local_addr()?;

        let store = Arc::new(MetricsStore::open(&config.db_path, config.retention).await?);
        let (collector, wake_rx) = Collector::new(&config);
        let (shutdown_tx, shutdown_rx) = watch::channel(false);

        let recorder = Recorder::new(
            Arc::clone(&store),
            Evaluator::new(alert_rules(&config)),
            config.persist_interval,
        );
        let sampling = tokio::spawn(Arc::clone(&collector).run_loop(
            wake_rx,
            Some(recorder),
            config.interval,
            config.idle_interval,
            shutdown_rx.clone(),
        ));
        let procs = tokio::spawn(
            Arc::clone(&collector).run_procs(config.proc_interval, shutdown_rx.clone()),
        );

        let store_retention = Arc::clone(&store);
        let mut retention_rx = shutdown_rx.clone();
        let retention = tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_secs(3600));
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    _ = retention_rx.changed() => break,
                    _ = ticker.tick() => {
                        let _ = store_retention.cleanup_retention().await;
                    }
                }
            }
        });

        let app = Router::new()
            .route("/healthz", get(healthz))
            .route("/info", get(handle_info))
            .route("/snapshot", get(handle_snapshot))
            .route("/history", get(handle_history))
            .route("/events", get(handle_events))
            .route("/stream", get(handle_stream))
            .layer(cors_layer(&config.allow_origin))
            .with_state(AppState {
                collector: Arc::clone(&collector),
                store: Arc::clone(&store),
                persist_every: config.persist_interval,
            });

        info!(
            addr = %local_addr,
            interval = ?config.interval,
            idle = ?config.idle_interval,
            persist = ?config.persist_interval,
            retention = ?config.retention,
            mount = %config.mountpoint.display(),
            alert_cpu = config.alert_cpu,
            alert_ram = config.alert_ram,
            alert_swap = config.alert_swap,
            alert_disk = config.alert_disk,
            sustain = ?config.alert_sustain,
            "metricsd HTTP server listening"
        );

        let mut server_rx = shutdown_rx;
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app)
                .with_graceful_shutdown(async move {
                    let _ = server_rx.changed().await;
                })
                .await;
        });

        Ok(MetricsHandle {
            local_addr,
            collector,
            store,
            shutdown_tx,
            tasks: Arc::new(Mutex::new(vec![server, sampling, procs, retention])),
        })
    }
}

fn error_response(status: StatusCode, msg: &str) -> Response {
    (status, Json(json!({ "error": msg }))).into_response()
}

async fn healthz() -> &'static str {
    "ok\n"
}

async fn handle_info(State(state): State<AppState>) -> Json<HostInfo> {
    Json(state.collector.host_info())
}

async fn handle_snapshot(State(state): State<AppState>) -> Response {
    match state.collector.latest() {
        Some(sample) => Json(sample).into_response(),
        None => error_response(StatusCode::SERVICE_UNAVAILABLE, "no data yet"),
    }
}

/// No `range`: the live ring buffer. With `range` (and optional `step`): SQLite buckets.
async fn handle_history(State(state): State<AppState>, Query(q): Query<HistoryQuery>) -> Response {
    let range = q.range.as_deref().unwrap_or("");
    if range.is_empty() {
        return Json(state.collector.history()).into_response();
    }
    let Ok(range) = parse_range(range) else {
        return error_response(StatusCode::BAD_REQUEST, "bad range");
    };
    let step = history_step(range, q.step.as_deref().unwrap_or(""), state.persist_every);
    match state.store.query(range, step).await {
        Ok(samples) => Json(samples).into_response(),
        Err(_) => error_response(StatusCode::INTERNAL_SERVER_ERROR, "query failed"),
    }
}

/// Events overlapping the range (default 24h), newest first.
async fn handle_events(State(state): State<AppState>, Query(q): Query<EventsQuery>) -> Response {
    let range = match q.range.as_deref().filter(|r| !r.is_empty()) {
        None => EVENTS_DEFAULT_RANGE,
        Some(r) => match parse_range(r) {
            Ok(d) => d,
            Err(_) => return error_response(StatusCode::BAD_REQUEST, "bad range"),
        },
    };
    match state.store.query_events(range, EVENTS_LIMIT).await {
        Ok(events) => Json(events).into_response(),
        Err(_) => error_response(StatusCode::INTERNAL_SERVER_ERROR, "query failed"),
    }
}

/// SSE; `?detail=1` (the System Monitor window) adds per-core, interfaces and top processes.
async fn handle_stream(
    State(state): State<AppState>,
    Query(q): Query<StreamQuery>,
) -> Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>> {
    let detail = q.detail.as_deref() == Some("1");
    let (rx, guard) = state.collector.subscribe(detail);

    // the latest sample goes out right away so the client does not wait for the first tick
    let head = state
        .collector
        .latest()
        .map(|s| Ok(Event::default().data(state.collector.encode(&s, detail))));

    let tail = BroadcastStream::new(rx).filter_map(move |res| {
        std::future::ready(res.ok().and_then(|frame: Arc<Frame>| {
            frame
                .payload(detail)
                .map(|data| Ok(Event::default().data(data)))
        }))
    });

    let stream = GuardedStream {
        stream: tokio_stream::iter(head).chain(tail),
        _guard: guard,
    };

    Sse::new(stream).keep_alive(KeepAlive::new().interval(SSE_HEARTBEAT).text("ping"))
}

/// Reflects only allowlisted origins: metricsd binds localhost but browsers reach it cross-origin.
fn cors_layer(allow_origin: &str) -> CorsLayer {
    let origins: Vec<&str> = allow_origin
        .split(',')
        .map(str::trim)
        .filter(|o| !o.is_empty())
        .collect();
    let layer = CorsLayer::new().allow_methods([Method::GET, Method::OPTIONS]);
    if origins.contains(&"*") {
        return layer.allow_origin(AllowOrigin::any());
    }
    let values: Vec<HeaderValue> = origins.iter().filter_map(|o| o.parse().ok()).collect();
    layer.allow_origin(values)
}
