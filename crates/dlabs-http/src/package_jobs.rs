//! Manifest `jobs[]`: recurring guest jobs registered with the core scheduler and enqueued on `core_jobs`.

use crate::packages::manifest::{ManifestJob, manifest_jobs, scan_raw_packages};
use crate::router::AppState;
use dlabs_jobs::scheduler::SchedulerService;
use dlabs_jobs::{EnqueueOptions, JobQueue, Schedule};
use dlabs_plugin_host::PluginHostManager;
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;
use tokio::task::JoinHandle;
use tracing::{info, warn};

/// The scheduler ticks once per second, so a `every` tighter than that gains nothing.
const TICK: Duration = Duration::from_secs(1);

/// Running manifest schedule: the registered items and the tick loop driving them.
#[derive(Debug)]
pub struct PackageJobSchedule {
    task: JoinHandle<()>,
}

impl PackageJobSchedule {
    pub fn shutdown(self) {
        self.task.abort();
    }
}

/// Registers `jobs[]` of every enabled package that loaded, then ticks them once per second.
pub async fn start(state: &AppState, manager: Arc<PluginHostManager>) -> PackageJobSchedule {
    let scheduler = SchedulerService::new();
    let Some(queue) = manager.services().job_queue.clone() else {
        warn!("package job schedule: no job queue on the host; manifest jobs stay idle");
        return PackageJobSchedule { task: tokio::spawn(std::future::pending()) };
    };
    for kind in ["plugins", "widgets"] {
        for (dir, value) in scan_raw_packages(state.package_roots(), kind) {
            let slug = value.get("slug").and_then(Value::as_str).unwrap_or_default().to_string();
            if slug.is_empty() || !dir.join("server/backend.wasm").is_file() {
                continue;
            }
            let jobs = match manifest_jobs(&value) {
                Ok(jobs) => jobs,
                Err(error) => {
                    warn!(slug = %slug, error = %error, "package job schedule: manifest jobs rejected");
                    continue;
                }
            };
            if jobs.is_empty() {
                continue;
            }
            if manager.get_package(&slug).await.is_none() {
                warn!(slug = %slug, "package job schedule: package has jobs but did not load");
                continue;
            }
            for job in jobs {
                register(&scheduler, &queue, &slug, &job).await;
                info!(slug = %slug, job = %job.name, "package job scheduled");
            }
        }
    }

    let task = tokio::spawn({
        let scheduler = scheduler.clone();
        async move {
            let mut ticker = tokio::time::interval(TICK);
            loop {
                ticker.tick().await;
                scheduler.tick(chrono::Utc::now()).await;
            }
        }
    });
    PackageJobSchedule { task }
}

/// Registers one manifest job; its action enqueues `{slug}.{name}` so the package job worker runs it.
pub async fn register(
    scheduler: &SchedulerService,
    queue: &JobQueue,
    slug: &str,
    job: &ManifestJob,
) {
    let Ok(schedule) = Schedule::parse_map(&job.schedule) else {
        return;
    };
    let job_type = dlabs_plugin_host::dispatch::package_job_type(slug, &job.name);
    let payload = job.payload.to_string();
    let queue = queue.clone();
    let name = format!("{slug}.{}", job.name);
    let key = name.clone();
    scheduler
        .register(
            name,
            schedule,
            Arc::new(move || {
                let queue = queue.clone();
                let job_type = job_type.clone();
                let payload = payload.clone();
                let key = key.clone();
                tokio::spawn(async move {
                    let mut options = EnqueueOptions::default();
                    // One pending row per occurrence: a slow guest must not stack runs.
                    options.unique_key = Some(format!("schedule:{key}"));
                    match queue.enqueue(&job_type, &payload, options).await {
                        Ok(Some(id)) => info!(job = %job_type, id, "package job enqueued"),
                        Ok(None) => {}
                        Err(error) => warn!(job = %job_type, error = %error, "package job enqueue failed"),
                    }
                });
            }),
        )
        .await;
}
