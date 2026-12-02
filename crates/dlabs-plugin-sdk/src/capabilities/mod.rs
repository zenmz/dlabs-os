use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

// ==========================================
// DB CAPABILITY
// ==========================================
pub mod db {
    use super::*;
    use serde::{Deserialize, Serialize};

    #[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
    pub struct DbRow {
        pub columns: Vec<String>,
        pub values: Vec<String>,
    }

    impl DbRow {
        pub fn get(&self, col: &str) -> Option<&str> {
            let idx = self.columns.iter().position(|c| c == col)?;
            self.values.get(idx).map(|s| s.as_str())
        }
    }

    pub fn execute(sql: &str, params: &[&str]) -> Result<u64, String> {
        #[cfg(target_arch = "wasm32")]
        {
            let p_vec: Vec<String> = params.iter().map(|s| s.to_string()).collect();
            crate::bindings::dlabsos::plugin::db::execute(sql, &p_vec)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (sql, params);
            Ok(1)
        }
    }

    pub fn query(sql: &str, params: &[&str]) -> Result<Vec<DbRow>, String> {
        #[cfg(target_arch = "wasm32")]
        {
            let p_vec: Vec<String> = params.iter().map(|s| s.to_string()).collect();
            let rows = crate::bindings::dlabsos::plugin::db::query(sql, &p_vec)?;
            Ok(rows
                .into_iter()
                .map(|r| DbRow {
                    columns: r.columns,
                    values: r.values,
                })
                .collect())
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (sql, params);
            Ok(Vec::new())
        }
    }

    pub fn query_as<T: DeserializeOwned>(sql: &str, params: &[&str]) -> Result<Vec<T>, String> {
        let rows = query(sql, params)?;
        let mut results = Vec::new();
        for row in rows {
            let mut map = serde_json::Map::new();
            for (col, val) in row.columns.iter().zip(row.values.iter()) {
                let v = serde_json::from_str::<Value>(val)
                    .unwrap_or_else(|_| Value::String(val.clone()));
                map.insert(col.clone(), v);
            }
            let item = serde_json::from_value::<T>(Value::Object(map))
                .map_err(|e| format!("Failed to deserialize database row: {e}"))?;
            results.push(item);
        }
        Ok(results)
    }

    pub fn batch(statements: &[&str]) -> Result<(), String> {
        #[cfg(target_arch = "wasm32")]
        {
            let stmts: Vec<String> = statements.iter().map(|s| s.to_string()).collect();
            crate::bindings::dlabsos::plugin::db::batch(&stmts)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = statements;
            Ok(())
        }
    }
}

// ==========================================
// KV CAPABILITY
// ==========================================
pub mod kv {
    use super::*;

    pub fn get(key: &str) -> Option<String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::kv::get(key)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = key;
            None
        }
    }

    pub fn get_json<T: DeserializeOwned>(key: &str) -> Result<Option<T>, String> {
        match get(key) {
            Some(s) => serde_json::from_str::<T>(&s)
                .map(Some)
                .map_err(|e| format!("Failed to deserialize KV json: {e}")),
            None => Ok(None),
        }
    }

    pub fn set(key: &str, value: &str, ttl_seconds: Option<u64>) -> Result<(), String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::kv::set(key, value, ttl_seconds)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (key, value, ttl_seconds);
            Ok(())
        }
    }

    pub fn set_json<T: Serialize>(
        key: &str,
        value: &T,
        ttl_seconds: Option<u64>,
    ) -> Result<(), String> {
        let s = serde_json::to_string(value).map_err(|e| e.to_string())?;
        set(key, &s, ttl_seconds)
    }

    pub fn delete(key: &str) -> Result<(), String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::kv::delete(key)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = key;
            Ok(())
        }
    }
}

// ==========================================
// SETTINGS CAPABILITY
// ==========================================
pub mod settings {
    use super::*;

    pub fn get(key: &str) -> Option<String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::settings::get(key)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = key;
            None
        }
    }

    pub fn get_json<T: DeserializeOwned>(key: &str) -> Result<Option<T>, String> {
        match get(key) {
            Some(s) => serde_json::from_str::<T>(&s)
                .map(Some)
                .map_err(|e| format!("Failed to parse settings JSON: {e}")),
            None => Ok(None),
        }
    }
}

