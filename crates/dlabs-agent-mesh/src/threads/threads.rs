use super::thread::{AgentThread, ThreadState, ThreadTurn};
use crate::error::AgentMeshError;
use crate::project_ref::ProjectRef;
use std::collections::HashMap;
use std::sync::RwLock;

pub const DEFAULT_MAX_TURNS: u32 = 100;
pub const DEFAULT_MAX_WALL_S: u64 = 86400; // 24 hours

/// Discussion threads manager matching `App\AgentMesh\Threads\AgentThreads`.
#[derive(Debug, Default)]
pub struct AgentThreads {
    threads: RwLock<HashMap<i64, AgentThread>>,
    turns: RwLock<HashMap<i64, Vec<ThreadTurn>>>,
    next_id: RwLock<i64>,
}

impl AgentThreads {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn open(
        &self,
        thread_id: impl Into<String>,
        opener: impl Into<String>,
        role: &str,
        project_ref: ProjectRef,
        participants: Vec<String>,
        topic: impl Into<String>,
        max_turns: Option<u32>,
        max_wall_s: Option<u64>,
        now: i64,
    ) -> Result<AgentThread, AgentMeshError> {
        let mut id_lock = self
            .next_id
            .write()
            .map_err(|_| AgentMeshError::Internal("Lock poisoned".to_string()))?;
        *id_lock += 1;
        let id = *id_lock;

        let thread = AgentThread {
            id,
            thread_id: thread_id.into(),
            opener: opener.into(),
            role: role.to_string(),
            project_ref,
            participants,
            topic: topic.into(),
            max_turns: max_turns.unwrap_or(DEFAULT_MAX_TURNS).min(100),
            max_wall_s: max_wall_s.unwrap_or(DEFAULT_MAX_WALL_S).min(86400),
            state: ThreadState::Live.as_str().to_string(),
            pending_actions: 0,
            close_reason: None,
            created_at: now,
            updated_at: now,
        };

        if let Ok(mut map) = self.threads.write() {
            map.insert(id, thread.clone());
        }

        Ok(thread)
    }

    pub fn get(&self, id: i64) -> Option<AgentThread> {
        self.threads.read().ok()?.get(&id).cloned()
    }

    pub fn find_by_thread_id(&self, thread_id: &str) -> Option<AgentThread> {
        self.threads
            .read()
            .ok()?
            .values()
            .find(|t| t.thread_id == thread_id)
            .cloned()
    }

    pub fn turns(&self, id: i64) -> Vec<ThreadTurn> {
        self.turns
            .read()
            .ok()
            .and_then(|m| m.get(&id).cloned())
            .unwrap_or_default()
    }

    pub fn record_turn(
        &self,
        thread_id_val: i64,
        turn_num: u32,
        sender: &str,
        capability: &str,
        question: &str,
        answer: Option<&str>,
        now: i64,
    ) -> Result<ThreadTurn, AgentMeshError> {
        let mut map = self
            .threads
            .write()
            .map_err(|_| AgentMeshError::Internal("Lock poisoned".to_string()))?;

        let thread = map
            .get_mut(&thread_id_val)
            .ok_or_else(|| AgentMeshError::NotFound("Thread not found".to_string()))?;

        if thread.state == ThreadState::Closed.as_str() {
            return Err(AgentMeshError::Conflict("Thread is closed".to_string()));
        }

        thread.updated_at = now;

        let mut turns_map = self
            .turns
            .write()
            .map_err(|_| AgentMeshError::Internal("Lock poisoned".to_string()))?;
        let turn_list = turns_map.entry(thread_id_val).or_default();

        let turn_record = ThreadTurn {
            id: (turn_list.len() + 1) as i64,
            agent_thread_id: thread_id_val,
            turn: turn_num,
            sender: sender.to_string(),
            capability: capability.to_string(),
            question: question.to_string(),
            answer: answer.map(|a| a.to_string()),
            created_at: now,
        };

        turn_list.push(turn_record.clone());

        // Check if turns exceeded max_turns
        if turn_num >= thread.max_turns {
            thread.state = ThreadState::Closed.as_str().to_string();
            thread.close_reason = Some("max_turns".to_string());
        }

        Ok(turn_record)
    }

    pub fn inc_pending_actions(&self, id: i64) {
        if let Ok(mut map) = self.threads.write()
            && let Some(t) = map.get_mut(&id)
        {
            t.pending_actions += 1;
            t.state = ThreadState::Waiting.as_str().to_string();
        }
    }

    pub fn dec_pending_actions(&self, id: i64) {
        if let Ok(mut map) = self.threads.write()
            && let Some(t) = map.get_mut(&id)
        {
            if t.pending_actions > 0 {
                t.pending_actions -= 1;
            }
            if t.pending_actions == 0 && t.state == ThreadState::Waiting.as_str() {
                t.state = ThreadState::Live.as_str().to_string();
            }
        }
    }

    pub fn close(&self, id: i64, reason: &str) -> bool {
        if let Ok(mut map) = self.threads.write()
            && let Some(t) = map.get_mut(&id)
            && t.state != ThreadState::Closed.as_str()
        {
            t.state = ThreadState::Closed.as_str().to_string();
            t.close_reason = Some(reason.to_string());
            return true;
        }
        false
    }

    pub fn stop(&self, id: i64) -> bool {
        self.close(id, "stopped")
    }

    pub fn close_expired(&self, now: i64) -> usize {
        let mut closed_count = 0;
        if let Ok(mut map) = self.threads.write() {
            for thread in map.values_mut() {
                if thread.state != ThreadState::Closed.as_str() {
                    let deadline = thread.created_at + thread.max_wall_s as i64;
                    if now >= deadline {
                        thread.state = ThreadState::Closed.as_str().to_string();
                        thread.close_reason = Some("max_wall".to_string());
                        closed_count += 1;
                    }
                }
            }
        }
        closed_count
    }

    pub fn list(&self, state_filter: Option<&str>) -> Vec<AgentThread> {
        let map = match self.threads.read() {
            Ok(m) => m,
            Err(_) => return Vec::new(),
        };

        let mut list: Vec<AgentThread> = map
            .values()
            .filter(|t| {
                if let Some(s) = state_filter {
                    t.state == s
                } else {
                    true
                }
            })
            .cloned()
            .collect();

        list.sort_by_key(|t| std::cmp::Reverse(t.updated_at));
        list
    }
}
