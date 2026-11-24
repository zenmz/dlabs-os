//! Scheduler module with 5-field cron and interval support.

pub mod cron;
pub mod schedule;

pub use cron::Cron;
pub use schedule::{due, Overlap, Schedule};

use chrono::{DateTime, Utc};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

/// Action to trigger when a schedule is due.
pub type ScheduleAction = Arc<dyn Fn() + Send + Sync + 'static>;

/// Registered scheduled item.
#[derive(Clone)]
pub struct ScheduledItem {
    pub name: String,
    pub schedule: Schedule,
    pub next_run: Option<DateTime<Utc>>,
    pub is_running: bool,
    pub action: ScheduleAction,
}

impl std::fmt::Debug for ScheduledItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScheduledItem")
            .field("name", &self.name)
            .field("schedule", &self.schedule)
            .field("next_run", &self.next_run)
            .field("is_running", &self.is_running)
            .finish()
    }
}

/// In-process scheduler managing periodic and cron-based jobs.
#[derive(Debug, Clone, Default)]
pub struct SchedulerService {
    items: Arc<RwLock<HashMap<String, ScheduledItem>>>,
}

impl SchedulerService {
    pub fn new() -> Self {
        Self {
            items: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Registers or updates a scheduled item.
    pub async fn register(
        &self,
        name: impl Into<String>,
        schedule: Schedule,
        action: ScheduleAction,
    ) {
        let name_str = name.into();
        let now = Utc::now();
        let (_, first_next) = due(now, None, &schedule);

        let item = ScheduledItem {
            name: name_str.clone(),
            schedule,
            next_run: first_next,
            is_running: false,
            action,
        };

        let mut map = self.items.write().await;
        map.insert(name_str, item);
    }

    /// Evaluates all registered items at `now` and executes due actions according to overlap policy.
    /// Returns the list of item names that were triggered.
    pub async fn tick(&self, now: DateTime<Utc>) -> Vec<String> {
        let mut triggered = Vec::new();
        let mut actions_to_run = Vec::new();

        {
            let mut map = self.items.write().await;
            for (name, item) in map.iter_mut() {
                let (should_fire, next_scheduled) = due(now, item.next_run, &item.schedule);
                item.next_run = next_scheduled;

                if !should_fire {
                    continue;
                }

                // Check overlap policy
                match item.schedule.overlap {
                    Overlap::Skip => {
                        if item.is_running {
                            tracing::debug!("Scheduled item {} is already running; skipping", name);
                            continue;
                        }
                    }
                    Overlap::Queue | Overlap::Parallel => {
                        // Allow running
                    }
                }

                item.is_running = true;
                triggered.push(name.clone());
                actions_to_run.push((name.clone(), item.action.clone()));
            }
        }

        // Execute actions outside write lock
        for (name, action) in actions_to_run {
            let items_ref = self.items.clone();
            tokio::spawn(async move {
                (action)();
                let mut map = items_ref.write().await;
                if let Some(item) = map.get_mut(&name) {
                    item.is_running = false;
                }
            });
        }

        triggered
    }
}