// ==========================================
// LOG CAPABILITY
// ==========================================
pub mod log {
    pub fn info(message: &str) {
        #[cfg(target_arch = "wasm32")]
        {
            use crate::bindings::dlabsos::plugin::log::Level;
            crate::bindings::dlabsos::plugin::log::log(Level::Info, message);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = message;
        }
    }

    pub fn warn(message: &str) {
        #[cfg(target_arch = "wasm32")]
        {
            use crate::bindings::dlabsos::plugin::log::Level;
            crate::bindings::dlabsos::plugin::log::log(Level::Warn, message);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = message;
        }
    }

    pub fn error(message: &str) {
        #[cfg(target_arch = "wasm32")]
        {
            use crate::bindings::dlabsos::plugin::log::Level;
            crate::bindings::dlabsos::plugin::log::log(Level::Error, message);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = message;
        }
    }

    pub fn debug(message: &str) {
        #[cfg(target_arch = "wasm32")]
        {
            use crate::bindings::dlabsos::plugin::log::Level;
            crate::bindings::dlabsos::plugin::log::log(Level::Debug, message);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = message;
        }
    }
}

// ==========================================
// I18N CAPABILITY
// ==========================================
pub mod i18n {
    pub fn translate(key: &str, params_json: Option<&str>, locale: Option<&str>) -> String {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::i18n::translate(key, params_json, locale)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (params_json, locale);
            key.to_string()
        }
    }

    pub fn t(key: &str) -> String {
        translate(key, None, None)
    }
}

// ==========================================
// FILES CAPABILITY
// ==========================================
pub mod files {
    pub fn read(scope: &str, path: &str) -> Result<Vec<u8>, String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::files::read(scope, path)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (scope, path);
            Ok(Vec::new())
        }
    }

    pub fn read_to_string(scope: &str, path: &str) -> Result<String, String> {
        let bytes = read(scope, path)?;
        String::from_utf8(bytes).map_err(|e| e.to_string())
    }

    pub fn write(scope: &str, path: &str, content: &[u8]) -> Result<(), String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::files::write(scope, path, content)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (scope, path, content);
            Ok(())
        }
    }

    pub fn write_str(scope: &str, path: &str, content: &str) -> Result<(), String> {
        write(scope, path, content.as_bytes())
    }

    pub fn list(scope: &str, path: &str) -> Result<Vec<String>, String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::files::list(scope, path)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (scope, path);
            Ok(Vec::new())
        }
    }

    /// Directory entries with their kind ("dir" or "file").
    pub fn list_typed(scope: &str, path: &str) -> Result<Vec<(String, String)>, String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::files::list_typed(scope, path)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (scope, path);
            Ok(Vec::new())
        }
    }

    /// Creates one directory (and its parents).
    pub fn create_dir(scope: &str, path: &str) -> Result<(), String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::files::create_dir(scope, path)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (scope, path);
            Ok(())
        }
    }

    /// Renames or moves an entry inside the scope.
    pub fn rename(scope: &str, from: &str, to: &str) -> Result<(), String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::files::rename(scope, from, to)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (scope, from, to);
            Ok(())
        }
    }

    pub fn delete(scope: &str, path: &str) -> Result<(), String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::files::delete(scope, path)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (scope, path);
            Ok(())
        }
    }
}

// ==========================================
// SECRETS CAPABILITY
// ==========================================
pub mod secrets {
    pub fn encrypt(plaintext: &str) -> Result<String, String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::secrets::encrypt(plaintext)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            Ok(format!("enc:{plaintext}"))
        }
    }

    pub fn decrypt(ciphertext: &str) -> Result<String, String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::secrets::decrypt(ciphertext)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            Ok(ciphertext
                .strip_prefix("enc:")
                .unwrap_or(ciphertext)
                .to_string())
        }
    }
}

// ==========================================
// PROCESS CAPABILITY
// ==========================================
pub mod process {
    #[derive(Debug, Clone)]
    pub struct ProcessOutput {
        pub exit_code: i32,
        pub stdout: String,
        pub stderr: String,
    }

