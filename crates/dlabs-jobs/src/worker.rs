//! Worker pool and job execution.

use crate::error::JobError;
use crate::models::JobRecord;
use crate::queue::JobQueue;
use async_trait::async_trait;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::RwLock;

/// Handler trait for executing a job.
#[async_trait]
pub trait JobHandler: std::fmt::Debug + Send + Sync + 'static {
    async fn handle(&self, job: &JobRecord) -> Result<(), JobError>;
}

/// Dynamic function wrapper for closure-based handlers.
pub struct FnJobHandler<F> {
    func: F,
}

impl<F> FnJobHandler<F> {
    pub fn new(func: F) -> Self {
        Self { func }
    }
}

impl<F, Fut> std::fmt::Debug for FnJobHandler<F>
where
    F: Fn(JobRecord) -> Fut + Send + Sync + 'static,
    Fut: std::future::Future<Output = Result<(), JobError>> + Send + 'static,
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FnJobHandler").finish_non_exhaustive()
    }
}

#[async_trait]
impl<F, Fut> JobHandler for FnJobHandler<F>
where
    F: Fn(JobRecord) -> Fut + Send + Sync + 'static,
    Fut: std::future::Future<Output = Result<(), JobError>> + Send + 'static,
{
    async fn handle(&self, job: &JobRecord) -> Result<(), JobError> {
        (self.func)(job.clone()).await
    }
}

/// Asynchronous worker pool consuming jobs from `JobQueue`.
#[derive(Debug, Clone)]
pub struct WorkerPool {
    queue: JobQueue,
    handlers: Arc<RwLock<HashMap<String, Arc<dyn JobHandler>>>>,
    fallback: Arc<RwLock<Option<Arc<dyn JobHandler>>>>,
    running: Arc<AtomicBool>,
    visibility_timeout_secs: i64,
    backoff_base_secs: u64,
}

impl WorkerPool {
    pub fn new(queue: JobQueue) -> Self {
        Self {
            queue,
            handlers: Arc::new(RwLock::new(HashMap::new())),
            fallback: Arc::new(RwLock::new(None)),
            running: Arc::new(AtomicBool::new(false)),
            visibility_timeout_secs: 60,
            backoff_base_secs: 2,
        }
    }

    pub fn with_visibility_timeout(mut self, timeout_secs: i64) -> Self {
        self.visibility_timeout_secs = timeout_secs;
        self
    }

    pub fn with_backoff_base(mut self, backoff_base_secs: u64) -> Self {
        self.backoff_base_secs = backoff_base_secs;
        self
    }

    /// Registers a handler for the given `job_type`.
    pub async fn register_handler<H: JobHandler>(&self, job_type: &str, handler: H) {
        let mut map = self.handlers.write().await;
        map.insert(job_type.to_string(), Arc::new(handler));
    }

    /// Registers a closure as a handler for the given `job_type`.
    pub async fn register_fn<F, Fut>(&self, job_type: &str, func: F)
    where
        F: Fn(JobRecord) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = Result<(), JobError>> + Send + 'static,
    {
        self.register_handler(job_type, FnJobHandler::new(func))
            .await;
    }

    /// Registers the handler for job types without an exact handler (e.g. package jobs routed by prefix).
    pub async fn set_fallback_handler<H: JobHandler>(&self, handler: H) {
        *self.fallback.write().await = Some(Arc::new(handler));
    }

    /// Spawns worker tasks in the background.
    pub fn start(&self, num_workers: usize, poll_interval: Duration) -> Vec<tokio::task::JoinHandle<()>> {
        self.running.store(true, Ordering::SeqCst);
        let mut handles = Vec::with_capacity(num_workers);

        for _ in 0..num_workers {
            let pool = self.clone();
            let handle = tokio::spawn(async move {
                while pool.running.load(Ordering::Relaxed) {
                    let processed = pool.process_one("default").await;
                    if !processed {
                        tokio::time::sleep(poll_interval).await;
                    }
                }
            });
            handles.push(handle);
        }

        handles
    }

    /// Stops the worker pool.
    pub fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
    }

    /// Attempts to claim and process a single job from the specified queue.
    /// Returns true if a job was processed, false if queue was empty.
    pub async fn process_one(&self, queue_name: &str) -> bool {
        let job = match self
            .queue
            .claim(queue_name, self.visibility_timeout_secs)
            .await
        {
            Ok(Some(j)) => j,
            Ok(None) => return false,
            Err(e) => {
                tracing::error!("Error claiming job: {e}");
                return false;
            }
        };

        let handler = {
            let map = self.handlers.read().await;
            map.get(&job.job_type).cloned()
        };
        let handler = match handler {
            Some(h) => Some(h),
            None => self.fallback.read().await.clone(),
        };

        match handler {
            Some(h) => {
                tracing::debug!("Executing job #{} (type: {})", job.id, job.job_type);
                match h.handle(&job).await {
                    Ok(()) => {
                        if let Err(e) = self.queue.complete(job.id).await {
                            tracing::error!("Failed to complete job #{}: {e}", job.id);
                        }
                    }
                    Err(e) => {
                        tracing::warn!("Job #{} failed: {e}", job.id);
                        let _ = self
                            .queue
                            .fail(job.id, &e.to_string(), self.backoff_base_secs)
                            .await;
                    }
                }
            }
            None => {
                let err_msg = format!("No handler registered for job_type: {}", job.job_type);
                tracing::warn!("{err_msg}");
                let _ = self
                    .queue
                    .fail(job.id, &err_msg, self.backoff_base_secs)
                    .await;
            }
        }

        true
    }
}
