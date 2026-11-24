use std::fmt;
use std::sync::Arc;

pub type JobHandlerFn = Arc<dyn Fn(&str) -> Result<String, String> + Send + Sync>;

pub struct Job {
    pub name: String,
    pub handler: JobHandlerFn,
}

impl fmt::Debug for Job {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Job")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

#[derive(Default, Clone)]
pub struct JobRegistry {
    jobs: Vec<Arc<Job>>,
}

impl fmt::Debug for JobRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("JobRegistry")
            .field("jobs_count", &self.jobs.len())
            .finish()
    }
}

impl JobRegistry {
    pub fn new() -> Self {
        Self { jobs: Vec::new() }
    }

    pub fn register<F>(&mut self, name: impl Into<String>, handler: F) -> &mut Self
    where
        F: Fn(&str) -> Result<String, String> + Send + Sync + 'static,
    {
        self.jobs.push(Arc::new(Job {
            name: name.into(),
            handler: Arc::new(handler),
        }));
        self
    }

    pub fn run(&self, name: &str, payload_json: &str) -> Result<String, String> {
        if let Some(job) = self.jobs.iter().find(|j| j.name == name) {
            (job.handler)(payload_json)
        } else {
            Err(format!("Job '{name}' not found"))
        }
    }
}