    impl ProcessOutput {
        pub fn stdout_string(&self) -> &str {
            &self.stdout
        }

        pub fn stderr_string(&self) -> &str {
            &self.stderr
        }
    }

    #[derive(Debug, Clone)]
    pub struct Command {
        #[allow(dead_code)]
        program: String,
        args: Vec<String>,
        cwd: Option<String>,
    }

    impl Command {
        pub fn new(program: impl Into<String>) -> Self {
            Self {
                program: program.into(),
                args: Vec::new(),
                cwd: None,
            }
        }

        pub fn arg(mut self, arg: impl Into<String>) -> Self {
            self.args.push(arg.into());
            self
        }

        pub fn args<I, S>(mut self, args: I) -> Self
        where
            I: IntoIterator<Item = S>,
            S: Into<String>,
        {
            self.args.extend(args.into_iter().map(Into::into));
            self
        }

        pub fn cwd(mut self, cwd: impl Into<String>) -> Self {
            self.cwd = Some(cwd.into());
            self
        }

        pub fn run(self) -> Result<ProcessOutput, String> {
            #[cfg(target_arch = "wasm32")]
            {
                let out = crate::bindings::dlabsos::plugin::process::run(
                    &self.program,
                    &self.args,
                    self.cwd.as_deref(),
                )?;
                Ok(ProcessOutput {
                    exit_code: out.exit_code,
                    stdout: out.stdout,
                    stderr: out.stderr,
                })
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                Ok(ProcessOutput {
                    exit_code: 0,
                    stdout: String::new(),
                    stderr: String::new(),
                })
            }
        }
    }
}

// ==========================================
// HTTP CLIENT CAPABILITY
// ==========================================
pub mod http_client {
    use super::*;

    #[derive(Debug, Clone)]
    pub struct HttpResponse {
        pub status: u16,
        pub headers: Vec<(String, String)>,
        pub body: Vec<u8>,
    }

    impl HttpResponse {
        pub fn body_string(&self) -> String {
            String::from_utf8_lossy(&self.body).to_string()
        }

        pub fn body_json<T: DeserializeOwned>(&self) -> Result<T, String> {
            serde_json::from_slice(&self.body).map_err(|e| e.to_string())
        }
    }

    pub fn send(
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> Result<HttpResponse, String> {
        #[cfg(target_arch = "wasm32")]
        {
            let hdrs: Vec<(String, String)> = headers
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            let res =
                crate::bindings::dlabsos::plugin::http_client::send(method, url, &hdrs, body)?;
            Ok(HttpResponse {
                status: res.status,
                headers: res.headers,
                body: res.body,
            })
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (method, url, headers, body);
            Ok(HttpResponse {
                status: 200,
                headers: Vec::new(),
                body: Vec::new(),
            })
        }
    }

    pub fn get(url: &str) -> Result<HttpResponse, String> {
        send("GET", url, &[], None)
    }

    pub fn post(url: &str, body: &[u8]) -> Result<HttpResponse, String> {
        send(
            "POST",
            url,
            &[("content-type", "application/octet-stream")],
            Some(body),
        )
    }

    pub fn post_json<T: Serialize>(url: &str, body: &T) -> Result<HttpResponse, String> {
        let json_bytes = serde_json::to_vec(body).map_err(|e| e.to_string())?;
        send(
            "POST",
            url,
            &[("content-type", "application/json")],
            Some(&json_bytes),
        )
    }
}

// ==========================================
// REALTIME CAPABILITY
// ==========================================
pub mod realtime {
    use super::*;

    pub fn publish(channel: &str, event: &str, data: &str) -> Result<(), String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::realtime::publish(channel, event, data)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (channel, event, data);
            Ok(())
        }
    }

    pub fn publish_json<T: Serialize>(channel: &str, event: &str, data: &T) -> Result<(), String> {
        let s = serde_json::to_string(data).map_err(|e| e.to_string())?;
        publish(channel, event, &s)
    }
}

// ==========================================
// NOTIFICATIONS CAPABILITY
// ==========================================
pub mod notify {
    use serde::Serialize;

