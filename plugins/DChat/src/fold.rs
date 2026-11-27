//! Folds incoming 1:1 `dchat` mailbox messages into the CRDT doc under the gossip key `msg:{author}:{ts}`,
//! so they persist with no browser tab open (upstream `MailboxMessageFoldListener`).

use serde_json::{Value, json};

use crate::env::Env;

fn non_empty(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Never fails: a bad frame or an unreachable sender must not take the inbound listener down.
pub fn handle(env: &dyn Env, frame: &Value) {
    if frame.get("type").and_then(Value::as_str) != Some("mailbox")
        || frame.get("app").and_then(Value::as_str) != Some("dchat")
        || frame.get("msg_type").and_then(Value::as_str) != Some("msg")
    {
        return;
    }
    let p: Value = match frame.get("payload") {
        Some(Value::String(s)) => serde_json::from_str(s).unwrap_or(Value::Null),
        Some(v @ Value::Object(_)) => v.clone(),
        _ => return,
    };
    let (Some(topic), Some(author)) = (non_empty(p.get("topic")), non_empty(p.get("author"))) else { return };
    let Some(ts) = non_empty(p.get("ts")) else { return };
    // The host verified `sender`; a different `author` would forge someone else's message key.
    if let Some(sender) = frame.get("sender").and_then(Value::as_str)
        && sender != author
    {
        return;
    }

    let value = match p.get("file") {
        Some(file) if !file.is_null() => json!({ "file": file, "origin": "human" }),
        _ => json!({
            "text": p.get("text").cloned().filter(|v| !v.is_null()).unwrap_or(json!("")),
            "replyTo": p.get("replyTo").cloned().unwrap_or(Value::Null),
            "origin": "human",
        }),
    };
    let folded = env
        .doc_set_key_peer(&topic, &author)
        .and_then(|_| env.doc_put(&topic, &format!("msg:{author}:{ts}"), &value.to_string()));
    if let Err(e) = folded {
        env.log_warning("failed to fold mailbox message into doc", &json!({ "id": frame.get("id"), "error": e }));
    }

    pull_file_bytes(env, &p, &author);
    crate::notify::message(env, &topic, &author, &ts, &p);
}

/// Best-effort and outside the fold: file bytes are pulled separately from the sender.
pub fn pull_file_bytes(env: &dyn Env, p: &Value, author: &str) {
    let Some(blob) = p.pointer("/file/id").and_then(Value::as_str).filter(|s| !s.is_empty()) else { return };
    if env.blob_has(blob) {
        return;
    }
    if let Err(e) = env.blob_pull(author, blob) {
        env.log_warning("file bytes not pullable yet, retry when the sender is online", &json!({ "blob": blob, "peer": author, "error": e }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testenv::MockEnv;

    const BLOB: &str = "aa11bb22cc33dd44ee55ff66aa77bb88cc99dd00ee11ff22aa33bb44cc55dd66";

    fn frame(payload: Value) -> Value {
        json!({ "type": "mailbox", "app": "dchat", "msg_type": "msg", "id": "peer-a:1700000000", "payload": payload.to_string() })
    }

    fn file_payload() -> Value {
        json!({
            "topic": "ab".repeat(32), "author": "peer-a", "ts": 1700000000,
            "file": { "name": "foto.jpg", "size": 1234, "id": BLOB, "media": "image" },
        })
    }

    #[test]
    fn file_bytes_are_pulled_from_sender_when_not_local() {
        let m = MockEnv::new();
        handle(&m, &frame(file_payload()));
        assert_eq!(m.doc_keys.borrow().len(), 1);
        assert_eq!(*m.pulls.borrow(), vec![("peer-a".to_string(), BLOB.to_string())]);
        let puts = m.puts.borrow();
        assert_eq!(puts[0].1, "msg:peer-a:1700000000");
        assert_eq!(puts[0].2["file"]["id"], BLOB);
        assert_eq!(puts[0].2["origin"], "human");
    }

    #[test]
    fn bytes_already_local_are_not_pulled_again() {
        let m = MockEnv::new();
        m.blobs.borrow_mut().insert(BLOB.into(), vec![1]);
        handle(&m, &frame(file_payload()));
        assert_eq!(m.puts.borrow().len(), 1);
        assert!(m.pulls.borrow().is_empty());
    }

    #[test]
    fn plain_text_message_does_not_touch_blobs() {
        let m = MockEnv::new();
        handle(&m, &frame(json!({ "topic": "ab".repeat(32), "author": "peer-a", "ts": 1700000000, "text": "halo" })));
        assert_eq!(m.puts.borrow()[0].2, json!({ "text": "halo", "replyTo": null, "origin": "human" }));
        assert!(m.pulls.borrow().is_empty());
    }

    #[test]
    fn unreachable_sender_does_not_fail_message_receipt() {
        let m = MockEnv::new();
        m.pull_fails.set(true);
        handle(&m, &frame(file_payload()));
        assert_eq!(m.puts.borrow().len(), 1);
        assert_eq!(m.pulls.borrow().len(), 1);
    }

    #[test]
    fn non_msg_frames_and_forged_authors_are_ignored() {
        let m = MockEnv::new();
        let mut f = frame(file_payload());
        f["msg_type"] = json!("install-request");
        handle(&m, &f);
        let mut f = frame(file_payload());
        f["sender"] = json!("peer-b");
        handle(&m, &f);
        assert!(m.puts.borrow().is_empty());
        assert!(m.doc_keys.borrow().is_empty());
    }
}
