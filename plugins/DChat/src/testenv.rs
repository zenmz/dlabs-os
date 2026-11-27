//! In-memory `Env` for native tests: real SQLite with the package migrations, recorded kernel calls.

use chrono::{DateTime, TimeZone, Utc};
use rusqlite::Connection;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};

use crate::env::{Env, Installed, NodeCapabilities, Row};

pub const ME: &str = "d5fec45e2297112ea7db2a104514463581055c511c9f137a70d801182424b49c";

#[derive(Debug, Clone, PartialEq)]
pub struct Sent {
    pub recipient: String,
    pub app: String,
    pub msg_type: String,
    pub id: String,
    pub payload: Value,
}

pub struct MockEnv {
    conn: Connection,
    pub me: RefCell<Option<String>>,
    pub now: Cell<DateTime<Utc>>,
    seq: Cell<u64>,
    pub sent: RefCell<Vec<Sent>>,
    pub mailbox_fails: Cell<bool>,
    pub blobs: RefCell<HashMap<String, Vec<u8>>>,
    pub peer_blobs: RefCell<HashMap<String, Vec<u8>>>,
    pub pulls: RefCell<Vec<(String, String)>>,
    pub pull_fails: Cell<bool>,
    pub blob_sends: RefCell<Vec<(String, Vec<u8>)>>,
    pub blob_id_override: RefCell<Option<String>>,
    pub pins: RefCell<HashMap<String, bool>>,
    pub doc_keys: RefCell<Vec<(String, String)>>,
    pub key_fails: Cell<bool>,
    pub puts: RefCell<Vec<(String, String, Value)>>,
    pub installed: RefCell<Vec<Installed>>,
    pub exports: RefCell<HashMap<(String, String), Vec<u8>>>,
    pub imports: RefCell<Vec<(String, Vec<u8>)>>,
    pub caps: RefCell<NodeCapabilities>,
    pub files: RefCell<HashMap<String, Vec<u8>>>,
    pub jobs: RefCell<Vec<(String, Value)>>,
    pub enqueued_unique: RefCell<HashSet<(String, String)>>,
    pub warnings: RefCell<Vec<String>>,
    pub notifications: RefCell<Vec<Value>>,
    pub ringtone_stops: Cell<u32>,
    pub locale: RefCell<String>,
}

impl MockEnv {
    pub fn new() -> Self {
        let conn = Connection::open_in_memory().expect("sqlite");
        conn.execute_batch(include_str!("../server/migrations/0001_baseline.sql")).expect("migrate");
        MockEnv {
            conn,
            me: RefCell::new(Some(ME.to_string())),
            now: Cell::new(Utc.with_ymd_and_hms(2026, 11, 26, 10, 0, 0).unwrap()),
            seq: Cell::new(0),
            sent: RefCell::default(),
            mailbox_fails: Cell::new(false),
            blobs: RefCell::default(),
            peer_blobs: RefCell::default(),
            pulls: RefCell::default(),
            pull_fails: Cell::new(false),
            blob_sends: RefCell::default(),
            blob_id_override: RefCell::default(),
            pins: RefCell::default(),
            doc_keys: RefCell::default(),
            key_fails: Cell::new(false),
            puts: RefCell::default(),
            installed: RefCell::default(),
            exports: RefCell::default(),
            imports: RefCell::default(),
            caps: RefCell::new(NodeCapabilities {
                kernel_version: "1.9.0".into(),
                frontend_build: true,
                daemon_runner: true,
                os: "Linux".into(),
            }),
            files: RefCell::default(),
            jobs: RefCell::default(),
            enqueued_unique: RefCell::default(),
            warnings: RefCell::default(),
            notifications: RefCell::default(),
            ringtone_stops: Cell::new(0),
            locale: RefCell::new("en".into()),
        }
    }

    pub fn sent_types(&self) -> Vec<String> {
        self.sent.borrow().iter().map(|s| s.msg_type.clone()).collect()
    }

    fn next(&self) -> u64 {
        self.seq.set(self.seq.get() + 1);
        self.seq.get()
    }
}