    /// Stores a notification for this package and returns its id; `empty` means the dedupe key already existed.
    pub fn send(payload_json: &str) -> Result<String, String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::notify::send(payload_json)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = payload_json;
            Err("notifications-unavailable".to_string())
        }
    }

    pub fn send_json<T: Serialize>(payload: &T) -> Result<String, String> {
        let json = serde_json::to_string(payload).map_err(|e| e.to_string())?;
        send(&json)
    }

    pub fn stop_ringtone() -> Result<(), String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::notify::stop_ringtone()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            Err("notifications-unavailable".to_string())
        }
    }
}

// ==========================================
// BUS CAPABILITY
// ==========================================
pub mod bus {
    use super::*;

    pub fn publish(event: &str, payload: &str) -> Result<(), String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::bus::publish(event, payload)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (event, payload);
            Ok(())
        }
    }

    pub fn publish_json<T: Serialize>(event: &str, payload: &T) -> Result<(), String> {
        let s = serde_json::to_string(payload).map_err(|e| e.to_string())?;
        publish(event, &s)
    }

    pub fn enqueue(
        queue: &str,
        payload: &str,
        delay_seconds: Option<u64>,
    ) -> Result<String, String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::bus::enqueue(queue, payload, delay_seconds)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (queue, payload, delay_seconds);
            Ok("mock-job-id".to_string())
        }
    }

    pub fn enqueue_json<T: Serialize>(
        queue: &str,
        payload: &T,
        delay_seconds: Option<u64>,
    ) -> Result<String, String> {
        let s = serde_json::to_string(payload).map_err(|e| e.to_string())?;
        enqueue(queue, &s, delay_seconds)
    }
}

// ==========================================
// P2P CAPABILITY
// ==========================================
pub mod p2p {
    pub mod mailbox {
        pub fn send(recipient: &str, kind: &str, payload: &[u8]) -> Result<(), String> {
            #[cfg(target_arch = "wasm32")]
            {
                crate::bindings::dlabsos::plugin::p2p::mailbox_send(recipient, kind, payload)
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let _ = (recipient, kind, payload);
                Ok(())
            }
        }

        /// Sends a frame under an explicit `app` and message `id`; receivers drop `(app, id)` duplicates.
        pub fn send_frame(recipient: &str, app: &str, msg_type: &str, id: &str, payload_json: &str) -> Result<(), String> {
            #[cfg(target_arch = "wasm32")]
            {
                crate::bindings::dlabsos::plugin::p2p::mailbox_send_frame(recipient, app, msg_type, id, payload_json)
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let _ = (recipient, app, msg_type, id, payload_json);
                Err("p2p-unavailable".to_string())
            }
        }
    }

    pub mod doc {
        pub fn get(doc_id: &str) -> Option<Vec<u8>> {
            #[cfg(target_arch = "wasm32")]
            {
                crate::bindings::dlabsos::plugin::p2p::doc_get(doc_id)
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let _ = doc_id;
                None
            }
        }

        pub fn put(topic: &str, key: &str, value: &str) -> Result<(), String> {
            #[cfg(target_arch = "wasm32")]
            {
                crate::bindings::dlabsos::plugin::p2p::doc_put(topic, key, value)
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let _ = (topic, key, value);
                Err("p2p-unavailable".to_string())
            }
        }

        /// 1:1 ECDH key with `peer`, or a group `key_hex`.
        pub fn set_key(topic: &str, peer: Option<&str>, key_hex: Option<&str>) -> Result<(), String> {
            #[cfg(target_arch = "wasm32")]
            {
                crate::bindings::dlabsos::plugin::p2p::doc_set_key(topic, peer, key_hex)
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let _ = (topic, peer, key_hex);
                Err("p2p-unavailable".to_string())
            }
        }

        pub fn join(topic: &str, peers: &[String]) -> Result<(), String> {
            #[cfg(target_arch = "wasm32")]
            {
                crate::bindings::dlabsos::plugin::p2p::doc_join(topic, peers)
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let _ = (topic, peers);
                Err("p2p-unavailable".to_string())
            }
        }

        pub fn delete(topic: &str, key: &str) -> Result<(), String> {
            #[cfg(target_arch = "wasm32")]
            {
                crate::bindings::dlabsos::plugin::p2p::doc_delete(topic, key)
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let _ = (topic, key);
                Err("p2p-unavailable".to_string())
            }
        }

