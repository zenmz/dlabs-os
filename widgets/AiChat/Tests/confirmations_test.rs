#![allow(clippy::unwrap_used)]

//! Owner confirmations of agent-mesh proposals: approval sends exactly the stored request through the core mesh SDK.

use ai_chat::confirmations::ConfirmationsStore;
use ai_chat::contact::progress::AgentMesh;
use ai_chat::host::{Host, HttpReply, set_host};
use chrono::{DateTime, TimeZone, Utc};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

const PEER: &str = "b4000000000000000000000000000000000000000000000000000000000000b4";

struct Fake {
    db: rusqlite::Connection,
    now: Cell<DateTime<Utc>>,
    calls: RefCell<Vec<(String, Value)>>,
    member: Cell<bool>,
}

impl Host for Fake {
    fn db_query(&self, sql: &str, params: &[&str]) -> Result<Vec<Value>, String> {
        let mut stmt = self.db.prepare(sql).map_err(|e| e.to_string())?;
        let rows = stmt.query_map(rusqlite::params_from_iter(params.iter()), |r| r.get::<_, String>(0)).map_err(|e| e.to_string())?;
        rows.map(|r| r.map_err(|e| e.to_string()).and_then(|s| serde_json::from_str(&s).map_err(|e| e.to_string()))).collect()
    }
    fn db_execute(&self, sql: &str, params: &[&str]) -> Result<u64, String> {
        self.db.execute(sql, rusqlite::params_from_iter(params.iter())).map(|n| n as u64).map_err(|e| e.to_string())
    }
    fn kv_get(&self, _key: &str) -> Option<String> {
        None
    }
    fn kv_set(&self, _key: &str, _value: &str, _ttl: Option<u64>) -> Result<(), String> {
        Ok(())
    }
    fn kv_delete(&self, _key: &str) -> Result<(), String> {
        Ok(())
    }
    fn setting(&self, _key: &str) -> Option<String> {
        None
    }
    fn file_read(&self, _scope: &str, _path: &str) -> Option<Vec<u8>> {
        None
    }
    fn file_write(&self, _scope: &str, _path: &str, _content: &[u8]) -> Result<(), String> {
        Ok(())
    }
    fn file_delete(&self, _scope: &str, _path: &str) -> Result<(), String> {
        Ok(())
    }
    fn file_list(&self, _scope: &str, _path: &str) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }
    fn http(&self, _method: &str, url: &str, _headers: &[(&str, &str)], body: Option<&[u8]>) -> Result<HttpReply, String> {
        let path = url.split("/api/sdk/v1/agent-mesh/").nth(1).unwrap_or_default().to_string();
        let body: Value = body.and_then(|b| serde_json::from_slice(b).ok()).unwrap_or(Value::Null);
        self.calls.borrow_mut().push((path.clone(), body));
        let reply = match path.as_str() {
            "member" => json!({ "member": self.member.get() }),
            "invoke" => json!({ "status": "unavailable", "corr_id": null, "result": null, "reason": null }),
            _ => json!({ "status": "pending", "corr_id": "corr-sent-1", "reason": null, "result": null }),
        };
        Ok(HttpReply { status: 200, body: reply.to_string().into_bytes() })
    }
    fn package_call(&self, _t: &str, _p: &str, _m: &str, _i: &str) -> Result<String, String> {
        Err("none".into())
    }
    fn translate(&self, key: &str, _locale: Option<&str>) -> String {
        key.into()
    }
    fn now(&self) -> DateTime<Utc> {
        self.now.get()
    }
    fn log_error(&self, _message: &str) {}
    fn log_warning(&self, _message: &str) {}
    fn p2p_identity(&self) -> String {
        "a".repeat(64)
    }
    fn p2p_doc_entries(&self, _topic: &str) -> Result<BTreeMap<String, String>, String> {
        Ok(BTreeMap::new())
    }
    fn p2p_doc_put(&self, _topic: &str, _key: &str, _value: &str) -> Result<(), String> {
        Ok(())
    }
    fn p2p_doc_set_key(&self, _topic: &str, _peer: &str) -> Result<(), String> {
        Ok(())
    }
    fn p2p_contacts(&self) -> Result<Vec<Value>, String> {
        Ok(Vec::new())
    }
    fn enqueue(&self, _job: &str, _payload: &str, _delay: Option<u64>) -> Result<String, String> {
        Ok("1".into())
    }
    fn agent_mesh(&self) -> Option<Rc<dyn AgentMesh>> {
        None
    }
}

