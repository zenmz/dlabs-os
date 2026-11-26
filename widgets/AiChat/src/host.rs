//! Host capabilities behind one trait so services run the same against the wasm host and a native test double.

use serde_json::Value;
use crate::contact::progress::AgentMesh;
use std::collections::BTreeMap;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Debug, Clone)]
pub struct HttpReply {
    pub status: u16,
    pub body: Vec<u8>,
}

impl HttpReply {
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }

    pub fn successful(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub fn failed(&self) -> bool {
        self.status >= 400
    }
}

pub trait Host {
    /// Rows as JSON objects: callers select `json_object(...) AS j` so NULL and numbers keep their type.
    fn db_query(&self, sql: &str, params: &[&str]) -> Result<Vec<Value>, String>;
    fn db_execute(&self, sql: &str, params: &[&str]) -> Result<u64, String>;
    fn kv_get(&self, key: &str) -> Option<String>;
    fn kv_set(&self, key: &str, value: &str, ttl_seconds: Option<u64>) -> Result<(), String>;
    fn kv_delete(&self, key: &str) -> Result<(), String>;
    fn setting(&self, key: &str) -> Option<String>;
    fn file_read(&self, scope: &str, path: &str) -> Option<Vec<u8>>;
    fn file_write(&self, scope: &str, path: &str, content: &[u8]) -> Result<(), String>;
    fn file_delete(&self, scope: &str, path: &str) -> Result<(), String>;
    fn file_list(&self, scope: &str, path: &str) -> Result<Vec<String>, String>;
    fn http(&self, method: &str, url: &str, headers: &[(&str, &str)], body: Option<&[u8]>) -> Result<HttpReply, String>;
    fn package_call(&self, target: &str, point: &str, method: &str, input: &str) -> Result<String, String>;
    fn translate(&self, key: &str, locale: Option<&str>) -> String;
    fn now(&self) -> chrono::DateTime<chrono::Utc>;
    fn log_error(&self, message: &str);
    fn log_warning(&self, message: &str);
    fn p2p_identity(&self) -> String;
    /// Decoded entries of one topic doc.
    fn p2p_doc_entries(&self, topic: &str) -> Result<BTreeMap<String, String>, String>;
    fn p2p_doc_put(&self, topic: &str, key: &str, value: &str) -> Result<(), String>;
    /// Registers the 1:1 ECDH key with `peer` for the topic.
    fn p2p_doc_set_key(&self, topic: &str, peer: &str) -> Result<(), String>;
    /// This node's contact directory, stale contacts excluded.
    fn p2p_contacts(&self) -> Result<Vec<Value>, String>;
    /// A background job of this package, run through `jobs.run-job`.
    fn enqueue(&self, job: &str, payload: &str, delay_seconds: Option<u64>) -> Result<String, String>;
    /// The agent mesh (roster, policy, registry) when the kernel exposes one to this package.
    fn agent_mesh(&self) -> Option<Rc<dyn AgentMesh>>;
}

pub struct SdkHost;

impl Host for SdkHost {
    fn db_query(&self, sql: &str, params: &[&str]) -> Result<Vec<Value>, String> {
        let rows = dlabs_plugin_sdk::capabilities::db::query(sql, params)?;
        rows.iter()
            .map(|r| {
                let raw = r.get("j").unwrap_or("null");
                serde_json::from_str(raw).map_err(|e| e.to_string())
            })
            .collect()
    }

    fn db_execute(&self, sql: &str, params: &[&str]) -> Result<u64, String> {
        dlabs_plugin_sdk::capabilities::db::execute(sql, params)
    }

    fn kv_get(&self, key: &str) -> Option<String> {
        dlabs_plugin_sdk::capabilities::kv::get(key)
    }

    fn kv_set(&self, key: &str, value: &str, ttl_seconds: Option<u64>) -> Result<(), String> {
        dlabs_plugin_sdk::capabilities::kv::set(key, value, ttl_seconds)
    }

