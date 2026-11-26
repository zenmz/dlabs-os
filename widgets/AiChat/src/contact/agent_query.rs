//! A contact's legacy `dagent/query` (`HandleAgentQuery`): gated by the agent mesh, answered in that contact's own
//! isolated session, and replied to the sender the node verified, never to the spoofable payload `from`.

use super::replier::known_contact;
use crate::host::host;
use crate::service::{self, TurnFailure};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub const APP: &str = "dagent";
pub const QUERY_JOB: &str = "agent-query";
pub const GENERIC_ERROR: &str = "The assistant cannot answer right now.";
pub const REFUSED: &str = "The assistant answers only members of a shared project.";

/// One isolated session per contact.
pub fn session_id_for(sender: &str) -> String {
    format!("p2p-contact:{}", &hex::encode(Sha256::digest(sender.as_bytes()))[..24])
}

/// `p2p.inbound` for `dagent/query`: drops forged or unknown senders, answers a gate refusal at once, and queues the
/// model answer as a job so a turn never holds the mailbox.
pub fn handle_inbound(frame: &Value) -> Result<(), String> {
    if frame["type"] != "mailbox" || frame["app"] != APP || frame["msg_type"] != "query" {
        return Ok(());
    }
    let data: Value = frame["payload"].as_str().and_then(|p| serde_json::from_str(p).ok()).unwrap_or(Value::Null);
    let (id, sender) = (frame["id"].as_str().unwrap_or_default(), frame["sender"].as_str().unwrap_or_default());
    let question = data["question"].as_str().unwrap_or_default();
    if !data.is_object() || id.is_empty() || sender.is_empty() || question.is_empty() {
        return Ok(());
    }
    if data.get("from").is_some_and(|from| from.as_str() != Some(sender)) || !known_contact(sender) {
        return Ok(());
    }
    if let Some(mesh) = host().agent_mesh()
        && mesh.legacy_gate(sender, id).is_some()
    {
        reply(sender, id, REFUSED);
        return Ok(());
    }
    host().enqueue(QUERY_JOB, &json!({ "sender": sender, "id": id, "question": question }).to_string(), None).map(|_| ())
}

/// `agent-query` job: answers once and always replies; a failure the contact may not see becomes the generic message.
pub fn run_job(payload_json: &str) -> Result<String, String> {
    let payload: Value = serde_json::from_str(payload_json).map_err(|e| e.to_string())?;
    let field = |k: &str| payload[k].as_str().unwrap_or_default();
    let (sender, id) = (field("sender"), field("id"));
    if sender.is_empty() || id.is_empty() {
        return Err("agent-query needs a sender and an id".into());
    }
    let answer = match service::answer_contact(&session_id_for(sender), field("question")) {
        Ok(answer) => answer,
        Err(TurnFailure::Refused(message)) => message,
        Err(TurnFailure::Validation(error)) => {
            host().log_warning(&format!("ai-chat: contact question unanswered: {error}"));
            GENERIC_ERROR.to_string()
        }
    };
    reply(sender, id, &answer);
    Ok("answered".into())
}

// the asker may be offline or have stopped waiting: best effort, no retry
fn reply(sender: &str, id: &str, answer: &str) {
    let Some(mesh) = host().agent_mesh() else { return };
    if let Err(e) = mesh.legacy_reply(sender, id, answer) {
        host().log_warning(&format!("ai-chat: contact answer not sent: {e}"));
    }
}