        pub fn put_many(topic: &str, entries: &[(String, String)]) -> Result<(), String> {
            #[cfg(target_arch = "wasm32")]
            {
                crate::bindings::dlabsos::plugin::p2p::doc_put_many(topic, entries)
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let _ = (topic, entries);
                Err("p2p-unavailable".to_string())
            }
        }

        pub fn entries(topic: &str) -> Result<Vec<(String, String)>, String> {
            #[cfg(target_arch = "wasm32")]
            {
                crate::bindings::dlabsos::plugin::p2p::doc_entries(topic)
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let _ = topic;
                Err("p2p-unavailable".to_string())
            }
        }
    }

    pub mod blob {
        pub fn get(hash: &str) -> Option<Vec<u8>> {
            #[cfg(target_arch = "wasm32")]
            {
                crate::bindings::dlabsos::plugin::p2p::blob_get(hash)
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let _ = hash;
                None
            }
        }

        pub fn has(hash: &str) -> bool {
            #[cfg(target_arch = "wasm32")]
            {
                crate::bindings::dlabsos::plugin::p2p::blob_has(hash)
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let _ = hash;
                false
            }
        }

        pub fn pull(peer: &str, hash: &str) -> Result<(), String> {
            #[cfg(target_arch = "wasm32")]
            {
                crate::bindings::dlabsos::plugin::p2p::blob_pull(peer, hash)
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let _ = (peer, hash);
                Err("p2p-unavailable".to_string())
            }
        }

        /// Stores `bytes` locally and streams them to `peer`; returns the blob id (sha256 hex).
        pub fn send(peer: &str, bytes: &[u8], mime: &str) -> Result<String, String> {
            #[cfg(target_arch = "wasm32")]
            {
                crate::bindings::dlabsos::plugin::p2p::blob_send(peer, bytes, mime)
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let _ = (peer, bytes, mime);
                Err("p2p-unavailable".to_string())
            }
        }

        /// Stores `bytes` locally under their sha256 with `mime`; returns the blob id.
        pub fn put(bytes: &[u8], mime: &str) -> Result<String, String> {
            #[cfg(target_arch = "wasm32")]
            {
                crate::bindings::dlabsos::plugin::p2p::blob_put(bytes, mime)
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let _ = (bytes, mime);
                Err("p2p-unavailable".to_string())
            }
        }

        /// The mime a stored blob was saved with, when it has one.
        pub fn mime(hash: &str) -> Option<String> {
            #[cfg(target_arch = "wasm32")]
            {
                crate::bindings::dlabsos::plugin::p2p::blob_mime(hash)
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let _ = hash;
                None
            }
        }

        /// Pins a stored blob against sweeping, or releases it; unpinning never deletes bytes.
        pub fn pin(hash: &str, pinned: bool) -> Result<(), String> {
            #[cfg(target_arch = "wasm32")]
            {
                crate::bindings::dlabsos::plugin::p2p::blob_pin(hash, pinned)
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let _ = (hash, pinned);
                Err("p2p-unavailable".to_string())
            }
        }
    }

    /// LAN neighbours as a JSON array.
    pub fn lan_neighbors() -> String {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::p2p::lan_neighbors()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            "[]".to_string()
        }
    }

    /// Endpoint ids online right now as a JSON array.
    pub fn online_peers() -> String {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::p2p::online_peers()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            "[]".to_string()
        }
    }

    /// Adds an untrusted contact.
    pub fn contact_upsert(endpoint: &str, trusted: bool) -> Result<(), String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::p2p::contact_upsert(endpoint, trusted)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (endpoint, trusted);
            Err("p2p-unavailable".to_string())
        }
    }

    /// Subscribes to a feed with these members.
    pub fn feed_subscribe(feed_id: &str, members: &[String]) -> Result<(), String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::p2p::feed_subscribe(feed_id, members)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (feed_id, members);
            Err("p2p-unavailable".to_string())
        }
    }

    /// Appends payload bytes to the package's own app feed; returns the event id.
    pub fn feed_append(app: &str, feed_id: &str, payload: &[u8]) -> Result<String, String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::p2p::feed_append(app, feed_id, payload)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (app, feed_id, payload);
            Err("p2p-unavailable".to_string())
        }
    }

    pub fn identity() -> String {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::p2p::identity()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            "local-peer".to_string()
        }
    }

    /// The contact directory as a JSON array (same shape as `/api/p2p/contacts`, stale contacts excluded).
    pub fn contacts() -> String {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::p2p::contacts()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            "[]".to_string()
        }
    }
}

