use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleSourceInfo {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleItem {
    pub ref_id: String,
    pub title: String,
    pub all_day: bool,
    pub starts_at: String,
    pub ends_at: Option<String>,
    pub status: Option<String>,
    pub open_intent: Option<Value>,
}
