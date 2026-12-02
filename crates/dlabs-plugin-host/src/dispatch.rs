//! Delivery of P2P mailbox frames, bus events, and queued jobs into package guests.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use dlabs_events::{EventBus, RawEvent};
use dlabs_jobs::{JobError, JobHandler, JobQueue, JobRecord, WorkerPool};
use serde_json::Value;
use tokio::sync::broadcast::error::RecvError;
use tracing::{debug, warn};

use crate::manager::PluginHostManager;

/// Guest event carrying one inbound P2P mailbox frame `{type,app,msg_type,id,payload,sender}`.
pub const P2P_INBOUND_EVENT: &str = "p2p.inbound";
/// Wall-clock budget of one `run-job` call.
pub const PACKAGE_JOB_TIMEOUT_SECS: u64 = 1200;
/// Reclaim only after a job outlived its budget, so a slow job is never run twice concurrently.
const PACKAGE_JOB_VISIBILITY_SECS: i64 = PACKAGE_JOB_TIMEOUT_SECS as i64 + 300;
const PACKAGE_JOB_BACKOFF_SECS: u64 = 60;
const PACKAGE_JOB_WORKERS: usize = 4;
const PACKAGE_JOB_POLL: Duration = Duration::from_secs(1);

/// Queue job type for `job` enqueued by package `slug`: `{slug}.{job}`, never doubling the prefix.
pub fn package_job_type(slug: &str, job: &str) -> String {
    match job.strip_prefix(slug).and_then(|rest| rest.strip_prefix('.')) {
        Some(_) => job.to_string(),
        None => format!("{slug}.{job}"),
    }
}

/// Splits a package job type into `(slug, job)` as passed to `run-job`.
pub fn split_package_job_type(job_type: &str) -> Option<(&str, &str)> {
    job_type
        .split_once('.')
        .filter(|(slug, job)| !slug.is_empty() && !job.is_empty())
}

/// Effective `(name, payload)` of a bus event; package events travel wrapped in `CustomEvent`.
pub fn bus_event_name_payload(raw: &RawEvent) -> (String, Value) {
    if raw.name == "CustomEvent"
        && let Some(name) = raw.payload.get("name").and_then(Value::as_str)
    {
        let payload = raw.payload.get("payload").cloned().unwrap_or(Value::Null);
        return (name.to_string(), payload);
    }
    (raw.name.clone(), raw.payload.clone())
}

impl PluginHostManager {
    /// Slugs of loaded packages that receive mailbox frames for `app`.
    pub async fn mailbox_owners(&self, app: &str) -> Vec<String> {
        let mut owners: Vec<String> = self
            .loaded_packages()
            .await
            .into_iter()
            .filter(|p| p.permissions.receives_mailbox(&p.slug, app))
            .map(|p| p.slug.clone())
            .collect();
        owners.sort();
        owners
    }

    /// Slugs of loaded packages holding `p2p.signal`; the frame itself names the peer, not the app.
    pub async fn signal_owners(&self) -> Vec<String> {
        let mut owners: Vec<String> = self
            .loaded_packages()
            .await
            .into_iter()
            .filter(|p| p.permissions.signal)
            .map(|p| p.slug.clone())
            .collect();
        owners.sort();
        owners
    }

    /// Slugs of loaded packages that receive feed frames for `app`.
    pub async fn feed_owners(&self, app: &str) -> Vec<String> {
        let mut owners: Vec<String> = self
            .loaded_packages()
            .await
            .into_iter()
            .filter(|p| p.permissions.receives_feed(app))
            .map(|p| p.slug.clone())
            .collect();
        owners.sort();
        owners
    }

    /// Slug of the package that joined `topic` via `p2p.doc-join`, if any.
    pub async fn doc_owners(&self, topic: &str) -> Vec<String> {
        self.doc_topics.owner(topic).await.into_iter().collect()
    }

    /// Every mailbox app some loaded package receives.
    pub async fn mailbox_apps(&self) -> BTreeSet<String> {
        let mut apps = BTreeSet::new();
        for package in self.loaded_packages().await {
            if !package.permissions.p2p {
                continue;
            }
            apps.insert(package.slug.clone());
            apps.extend(package.permissions.mailboxes.iter().cloned());
        }
        apps
    }