// ==========================================
// LICENSING CAPABILITY
// ==========================================
pub mod licensing {
    pub use crate::bindings::dlabsos::plugin::licensing::LicenseStatus;

    pub fn get_status(package_slug: &str) -> LicenseStatus {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::licensing::get_status(package_slug)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = package_slug;
            LicenseStatus {
                valid: true,
                tier: "standard".to_string(),
                expires_at: None,
            }
        }
    }

    pub fn verify_signature(data: &[u8], signature: &[u8], public_key: &str) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::licensing::verify_signature(
                data, signature, public_key,
            )
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (data, signature, public_key);
            true
        }
    }

    /// `{cert_type, cert}` of a cert in the core governance forest (release signers included).
    pub fn resolve_cert(cert_id: &str) -> Result<Option<serde_json::Value>, String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::licensing::resolve_cert(cert_id)?
                .map(|raw| serde_json::from_str(&raw).map_err(|e| e.to_string()))
                .transpose()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = cert_id;
            Err("license-store-unavailable".to_string())
        }
    }

    /// Cert ids revoked by a valid per-cert `cert-revoke`.
    pub fn revoked_cert_ids() -> Result<Vec<String>, String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::licensing::revoked_cert_ids()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            Err("license-store-unavailable".to_string())
        }
    }

    /// The current RootPolicy JSON when its epoch is `epoch`.
    pub fn root_policy(epoch: u32) -> Result<Option<serde_json::Value>, String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::licensing::root_policy(epoch)?
                .map(|raw| serde_json::from_str(&raw).map_err(|e| e.to_string()))
                .transpose()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = epoch;
            Err("license-store-unavailable".to_string())
        }
    }

    /// License Center summary `{licenses, trials, freshness, gate_readiness}`.
    pub fn overview() -> Result<serde_json::Value, String> {
        #[cfg(target_arch = "wasm32")]
        {
            let raw = crate::bindings::dlabsos::plugin::licensing::overview()?;
            serde_json::from_str(&raw).map_err(|e| e.to_string())
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            Err("license-store-unavailable".to_string())
        }
    }

    /// Offline LicenseBundle import; returns `{entitlement, changed}` (the recomputed cache row and whether it moved).
    /// Appends a signed IssuerEvent to this node's license forest; the core verifies it.
    pub fn issue_issuer_event(event: &serde_json::Value) -> Result<serde_json::Value, String> {
        #[cfg(target_arch = "wasm32")]
        {
            let raw = crate::bindings::dlabsos::plugin::licensing::issue_issuer_event(&event.to_string())?;
            serde_json::from_str(&raw).map_err(|e| e.to_string())
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = event;
            Err("licensing-unavailable".to_string())
        }
    }

    pub fn import_bundle(bundle: &serde_json::Value, held_payloads: &serde_json::Value) -> Result<serde_json::Value, String> {
        #[cfg(target_arch = "wasm32")]
        {
            let raw = crate::bindings::dlabsos::plugin::licensing::import_bundle(&bundle.to_string(), &held_payloads.to_string())?;
            serde_json::from_str(&raw).map_err(|e| e.to_string())
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (bundle, held_payloads);
            Err("license-store-unavailable".to_string())
        }
    }
}

// ==========================================
// KEYVAULT CAPABILITY
// ==========================================
pub mod keyvault {
    pub use crate::bindings::dlabsos::plugin::keyvault::UnlockedKey;

