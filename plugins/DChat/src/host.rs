//! `Env` backed by the DLabsOS host capabilities.

use chrono::{DateTime, Utc};
use dlabs_plugin_sdk::prelude::*;
use serde_json::Value;

use crate::env::{Env, Installed, NodeCapabilities, Row};
use crate::validate::is_hex64;

/// Files live in the package's private `data` scope.
const SCOPE: &str = "data";

pub struct HostEnv;

fn random_bytes(n: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(n + 16);
    while out.len() < n {
        out.extend_from_slice(uuid::Uuid::new_v4().as_bytes());
    }
    out.truncate(n);
    out
}

/// ULID: 48-bit millisecond timestamp + 80 random bits, Crockford base32 (Laravel `Str::ulid()`).
pub fn ulid_from(ms: u64, random: &[u8]) -> String {
    const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    let mut value: u128 = u128::from(ms & 0xFFFF_FFFF_FFFF) << 80;
    for (i, b) in random.iter().take(10).enumerate() {
        value |= u128::from(*b) << (72 - 8 * i);
    }
    (0..26).rev().map(|i| ALPHABET[((value >> (5 * i)) & 0x1F) as usize] as char).collect()
}

impl Env for HostEnv {
    fn query(&self, sql: &str, params: &[&str]) -> Result<Vec<Row>, String> {
        Ok(db::query(sql, params)?
            .into_iter()
            .map(|r| r.columns.into_iter().zip(r.values).collect())
            .collect())
    }

    fn execute(&self, sql: &str, params: &[&str]) -> Result<u64, String> {
        db::execute(sql, params)
    }

    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }

    fn random_hex(&self, bytes: usize) -> String {
        hex::encode(random_bytes(bytes))
    }

    fn ulid(&self) -> String {
        ulid_from(Utc::now().timestamp_millis().max(0) as u64, &random_bytes(10))
    }

    fn endpoint_id(&self) -> Result<String, String> {
        let id = p2p::identity();
        if is_hex64(&id) { Ok(id) } else { Err("p2p node is not reachable".to_string()) }
    }

    fn mailbox_send(&self, recipient: &str, app: &str, msg_type: &str, id: &str, payload: &Value) -> Result<(), String> {
        p2p::mailbox::send_frame(recipient, app, msg_type, id, &payload.to_string())
    }

    fn blob_has(&self, hash: &str) -> bool {
        p2p::blob::has(hash)
    }

    fn blob_pull(&self, peer: &str, hash: &str) -> Result<(), String> {
        p2p::blob::pull(peer, hash)
    }

    fn blob_read(&self, hash: &str) -> Result<Vec<u8>, String> {
        p2p::blob::get(hash).ok_or_else(|| format!("blob {hash} is not stored locally"))
    }

    fn blob_send(&self, peer: &str, bytes: &[u8], mime: &str) -> Result<String, String> {
        p2p::blob::send(peer, bytes, mime)
    }

    fn blob_pin(&self, hash: &str, pinned: bool) -> Result<(), String> {
        p2p::blob::pin(hash, pinned)
    }

    fn doc_set_key_peer(&self, topic: &str, peer: &str) -> Result<(), String> {
        p2p::doc::set_key(topic, Some(peer), None)
    }

    fn doc_set_key_hex(&self, topic: &str, key_hex: &str) -> Result<(), String> {
        p2p::doc::set_key(topic, None, Some(key_hex))
    }

    fn doc_put(&self, topic: &str, key: &str, value: &str) -> Result<(), String> {
        p2p::doc::put(topic, key, value)
    }

    fn installed_packages(&self) -> Result<Vec<Installed>, String> {
        let list = packages::list_installed()?;
        Ok(list.as_array().map(|a| a.iter().filter_map(Installed::from_value).collect()).unwrap_or_default())
    }

    fn export_package(&self, kind: &str, slug: &str) -> Result<Vec<u8>, String> {
        packages::pack(kind, slug)
    }

    fn import_package(&self, kind: &str, archive: &[u8]) -> Result<Value, String> {
        packages::install(kind, archive)
    }

    fn capabilities(&self) -> Result<NodeCapabilities, String> {
        packages::node_capabilities().map(|v| NodeCapabilities::from_value(&v))
    }

    fn file_write(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
        files::write(SCOPE, path, bytes)
    }

    fn file_read(&self, path: &str) -> Result<Vec<u8>, String> {
        files::read(SCOPE, path)
    }

    fn file_delete(&self, path: &str) {
        let _ = files::delete(SCOPE, path);
    }

    fn encrypt(&self, plain: &str) -> Result<String, String> {
        secrets::encrypt(plain)
    }

    fn decrypt(&self, cipher: &str) -> Result<String, String> {
        secrets::decrypt(cipher)
    }

    fn enqueue(&self, job: &str, payload: &Value) -> Result<(), String> {
        bus::enqueue(job, &payload.to_string(), None).map(|_| ())
    }

    fn enqueue_unique(&self, job: &str, unique_key: &str, payload: &Value) -> Result<(), String> {
        let mut with_key = payload.clone();
        if let Some(obj) = with_key.as_object_mut() {
            obj.insert("_unique_key".into(), Value::String(unique_key.to_string()));
        }
        bus::enqueue(job, &with_key.to_string(), None).map(|_| ())
    }

    fn log_warning(&self, message: &str, context: &Value) {
        log::warn(&format!("dchat: {message} {context}"));
    }

    fn notify_send(&self, payload: &Value) -> Result<String, String> {
        notify::send(&payload.to_string())
    }

    fn stop_ringtone(&self) {
        let _ = notify::stop_ringtone();
    }

    fn locale(&self) -> String {
        settings::get("locale")
            .map(|raw| raw.trim_matches('"').trim().to_ascii_lowercase())
            .filter(|loc| !loc.is_empty())
            .map_or_else(|| "en".to_string(), |loc| if loc.starts_with("id") { "id".into() } else { "en".into() })
    }
}

#[cfg(test)]
mod tests {
    use super::ulid_from;

    #[test]
    fn ulid_is_26_crockford_chars_and_time_sortable() {
        let a = ulid_from(1_700_000_000_000, &[0xff; 10]);
        let b = ulid_from(1_700_000_000_001, &[0x00; 10]);
        assert_eq!(a.len(), 26);
        assert!(a.chars().all(|c| "0123456789ABCDEFGHJKMNPQRSTVWXYZ".contains(c)));
        assert!(a < b);
    }
}