    /// Delivers a mailbox, feed, signal, or doc `change` frame as `p2p.inbound` to its owning package(s).
    /// Returns how many packages handled it; any guest failure is an error so the caller keeps the frame for replay.
    pub async fn dispatch_p2p_frame(&self, frame: &Value) -> Result<usize, String> {
        let frame_type = frame.get("type").and_then(Value::as_str);
        let app = frame.get("app").and_then(Value::as_str).unwrap_or_default();
        let topic = frame.get("topic").and_then(Value::as_str).unwrap_or_default();
        let owners = match frame_type {
            Some("mailbox") => self.mailbox_owners(app).await,
            Some("feed") => self.feed_owners(app).await,
            // Signals carry no app: a package that declared `p2p.signal` sees every frame, so a call can ring a closed workspace.
            Some("signal") => self.signal_owners().await,
            Some("change") => self.doc_owners(topic).await,
            _ => return Ok(0),
        };
        let payload_json = frame.to_string();
        let mut errors = Vec::new();
        for slug in &owners {
            if let Err(error) = self.dispatch_event(slug, P2P_INBOUND_EVENT, &payload_json).await {
                warn!(slug = %slug, app, topic, %error, "Package failed to handle inbound P2P frame");
                errors.push(format!("{slug}: {error}"));
            }
        }
        if errors.is_empty() {
            Ok(owners.len())
        } else {
            Err(errors.join("; "))
        }
    }

    /// Delivers a bus event to every package subscribed to `name`; failures are logged per package.
    pub async fn dispatch_bus_event(&self, name: &str, payload: &Value) -> usize {
        if name == P2P_INBOUND_EVENT {
            return 0;
        }
        let subscribers: Vec<String> = self
            .loaded_packages()
            .await
            .into_iter()
            .filter(|p| p.permissions.subscribes_event(name))
            .map(|p| p.slug.clone())
            .collect();
        let payload_json = payload.to_string();
        for slug in &subscribers {
            if let Err(error) = self.dispatch_event(slug, name, &payload_json).await {
                warn!(slug = %slug, event = name, %error, "Package failed to handle bus event");
            }
        }
        subscribers.len()
    }
}

/// Forwards every bus event to subscribed packages until the bus closes.
pub fn spawn_bus_dispatch(manager: Arc<PluginHostManager>, bus: &EventBus) -> tokio::task::JoinHandle<()> {
    let mut events = bus.subscribe_raw();
    tokio::spawn(async move {
        loop {
            match events.recv().await {
                Ok(raw) => {
                    let (name, payload) = bus_event_name_payload(&raw);
                    let manager = manager.clone();
                    // A slow guest must not stall the bus receiver into lagging.
                    tokio::spawn(async move {
                        manager.dispatch_bus_event(&name, &payload).await;
                    });
                }
                Err(RecvError::Lagged(dropped)) => {
                    warn!(dropped, "Package event dispatch lagged; bus events were dropped");
                }
                Err(RecvError::Closed) => break,
            }
        }
    })
}

/// Runs `{slug}.{job}` queue entries through the owning package's `run-job`.
#[derive(Debug)]
pub struct PackageJobHandler {
    manager: Arc<PluginHostManager>,
}

impl PackageJobHandler {
    pub fn new(manager: Arc<PluginHostManager>) -> Self {
        Self { manager }
    }
}

#[async_trait::async_trait]
impl JobHandler for PackageJobHandler {
    async fn handle(&self, job: &JobRecord) -> Result<(), JobError> {
        let (slug, name) = split_package_job_type(&job.job_type)
            .ok_or_else(|| JobError::Execution(format!("not a package job: {}", job.job_type)))?;
        let output = self
            .manager
            .dispatch_job(slug, name, &job.payload)
            .await
            .map_err(JobError::Execution)?;
        debug!(job_id = job.id, slug, job = name, output = %output, "Package job finished");
        Ok(())
    }
}

/// Starts the in-process worker pool that executes package jobs; stop it with `WorkerPool::stop`.
pub async fn start_package_job_worker(manager: Arc<PluginHostManager>, queue: JobQueue) -> WorkerPool {
    let pool = WorkerPool::new(queue)
        .with_visibility_timeout(PACKAGE_JOB_VISIBILITY_SECS)
        .with_backoff_base(PACKAGE_JOB_BACKOFF_SECS);
    pool.set_fallback_handler(PackageJobHandler::new(manager)).await;
    pool.start(PACKAGE_JOB_WORKERS, PACKAGE_JOB_POLL);
    pool
}

#[cfg(test)]
mod tests {
    use super::{package_job_type, split_package_job_type};

    #[test]
    fn package_job_type_prefixes_once_and_splits_back() {
        assert_eq!(package_job_type("aichat", "contact-reply"), "aichat.contact-reply");
        assert_eq!(package_job_type("aichat", "aichat.contact-reply"), "aichat.contact-reply");
        assert_eq!(package_job_type("ai", "aichat"), "ai.aichat");
        assert_eq!(split_package_job_type("aichat.contact-reply"), Some(("aichat", "contact-reply")));
        assert_eq!(split_package_job_type("dchat.a.b"), Some(("dchat", "a.b")));
        assert_eq!(split_package_job_type("orphan"), None);
    }
}