    /// Whether this node already holds an envelope for `role`.
    pub fn exists(role: &str) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::keyvault::exists(role)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = role;
            false
        }
    }

    /// Creates a fresh `role` key wrapped by `passphrase`; fails when the envelope exists.
    pub fn generate(role: &str, passphrase: &str) -> Result<(), String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::keyvault::generate(role, passphrase)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (role, passphrase);
            Err("keyvault-unavailable".to_string())
        }
    }

    /// Unlocks this node's `role` key; `None` when the envelope is missing or the passphrase is wrong.
    pub fn unlock(role: &str, passphrase: &str) -> Result<Option<UnlockedKey>, String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::keyvault::unlock(role, passphrase)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (role, passphrase);
            Err("keyvault-unavailable".to_string())
        }
    }
}

// ==========================================
// CORE CAPABILITY
// ==========================================
pub mod core {
    pub use crate::bindings::dlabsos::plugin::core::{ProjectInfo, TaskInfo};

    pub fn get_projects() -> Vec<ProjectInfo> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::core::get_projects()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            Vec::new()
        }
    }

    pub fn get_task(task_id: &str) -> Option<TaskInfo> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::core::get_task(task_id)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = task_id;
            None
        }
    }

    /// `(platform namespace, machine id)` of the host, for envelope binding.
    pub fn machine_id() -> Result<(String, String), String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::core::machine_id()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            Err("machine-id-unavailable".to_string())
        }
    }

    /// Loopback base URL of the in-process agent runtime; empty when the host has none.
    /// The machine-wide AI switch; false when the host cannot answer.
    pub fn ai_enabled() -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::core::ai_enabled()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            false
        }
    }

    pub fn agent_base_url() -> String {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::core::agent_base_url()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            String::new()
        }
    }

    pub fn update_task(task_id: &str, status: &str) -> Result<(), String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::core::update_task(task_id, status)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (task_id, status);
            Ok(())
        }
    }
}

// ==========================================
// PACKAGES CAPABILITY
// ==========================================
pub mod packages {
    use super::*;

    pub fn call(
        target_pkg: &str,
        point: &str,
        method: &str,
        input_json: &str,
    ) -> Result<String, String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::packages::call(target_pkg, point, method, input_json)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (target_pkg, point, method, input_json);
            Ok("{}".to_string())
        }
    }

    pub fn call_json<T: Serialize, R: DeserializeOwned>(
        target_pkg: &str,
        point: &str,
        method: &str,
        input: &T,
    ) -> Result<R, String> {
        let input_s = serde_json::to_string(input).map_err(|e| e.to_string())?;
        let res_s = call(target_pkg, point, method, &input_s)?;
        serde_json::from_str::<R>(&res_s).map_err(|e| format!("Failed to parse response: {e}"))
    }

    /// Installed plugins and widgets as JSON `[{kind, slug, name, version, protected, has_daemon, has_frontend}]`.
    pub fn list_installed() -> Result<Value, String> {
        #[cfg(target_arch = "wasm32")]
        {
            let raw = crate::bindings::dlabsos::plugin::packages::list_installed()?;
            serde_json::from_str(&raw).map_err(|e| e.to_string())
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            Err("package admin unavailable outside the DLabsOS host".to_string())
        }
    }

    /// Archive bytes of an installed package, packed by the core packer.
    pub fn pack(kind: &str, slug: &str) -> Result<Vec<u8>, String> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::bindings::dlabsos::plugin::packages::pack(kind, slug)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (kind, slug);
            Err("package admin unavailable outside the DLabsOS host".to_string())
        }
    }

    /// Installs (or force-upgrades) an archive and loads its backend; returns `{slug, name, version, ...}`.
    pub fn install(kind: &str, archive: &[u8]) -> Result<Value, String> {
        #[cfg(target_arch = "wasm32")]
        {
            let raw = crate::bindings::dlabsos::plugin::packages::install(kind, archive)?;
            serde_json::from_str(&raw).map_err(|e| e.to_string())
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (kind, archive);
            Err("package admin unavailable outside the DLabsOS host".to_string())
        }
    }

    /// What this node can run: `{kernel_version, frontend_build, daemon_runner, os, platform}`.
    pub fn node_capabilities() -> Result<Value, String> {
        #[cfg(target_arch = "wasm32")]
        {
            serde_json::from_str(&crate::bindings::dlabsos::plugin::packages::node_capabilities()?).map_err(|e| e.to_string())
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            Err("package admin unavailable outside the DLabsOS host".to_string())
        }
    }
}
