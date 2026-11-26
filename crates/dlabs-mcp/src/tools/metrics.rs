use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{json, Value};

use crate::protocol::ToolCallResult;
use crate::registry::ToolRegistry;
use crate::tool::{Tool, ToolContext, ToolError};

/// Package that owns the metrics tools (the built-in `metrics` widget).
pub const METRICS_PACKAGE: &str = "metrics";

/// HTTP access to the metricsd daemon at a configured base URL.
#[derive(Debug, Clone)]
struct MetricsDaemon {
    base: String,
    client: reqwest::Client,
}

impl MetricsDaemon {
    fn new(base: &str) -> Self {
        Self {
            base: base.trim_end_matches('/').to_string(),
            client: reqwest::Client::new(),
        }
    }

    async fn get(
        &self,
        path: &str,
        query: &[(&str, &str)],
        timeout: Duration,
    ) -> Result<reqwest::Response, ToolCallResult> {
        let mut req = self
            .client
            .get(format!("{}{path}", self.base))
            .timeout(timeout);
        if !query.is_empty() {
            req = req.query(query);
        }
        req.send().await.map_err(|e| {
            ToolCallResult::error(format!("Cannot reach the metricsd daemon: {e}"))
        })
    }

    /// Forwards a successful JSON body, or reports the daemon status with its body.
    async fn json_or_error(resp: reqwest::Response) -> ToolCallResult {
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return ToolCallResult::error(format!(
                "The metricsd daemon replied with status {}: {body}",
                status.as_u16()
            ));
        }
        ToolCallResult::json(&resp.json::<Value>().await.unwrap_or(Value::Null))
    }
}

fn str_arg<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// `metrics.snapshot`
#[derive(Debug)]
pub struct MetricsSnapshotTool {
    daemon: MetricsDaemon,
}

#[async_trait]
impl Tool for MetricsSnapshotTool {
    fn name(&self) -> &str {
        "metrics.snapshot"
    }

    fn description(&self) -> &str {
        "CURRENT system metrics sample from the metricsd daemon: CPU (total + per core), RAM, swap, disk, network throughput (rx_bps/tx_bps in bytes per second, per interface) and, while the System Monitor window is open, the top processes. Use when the user asks how much CPU/RAM/bandwidth is in use now or how much storage is left."
    }

    fn input_schema(&self) -> Value {
        json!({ "type": "object", "properties": {} })
    }

    fn is_read_only(&self) -> bool {
        true
    }

    fn is_allowed_with_peer_data(&self) -> bool {
        false
    }

    async fn execute(&self, _ctx: &ToolContext, _args: &Value) -> Result<ToolCallResult, ToolError> {
        let resp = match self
            .daemon
            .get("/snapshot", &[], Duration::from_secs(3))
            .await
        {
            Ok(r) => r,
            Err(err) => return Ok(err),
        };
        let status = resp.status();
        if status == reqwest::StatusCode::SERVICE_UNAVAILABLE {
            return Ok(ToolCallResult::error(
                "The metricsd daemon has no sample yet (just started).",
            ));
        }
        if !status.is_success() {
            return Ok(ToolCallResult::error(format!(
                "The metricsd daemon replied with status {}.",
                status.as_u16()
            )));
        }
        Ok(ToolCallResult::json(
            &resp.json::<Value>().await.unwrap_or(Value::Null),
        ))
    }
}

/// `metrics.history`
#[derive(Debug)]
pub struct MetricsHistoryTool {
    daemon: MetricsDaemon,
}

#[async_trait]
impl Tool for MetricsHistoryTool {
    fn name(&self) -> &str {
        "metrics.history"
    }

    fn description(&self) -> &str {
        "System metrics history (CPU, RAM, swap, disk, network rx/tx bytes per second) from the metricsd daemon. No arguments: the last ~120 samples (live, full resolution). With range (e.g. \"1h\", \"24h\", \"7d\") and optional step (e.g. \"5m\"): queried from long-term storage, each bucket holding averages plus peaks (cpu_max, ram_max, net.rx_max/tx_max). Use when the user asks about usage trends, not just the current value (use metrics.snapshot for that)."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "range": {
                    "type": "string",
                    "description": "Duration such as \"30m\", \"24h\", \"7d\" or \"2w\". Leave empty for the live ring buffer."
                },
                "step": {
                    "type": "string",
                    "description": "Downsample interval, e.g. \"1m\", \"5m\". Defaults to about 300 points over the range, only used when range is set."
                }
            }
        })
    }

    fn is_read_only(&self) -> bool {
        true
    }

    fn is_allowed_with_peer_data(&self) -> bool {
        false
    }

    async fn execute(&self, _ctx: &ToolContext, args: &Value) -> Result<ToolCallResult, ToolError> {
        let query: Vec<(&str, &str)> = [("range", str_arg(args, "range")), ("step", str_arg(args, "step"))]
            .into_iter()
            .filter_map(|(k, v)| v.map(|v| (k, v)))
            .collect();
        match self
            .daemon
            .get("/history", &query, Duration::from_secs(5))
            .await
        {
            Ok(resp) => Ok(MetricsDaemon::json_or_error(resp).await),
            Err(err) => Ok(err),
        }
    }
}

/// `metrics.events`
#[derive(Debug)]
pub struct MetricsEventsTool {
    daemon: MetricsDaemon,
}

#[async_trait]
impl Tool for MetricsEventsTool {
    fn name(&self) -> &str {
        "metrics.events"
    }

    fn description(&self) -> &str {
        "Threshold events logged by the metricsd daemon: periods when CPU, RAM, swap or disk stayed above its alert threshold (default CPU/RAM/disk 90%, swap 80%, sustained 60 s). Each event has metric, threshold, peak, started_at and ended_at (unix seconds; ended_at null = still ongoing), newest first. Use when the user asks whether the machine was overloaded, when it slowed down, or how often the disk filled up."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "range": {
                    "type": "string",
                    "description": "Look-back window such as \"1h\", \"24h\" or \"7d\". Defaults to 24h."
                }
            }
        })
    }

    fn is_read_only(&self) -> bool {
        true
    }

    fn is_allowed_with_peer_data(&self) -> bool {
        false
    }

    async fn execute(&self, _ctx: &ToolContext, args: &Value) -> Result<ToolCallResult, ToolError> {
        let range = str_arg(args, "range");
        let query: Vec<(&str, &str)> = range.map(|r| ("range", r)).into_iter().collect();
        match self
            .daemon
            .get("/events", &query, Duration::from_secs(5))
            .await
        {
            Ok(resp) => Ok(MetricsDaemon::json_or_error(resp).await),
            Err(err) => Ok(err),
        }
    }
}

/// Registers `metrics.snapshot`, `metrics.history` and `metrics.events` against the daemon at `daemon_base`
/// (e.g. `http://127.0.0.1:3030`), owned by the `metrics` package.
pub fn register_metrics_tools(registry: &ToolRegistry, daemon_base: &str) {
    let daemon = MetricsDaemon::new(daemon_base);
    registry.register_package_tool(
        METRICS_PACKAGE,
        Arc::new(MetricsSnapshotTool {
            daemon: daemon.clone(),
        }),
    );
    registry.register_package_tool(
        METRICS_PACKAGE,
        Arc::new(MetricsHistoryTool {
            daemon: daemon.clone(),
        }),
    );
    registry.register_package_tool(METRICS_PACKAGE, Arc::new(MetricsEventsTool { daemon }));
}
