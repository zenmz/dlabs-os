//! Model answers for peers (an isolated model session per asker), thread materials on the opener's node, and the
//! calendar availability that feeds presence: the contracts packages and the agent runtime bind.

use crate::AgentMesh;
use crate::registry::{AgentCall, HandlerError, HandlerOutput};
use crate::threads::AgentThread;
use async_trait::async_trait;
use futures_util::future::BoxFuture;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::sync::Arc;

/// Why an isolated answer did not come back.
#[derive(Debug, Clone, PartialEq)]
pub enum AnswerError {
    /// The model daemon cannot answer now; the request waits and is retried.
    Unavailable,
    /// A final failure (refused by the budget when `reason` is set).
    Failed { reason: Option<crate::RefusalReason>, cost: f64 },
}

/// Answers one peer question in an isolated session (`IsolatedAnswerer`): `{text, sources?, tools?, cost?}`.
#[async_trait]
pub trait IsolatedAnswerer: Send + Sync {
    async fn answer(&self, session_key: &str, question: &str, context: &Value) -> Result<Map<String, Value>, AnswerError>;
}

/// The owner's current calendar block (`AvailabilitySource`): `{state: busy|focus, until}` or `None`.
#[async_trait]
pub trait AvailabilitySource: Send + Sync {
    async fn current_block(&self) -> Result<Option<Value>, String>;
}

/// Answers `thread.ask` for a thread this node opened from its materials: `{text, ...}`.
pub type MaterialsResolver = Arc<dyn Fn(AgentThread, String) -> BoxFuture<'static, Result<Map<String, Value>, HandlerError>> + Send + Sync>;

/// One model session per (sender, project, thread) or (sender, project, capability).
#[must_use]
pub fn session_key(call: &AgentCall, per_capability: bool) -> String {
    let scope = match &call.caller.thread_id {
        Some(thread) if per_capability => format!("thread:{thread}|cap:{}", call.capability),
        Some(thread) => format!("thread:{thread}"),
        None => format!("cap:{}", call.capability),
    };
    let encoded = json!([call.caller.peer.clone().unwrap_or_default(), call.caller.project.as_ref().map(crate::ProjectRef::key), scope]).to_string();
    let hash = hex::encode(Sha256::digest(encoded.as_bytes()));
    format!("agent:{}", &hash[..32])
}

impl AgentMesh {
    pub fn set_answerer(&self, answerer: Arc<dyn IsolatedAnswerer>) {
        if let Ok(mut slot) = self.answerer.write() {
            *slot = Some(answerer);
        }
    }

    #[must_use]
    pub fn has_answerer(&self) -> bool {
        self.answerer.read().is_ok_and(|a| a.is_some())
    }

    pub fn set_availability(&self, source: Arc<dyn AvailabilitySource>) {
        if let Ok(mut slot) = self.availability.write() {
            *slot = Some(source);
        }
    }

    /// `materials_ref` prefixes (`{prefix}:{id}`) whose `thread.ask` this node answers; `model` checks the budget first.
    pub fn register_materials(&self, prefix: &str, resolver: MaterialsResolver, model: bool) {
        if let Ok(mut map) = self.materials.write() {
            map.insert(prefix.to_string(), (resolver, model));
        }
    }

    pub(crate) fn materials_for(&self, materials_ref: Option<&str>) -> Option<(MaterialsResolver, bool)> {
        let (prefix, _) = materials_ref?.split_once(':')?;
        self.materials.read().ok()?.get(prefix).cloned()
    }

    /// `ModelAnswers::answer`: a peer's question answered in its isolated session, limited to `scope`.
    ///
    /// # Errors
    /// `AnswererUnavailable` without an answerer or a peer caller (the request waits); `AnswerFailed` for a final failure.
    pub async fn model_answer(&self, call: &AgentCall, scope: &str) -> Result<HandlerOutput, HandlerError> {
        let answerer = self.answerer.read().ok().and_then(|a| a.clone());
        let (Some(answerer), Some(_), Some(_)) = (answerer, &call.caller.peer, &call.caller.project) else {
            return Err(HandlerError::AnswererUnavailable);
        };
        let key = session_key(call, false);
        let context = json!({ "scope": scope, "capability": call.capability });
        match answerer.answer(&key, call.question.as_deref().unwrap_or_default(), &context).await {
            Ok(fields) => Ok(HandlerOutput::Fields(fields)),
            Err(AnswerError::Unavailable) => Err(HandlerError::AnswererUnavailable),
            Err(AnswerError::Failed { reason, cost }) => Err(HandlerError::AnswerFailed { reason, cost }),
        }
    }

    /// The calendar's current busy/focus block from the bound availability source; a failing source counts as none.
    pub async fn calendar_block(&self) -> Value {
        let source = self.availability.read().ok().and_then(|s| s.clone());
        let Some(source) = source else { return Value::Null };
        match source.current_block().await {
            Ok(Some(block)) if matches!(block["state"].as_str(), Some("busy" | "focus")) => {
                json!({ "state": block["state"], "until": block["until"].as_str() })
            }
            Ok(_) => Value::Null,
            Err(error) => {
                tracing::warn!(%error, "agent mesh: availability source failed");
                Value::Null
            }
        }
    }
}
