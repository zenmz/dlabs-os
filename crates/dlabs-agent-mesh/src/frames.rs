//! Inbound mailbox frames for the mesh (`p2p:listen` listeners): rosters, cards, requests, threads and tasks.
//! A peer-crafted payload never fails; database errors and an unreadable contact directory do, so the frame is replayed.

use crate::AgentMesh;
use crate::audit::AuditEntry;
use crate::cards::{APP as AGENT_APP, CARD};
use crate::error::MeshResult;
use crate::inbound::{ACTION_REQUEST, ACTION_RESULT, ANSWER, ASK};
use crate::support::truncate;
use crate::threads::{THREAD_CLOSE, THREAD_OPEN};
use crate::{roster, tasks};
use serde_json::Value;

/// Mailbox apps whose un-acked inbox entries the mesh consumes.
pub const APPS: [&str; 3] = [roster::APP, AGENT_APP, tasks::APP];

fn payload(frame: &Value) -> Value {
    frame["payload"].as_str().and_then(|p| serde_json::from_str(p).ok()).unwrap_or(Value::Null)
}

fn message_id(app: &str, frame: &Value) -> Option<String> {
    frame["id"].as_str().filter(|id| !id.is_empty()).map(|id| format!("{app}:{id}"))
}

impl AgentMesh {
    /// Routes one `mailbox` frame (`app`, `msg_type`, `id`, `sender`, `payload` as a JSON string) to its listener.
    ///
    /// # Errors
    /// Failures that must leave the frame un-acked.
    pub async fn handle_frame(&self, frame: &Value) -> MeshResult<()> {
        if frame["type"] != "mailbox" {
            return Ok(());
        }
        let Some(sender) = frame["sender"].as_str().filter(|s| !s.is_empty()) else { return Ok(()) };
        let msg_type = frame["msg_type"].as_str().unwrap_or_default();
        match (frame["app"].as_str().unwrap_or_default(), msg_type) {
            (roster::APP, roster::TYPE) => self.on_roster(sender, frame).await,
            (AGENT_APP, CARD) => self.on_card(sender, frame).await,
            (AGENT_APP, ASK | ACTION_REQUEST) => self.handle_request(frame).await,
            (AGENT_APP, THREAD_OPEN | THREAD_CLOSE) => self.on_thread(sender, msg_type, frame).await,
            (AGENT_APP, ANSWER | ACTION_RESULT) => self.handle_reply(sender, msg_type, frame).await,
            (AGENT_APP, "reply") => {
                self.capture_legacy_reply(frame);
                Ok(())
            }
            (tasks::APP, _) => self.handle_task_frame(frame).await,
            _ => Ok(()),
        }
    }

    async fn on_roster(&self, sender: &str, frame: &Value) -> MeshResult<()> {
        let outcome = self.roster_receive(sender, &payload(frame)).await?;
        if matches!(outcome, "stored" | "stale") || !self.limits.audit_drop(sender) {
            return Ok(());
        }
        self.audit_record(AuditEntry {
            summary: Some(outcome.to_string()),
            message_id: message_id(roster::APP, frame),
            ..AuditEntry::new(&truncate(sender, 64), "roster", "dropped")
        })
        .await?;
        Ok(())
    }

    /// Keeps cards only from peers sharing a project; contacts without one see and send no cards.
    async fn on_card(&self, sender: &str, frame: &Value) -> MeshResult<()> {
        let outcome = if self.shared_projects(sender).await?.is_empty() {
            "not_member"
        } else {
            self.peer_cards_store(sender, &payload(frame)).await?
        };
        if outcome == "stored" {
            return Ok(());
        }
        self.audit_record(AuditEntry {
            reason: (outcome == "not_member").then(|| "not_member".to_string()),
            summary: Some(outcome.to_string()),
            message_id: message_id(AGENT_APP, frame),
            ..AuditEntry::new(&truncate(sender, 64), "card", "dropped")
        })
        .await?;
        Ok(())
    }

    async fn on_thread(&self, sender: &str, msg_type: &str, frame: &Value) -> MeshResult<()> {
        let data = payload(frame);
        let outcome = if msg_type == THREAD_OPEN {
            self.thread_receive_open(sender, &data).await?
        } else {
            self.thread_receive_close(sender, &data).await?
        };
        if matches!(outcome, "stored" | "closed" | "duplicate" | "ignored") || !self.limits.audit_drop(sender) {
            return Ok(());
        }
        self.audit_record(AuditEntry {
            thread_id: data["thread_id"].as_str().map(|t| truncate(t, 64)),
            reason: matches!(outcome, "not_member" | "rate").then(|| outcome.to_string()),
            summary: Some(outcome.to_string()),
            message_id: message_id(AGENT_APP, frame),
            ..AuditEntry::new(&truncate(sender, 64), "thread", if outcome == "rate" { "closed" } else { "dropped" })
        })
        .await?;
        Ok(())
    }
}
