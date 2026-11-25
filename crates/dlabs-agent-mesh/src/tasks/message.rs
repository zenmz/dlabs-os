use crate::project_ref::ProjectRef;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskKind {
    Code,
    Spec,
    General,
}

impl TaskKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Code => "code",
            Self::Spec => "spec",
            Self::General => "general",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s {
            "code" => Self::Code,
            "spec" => Self::Spec,
            _ => Self::General,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Todo,
    InProgress,
    Review,
    Blocked,
    Done,
    Cancelled,
}

impl TaskStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Todo => "todo",
            Self::InProgress => "in_progress",
            Self::Review => "review",
            Self::Blocked => "blocked",
            Self::Done => "done",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s {
            "in_progress" => Self::InProgress,
            "review" => Self::Review,
            "blocked" => Self::Blocked,
            "done" => Self::Done,
            "cancelled" => Self::Cancelled,
            _ => Self::Todo,
        }
    }
}

/// Task assignment payload matching `task.assign` message shape.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskAssignPayload {
    pub task_ref: String,
    pub kind: TaskKind,
    pub title: String,
    pub description: Option<String>,
    pub due: Option<i64>,
    pub project_ref: ProjectRef,
    pub repo_hint: Option<String>,
    pub assigned_by: String,
    pub assigned_by_name: Option<String>,
}
