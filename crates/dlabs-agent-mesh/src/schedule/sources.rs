use super::item::{ScheduleItem, ScheduleSourceInfo};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

pub type ScheduleSourceFn =
    Arc<dyn Fn(&str, &str) -> Vec<ScheduleItem> + Send + Sync>;

/// Schedule sources manager matching `App\AgentMesh\Schedule\ScheduleSources`.
#[derive(Default)]
pub struct ScheduleSources {
    sources: RwLock<HashMap<String, (String, ScheduleSourceFn)>>,
}

impl std::fmt::Debug for ScheduleSources {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScheduleSources").finish()
    }
}

impl ScheduleSources {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(
        &self,
        id: impl Into<String>,
        label: impl Into<String>,
        provider: ScheduleSourceFn,
    ) {
        if let Ok(mut map) = self.sources.write() {
            map.insert(id.into(), (label.into(), provider));
        }
    }

    pub fn list(&self) -> Vec<ScheduleSourceInfo> {
        let map = match self.sources.read() {
            Ok(m) => m,
            Err(_) => return Vec::new(),
        };

        map.iter()
            .map(|(id, (label, _))| ScheduleSourceInfo {
                id: id.clone(),
                label: label.clone(),
            })
            .collect()
    }

    pub fn items_from(&self, id: &str, from: &str, to: &str) -> Vec<ScheduleItem> {
        let map = match self.sources.read() {
            Ok(m) => m,
            Err(_) => return Vec::new(),
        };

        if let Some((_, provider)) = map.get(id) {
            provider(from, to)
        } else {
            Vec::new()
        }
    }
}