fn fake() -> Rc<Fake> {
    let db = rusqlite::Connection::open_in_memory().unwrap();
    db.execute_batch(include_str!("../server/migrations/0001_baseline.sql")).unwrap();
    let fake = Rc::new(Fake {
        db,
        now: Cell::new(Utc.with_ymd_and_hms(2026, 11, 26, 9, 0, 0).unwrap()),
        calls: RefCell::default(),
        member: Cell::new(true),
    });
    set_host(fake.clone());
    fake
}

fn project() -> Value {
    json!({ "provider": "dproject", "uid": "u", "creator": "a".repeat(64) })
}

#[test]
fn an_approved_action_is_sent_once_exactly_as_proposed() {
    let f = fake();
    let row = ConfirmationsStore::propose(Some(PEER), "dproject.merge", Some(&project()), &json!({ "branch": "main" }), " ", "action", None, None).unwrap();
    assert_eq!((row["status"].as_str(), row["summary"].as_str(), row["target"].as_str()), (Some("pending"), Some("dproject.merge"), Some("peer")));
    let id = row["id"].as_str().unwrap();
    assert!(f.calls.borrow().is_empty(), "nothing runs before the owner decides");

    let approved = ConfirmationsStore::approve(id).unwrap().unwrap();
    assert_eq!((approved["status"].as_str(), approved["corr_id"].as_str()), (Some("sent"), Some("corr-sent-1")));
    let calls = f.calls.borrow().clone();
    let action = calls.iter().find(|(p, _)| p == "action").unwrap();
    assert_eq!(action.1, json!({ "peer": PEER, "capability": "dproject.merge", "project_ref": project(), "args": { "branch": "main" } }));
    assert!(ConfirmationsStore::approve(id).unwrap().is_none(), "a second approve finds nothing pending");
    assert_eq!(ConfirmationsStore::find(&[id.to_string()], &[]).unwrap()[0]["result"]["status"], "pending");
}

#[test]
fn a_rejected_or_expired_proposal_never_runs_and_a_former_member_is_refused() {
    let f = fake();
    let reject = ConfirmationsStore::propose(Some(PEER), "dproject.merge", Some(&project()), &json!({}), "merge", "action", None, None).unwrap();
    assert_eq!(ConfirmationsStore::reject(reject["id"].as_str().unwrap()).unwrap().unwrap()["status"], "rejected");

    f.member.set(false);
    let gone = ConfirmationsStore::propose(Some(PEER), "dproject.merge", Some(&project()), &json!({}), "merge", "action", None, None).unwrap();
    let refused = ConfirmationsStore::approve(gone["id"].as_str().unwrap()).unwrap().unwrap();
    assert_eq!((refused["status"].as_str(), refused["result"]["reason"].as_str()), (Some("expired"), Some("not_member")));

    let old = ConfirmationsStore::propose(Some(PEER), "dproject.merge", Some(&project()), &json!({}), "merge", "action", None, None).unwrap();
    f.now.set(f.now.get() + chrono::Duration::hours(25));
    assert!(ConfirmationsStore::list_pending().unwrap().is_empty());
    assert!(ConfirmationsStore::approve(old["id"].as_str().unwrap()).unwrap().is_none());
    assert!(!f.calls.borrow().iter().any(|(p, _)| p == "action"));
    assert!(ConfirmationsStore::propose(None, "x.y", None, &json!({ "a": "z".repeat(20000) }), "s", "action", None, None).is_err());
    assert!(ConfirmationsStore::propose(None, "x.y", None, &json!({}), "s", "bogus", None, None).is_err());
}

#[test]
fn a_local_read_waiting_for_the_answerer_stays_pending() {
    let f = fake();
    let row = ConfirmationsStore::propose(None, "dproject.ask", None, &json!({ "q": 1 }), "ask", "read_question", Some("why?"), None).unwrap();
    let after = ConfirmationsStore::approve(row["id"].as_str().unwrap()).unwrap().unwrap();
    assert_eq!((after["status"].as_str(), after["result"]["status"].as_str()), (Some("pending"), Some("unavailable")));
    assert_eq!(f.calls.borrow()[0].1["question"], "why?");
}