    fn kv_delete(&self, key: &str) -> Result<(), String> {
        dlabs_plugin_sdk::capabilities::kv::delete(key)
    }

    fn setting(&self, key: &str) -> Option<String> {
        dlabs_plugin_sdk::capabilities::settings::get(key)
    }

    fn file_read(&self, scope: &str, path: &str) -> Option<Vec<u8>> {
        dlabs_plugin_sdk::capabilities::files::read(scope, path).ok()
    }

    fn file_write(&self, scope: &str, path: &str, content: &[u8]) -> Result<(), String> {
        dlabs_plugin_sdk::capabilities::files::write(scope, path, content)
    }

    fn file_delete(&self, scope: &str, path: &str) -> Result<(), String> {
        dlabs_plugin_sdk::capabilities::files::delete(scope, path)
    }

    fn file_list(&self, scope: &str, path: &str) -> Result<Vec<String>, String> {
        dlabs_plugin_sdk::capabilities::files::list(scope, path)
    }

    fn http(&self, method: &str, url: &str, headers: &[(&str, &str)], body: Option<&[u8]>) -> Result<HttpReply, String> {
        dlabs_plugin_sdk::capabilities::http_client::send(method, url, headers, body)
            .map(|r| HttpReply { status: r.status, body: r.body })
    }

    fn package_call(&self, target: &str, point: &str, method: &str, input: &str) -> Result<String, String> {
        dlabs_plugin_sdk::capabilities::packages::call(target, point, method, input)
    }

    fn translate(&self, key: &str, locale: Option<&str>) -> String {
        dlabs_plugin_sdk::capabilities::i18n::translate(key, None, locale)
    }

    fn now(&self) -> chrono::DateTime<chrono::Utc> {
        chrono::Utc::now()
    }

    fn log_error(&self, message: &str) {
        dlabs_plugin_sdk::capabilities::log::error(message);
    }

    fn log_warning(&self, message: &str) {
        dlabs_plugin_sdk::capabilities::log::warn(message);
    }

    fn p2p_identity(&self) -> String {
        dlabs_plugin_sdk::capabilities::p2p::identity()
    }

    fn p2p_doc_entries(&self, topic: &str) -> Result<BTreeMap<String, String>, String> {
        let raw = dlabs_plugin_sdk::capabilities::p2p::doc::get(topic).ok_or("p2p doc unavailable")?;
        serde_json::from_slice(&raw).map_err(|e| e.to_string())
    }

    fn p2p_doc_put(&self, topic: &str, key: &str, value: &str) -> Result<(), String> {
        dlabs_plugin_sdk::capabilities::p2p::doc::put(topic, key, value)
    }

    fn p2p_doc_set_key(&self, topic: &str, peer: &str) -> Result<(), String> {
        dlabs_plugin_sdk::capabilities::p2p::doc::set_key(topic, Some(peer), None)
    }

    fn p2p_contacts(&self) -> Result<Vec<Value>, String> {
        serde_json::from_str(&dlabs_plugin_sdk::capabilities::p2p::contacts()).map_err(|e| e.to_string())
    }

    fn enqueue(&self, job: &str, payload: &str, delay_seconds: Option<u64>) -> Result<String, String> {
        dlabs_plugin_sdk::capabilities::bus::enqueue(job, payload, delay_seconds)
    }

    fn agent_mesh(&self) -> Option<Rc<dyn AgentMesh>> {
        Some(Rc::new(crate::contact::mesh::CoreMesh))
    }
}

thread_local! {
    static CURRENT: RefCell<Rc<dyn Host>> = RefCell::new(Rc::new(SdkHost));
}

pub fn host() -> Rc<dyn Host> {
    CURRENT.with(|c| c.borrow().clone())
}

/// Swaps the host for this thread (native tests).
pub fn set_host(h: Rc<dyn Host>) {
    CURRENT.with(|c| *c.borrow_mut() = h);
}