pub fn sha(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

impl Env for MockEnv {
    fn query(&self, sql: &str, params: &[&str]) -> Result<Vec<Row>, String> {
        let mut stmt = self.conn.prepare(sql).map_err(|e| e.to_string())?;
        let names: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
        let rows = stmt
            .query_map(rusqlite::params_from_iter(params.iter()), |r| {
                let mut row = Row::new();
                for (i, n) in names.iter().enumerate() {
                    let v = match r.get_ref(i)? {
                        rusqlite::types::ValueRef::Null => String::new(),
                        rusqlite::types::ValueRef::Integer(x) => x.to_string(),
                        rusqlite::types::ValueRef::Real(x) => x.to_string(),
                        rusqlite::types::ValueRef::Text(t) | rusqlite::types::ValueRef::Blob(t) => String::from_utf8_lossy(t).into_owned(),
                    };
                    row.insert(n.clone(), v);
                }
                Ok(row)
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    fn execute(&self, sql: &str, params: &[&str]) -> Result<u64, String> {
        self.conn
            .execute(sql, rusqlite::params_from_iter(params.iter()))
            .map(|n| n as u64)
            .map_err(|e| e.to_string())
    }

    fn now(&self) -> DateTime<Utc> {
        self.now.get()
    }

    fn random_hex(&self, bytes: usize) -> String {
        format!("{:0width$x}", self.next(), width = bytes * 2)
    }

    fn ulid(&self) -> String {
        format!("01JOB{:021}", self.next())
    }

    fn endpoint_id(&self) -> Result<String, String> {
        self.me.borrow().clone().ok_or_else(|| "down".to_string())
    }

    fn mailbox_send(&self, recipient: &str, app: &str, msg_type: &str, id: &str, payload: &Value) -> Result<(), String> {
        if self.mailbox_fails.get() {
            return Err("peer unreachable".into());
        }
        self.sent.borrow_mut().push(Sent {
            recipient: recipient.into(),
            app: app.into(),
            msg_type: msg_type.into(),
            id: id.into(),
            payload: payload.clone(),
        });
        Ok(())
    }

    fn blob_has(&self, hash: &str) -> bool {
        self.blobs.borrow().contains_key(hash)
    }

    fn blob_pull(&self, peer: &str, hash: &str) -> Result<(), String> {
        self.pulls.borrow_mut().push((peer.into(), hash.into()));
        if self.pull_fails.get() {
            return Err("peer unreachable".into());
        }
        if let Some(bytes) = self.peer_blobs.borrow().get(hash) {
            self.blobs.borrow_mut().insert(hash.into(), bytes.clone());
        }
        Ok(())
    }

    fn blob_read(&self, hash: &str) -> Result<Vec<u8>, String> {
        self.blobs.borrow().get(hash).cloned().ok_or_else(|| "missing".into())
    }

    fn blob_send(&self, peer: &str, bytes: &[u8], _mime: &str) -> Result<String, String> {
        self.blob_sends.borrow_mut().push((peer.into(), bytes.to_vec()));
        Ok(self.blob_id_override.borrow().clone().unwrap_or_else(|| sha(bytes)))
    }

    fn blob_pin(&self, hash: &str, pinned: bool) -> Result<(), String> {
        self.pins.borrow_mut().insert(hash.into(), pinned);
        Ok(())
    }

    fn doc_set_key_peer(&self, topic: &str, peer: &str) -> Result<(), String> {
        if self.key_fails.get() {
            return Err("daemon down".into());
        }
        self.doc_keys.borrow_mut().push((topic.into(), format!("peer:{peer}")));
        Ok(())
    }

    fn doc_set_key_hex(&self, topic: &str, key_hex: &str) -> Result<(), String> {
        if self.key_fails.get() {
            return Err("daemon down".into());
        }
        self.doc_keys.borrow_mut().push((topic.into(), key_hex.into()));
        Ok(())
    }

    fn doc_put(&self, topic: &str, key: &str, value: &str) -> Result<(), String> {
        let v = serde_json::from_str(value).map_err(|e| e.to_string())?;
        self.puts.borrow_mut().push((topic.into(), key.into(), v));
        Ok(())
    }

    fn installed_packages(&self) -> Result<Vec<Installed>, String> {
        Ok(self.installed.borrow().clone())
    }

    fn export_package(&self, kind: &str, slug: &str) -> Result<Vec<u8>, String> {
        self.exports.borrow().get(&(kind.to_string(), slug.to_string())).cloned().ok_or_else(|| "not found".into())
    }

    fn import_package(&self, kind: &str, archive: &[u8]) -> Result<Value, String> {
        self.imports.borrow_mut().push((kind.into(), archive.to_vec()));
        Ok(serde_json::json!({ "slug": "x", "version": "9.9.9" }))
    }

    fn capabilities(&self) -> Result<NodeCapabilities, String> {
        Ok(self.caps.borrow().clone())
    }

    fn file_write(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
        self.files.borrow_mut().insert(path.into(), bytes.to_vec());
        Ok(())
    }

    fn file_read(&self, path: &str) -> Result<Vec<u8>, String> {
        self.files.borrow().get(path).cloned().ok_or_else(|| "missing".into())
    }

    fn file_delete(&self, path: &str) {
        self.files.borrow_mut().remove(path);
    }

    fn encrypt(&self, plain: &str) -> Result<String, String> {
        Ok(format!("enc:{}", hex::encode(plain)))
    }

    fn decrypt(&self, cipher: &str) -> Result<String, String> {
        let h = cipher.strip_prefix("enc:").ok_or("MAC is invalid")?;
        String::from_utf8(hex::decode(h).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
    }

    fn enqueue(&self, job: &str, payload: &Value) -> Result<(), String> {
        self.jobs.borrow_mut().push((job.into(), payload.clone()));
        Ok(())
    }

    fn enqueue_unique(&self, job: &str, unique_key: &str, payload: &Value) -> Result<(), String> {
        if !self.enqueued_unique.borrow_mut().insert((job.into(), unique_key.to_string())) {
            return Ok(());
        }
        self.enqueue(job, payload)
    }

    fn log_warning(&self, message: &str, _context: &Value) {
        self.warnings.borrow_mut().push(message.into());
    }

    fn notify_send(&self, payload: &Value) -> Result<String, String> {
        self.notifications.borrow_mut().push(payload.clone());
        Ok(self.ulid())
    }

    fn stop_ringtone(&self) {
        self.ringtone_stops.set(self.ringtone_stops.get() + 1);
    }

    fn locale(&self) -> String {
        self.locale.borrow().clone()
    }
}
