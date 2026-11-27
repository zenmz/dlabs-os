//! Node identity, auto-senders and encrypted group storage (PHP `NodeController`, `GroupController`, `ChatGroup`).

use dlabs_plugin_sdk::prelude::*;
use serde_json::{Map, Value, json};

use crate::env::{Env, db_time, int, iso, opt};
use crate::i18n;
use crate::validate::{self as v, Errors};

pub const MAX_KEYS: usize = 64;

pub fn self_show(env: &dyn Env) -> Result<Response, ApiError> {
    // A dead node must not fail this surface; the self endpoint is display-only.
    let endpoint = env.endpoint_id().ok();
    let caps = env.capabilities().map_err(|e| ApiError::internal("capabilities_unavailable", e))?;
    Ok(Response::json(&json!({
        "endpoint_id": endpoint,
        "capabilities": {
            "kernel_version": caps.kernel_version,
            "frontend_build": caps.frontend_build,
            "daemon_runner": caps.daemon_runner,
            "os": caps.os,
        },
    })))
}

pub fn auto_senders(env: &dyn Env) -> Result<Response, ApiError> {
    let rows = env
        .query("SELECT endpoint_id, label, enabled_at FROM dchat_auto_senders ORDER BY id", &[])
        .map_err(db_err)?;
    let senders: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({
                "endpoint_id": opt(r, "endpoint_id"),
                "label": opt(r, "label"),
                "enabled_at": iso(opt(r, "enabled_at")),
            })
        })
        .collect();
    Ok(Response::json(&json!({ "senders": senders })))
}

pub fn allow_auto_sender(env: &dyn Env, body: &[u8]) -> Result<Response, ApiError> {
    let data = v::input(body);
    let mut e = Errors::default();
    let mut endpoint = None;
    if v::required(&mut e, &data, "endpoint_id")
        && let Some(s) = v::string(&mut e, "endpoint_id", &data["endpoint_id"])
    {
        v::size_chars(&mut e, "endpoint_id", s, 64);
        if v::is_hex64(s) {
            endpoint = Some(s.to_string());
        } else {
            v::regex_fail(&mut e, "endpoint_id");
        }
    }
    let mut label = None;
    if let Some(l) = data.get("label").filter(|l| !l.is_null())
        && let Some(s) = v::string(&mut e, "label", l)
    {
        v::max_chars(&mut e, "label", s, 120);
        label = Some(s.to_string());
    }
    if !e.is_empty() {
        return Ok(e.into_response());
    }
    let endpoint = endpoint.unwrap_or_default();
    let now = db_time(env.now());
    env.execute(
        "INSERT INTO dchat_auto_senders (endpoint_id, label, enabled_at, created_at, updated_at)
         VALUES (?, NULLIF(?, ''), ?, ?, ?)
         ON CONFLICT(endpoint_id) DO UPDATE SET label = excluded.label, enabled_at = excluded.enabled_at, updated_at = excluded.updated_at",
        &[&endpoint, label.as_deref().unwrap_or(""), &now, &now, &now],
    )
    .map_err(db_err)?;
    Ok(Response::json(&json!({ "ok": true })))
}

pub fn revoke_auto_sender(env: &dyn Env, endpoint_id: &str) -> Result<Response, ApiError> {
    env.execute("DELETE FROM dchat_auto_senders WHERE endpoint_id = ?", &[endpoint_id])
        .map_err(db_err)?;
    Ok(Response::json(&json!({ "ok": true })))
}

pub fn auto_sender_allows(env: &dyn Env, endpoint_id: &str) -> bool {
    env.query("SELECT 1 AS x FROM dchat_auto_senders WHERE endpoint_id = ? LIMIT 1", &[endpoint_id])
        .map(|r| !r.is_empty())
        .unwrap_or(false)
}

/// Groups belong to the P2P identity, so without the node there is no owner to file them under.
fn owner(env: &dyn Env) -> Option<String> {
    env.endpoint_id().ok().filter(|id| v::is_hex64(id))
}

fn daemon_down(locale: &str) -> Response {
    let key = "dchat::errors.daemon_unreachable";
    Response::status_json(503, &json!({ "message": i18n::t(locale, key), "key": key, "params": [] }))
}

pub fn db_err(e: String) -> ApiError {
    ApiError::internal("db_error", e)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Key {
    pub hex: String,
    pub epoch: i64,
}

fn keys_from_value(v: &Value) -> Vec<Key> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|k| {
                    let hex = k.get("hex")?.as_str()?.to_string();
                    let epoch = match k.get("epoch") {
                        Some(Value::Number(n)) => n.as_i64().unwrap_or(0),
                        Some(Value::String(s)) => s.parse().unwrap_or(0),
                        _ => 0,
                    };
                    Some(Key { hex, epoch })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `ChatGroup::mergeKeys`: first occurrence wins, newest epoch first, capped like the kernel's MAX_TOPIC_KEYS.
pub fn merge_keys(lists: &[&[Key]]) -> Vec<Key> {
    let mut out: Vec<Key> = Vec::new();
    for list in lists {
        for k in *list {
            if !out.iter().any(|o| o.hex == k.hex) {
                out.push(k.clone());
            }
        }
    }
    out.sort_by(|a, b| b.epoch.cmp(&a.epoch));
    out.truncate(MAX_KEYS);
    out
}

fn keys_json(keys: &[Key]) -> Value {
    Value::Array(keys.iter().map(|k| json!({ "hex": k.hex, "epoch": k.epoch })).collect())
}

pub struct Group {
    pub gid: String,
    pub topic: String,
    pub title: String,
    pub members: Vec<String>,
    pub admins: Vec<String>,
    pub avatar: Option<String>,
    pub keys: Vec<Key>,
    pub key_rotated_ms: i64,
    pub created_ms: i64,
    pub updated_ms: i64,
}

impl Group {
    pub fn to_client(&self) -> Value {
        json!({
            "id": self.gid,
            "title": self.title,
            "members": self.members,
            "admins": self.admins,
            "avatar": self.avatar,
            "keyRotatedAt": self.key_rotated_ms,
            "topic": self.topic,
            "keys": keys_json(&self.keys),
            "keyHex": self.keys.first().map(|k| k.hex.clone()),
            "epoch": self.keys.first().map(|k| k.epoch).unwrap_or(0),
            "createdAt": self.created_ms,
            "updatedAt": self.updated_ms,
        })
    }
}

fn str_list(raw: Option<String>) -> Vec<String> {
    raw.and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok()).unwrap_or_default()
}

const GROUP_COLUMNS: &str = "gid, topic, title, members, admins, avatar, keys, key_rotated_ms, created_ms, updated_ms";

fn group_from_row(env: &dyn Env, r: &crate::env::Row) -> Result<Group, String> {
    // `keys` is Laravel `encrypted:array`; a key that fails to decrypt must surface, never be silently dropped.
    let keys = match opt(r, "keys") {
        Some(c) => keys_from_value(&serde_json::from_str(&decrypt_keys(env, &c)?).map_err(|e| e.to_string())?),
        None => Vec::new(),
    };
    Ok(Group {
        gid: opt(r, "gid").unwrap_or_default(),
        topic: opt(r, "topic").unwrap_or_default(),
        title: opt(r, "title").unwrap_or_default(),
        members: str_list(opt(r, "members")),
        admins: str_list(opt(r, "admins")),
        avatar: opt(r, "avatar"),
        keys,
        key_rotated_ms: int(r, "key_rotated_ms"),
        created_ms: int(r, "created_ms"),
        updated_ms: int(r, "updated_ms"),
    })
}

/// Earlier Rust builds stored the key list as plain JSON; it is read once more and re-encrypted on the next write.
fn decrypt_keys(env: &dyn Env, stored: &str) -> Result<String, String> {
    match env.decrypt(stored) {
        Ok(plain) => Ok(plain),
        Err(_) if serde_json::from_str::<Vec<Value>>(stored).is_ok() => Ok(stored.to_string()),
        Err(e) => Err(e),
    }
}

pub fn find_group(env: &dyn Env, owner: &str, topic: &str) -> Result<Option<Group>, String> {
    let rows = env.query(
        &format!("SELECT {GROUP_COLUMNS} FROM dchat_groups WHERE owner_endpoint_id = ? AND topic = ? LIMIT 1"),
        &[owner, topic],
    )?;
    rows.first().map(|r| group_from_row(env, r)).transpose()
}

/// Group copy for offline members; deliberately not `msg`, which the 1:1 fold handles.
pub const TYPE_GROUP_MSG: &str = "gmsg";

fn well_formed(p: &Value) -> Option<(String, String, i64)> {
    let topic = p.get("topic")?.as_str().filter(|t| v::is_hex64(t))?;
    let author = p.get("author")?.as_str().filter(|a| v::is_hex64(a))?;
    let ts = match p.get("ts")? {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64))?,
        Value::String(s) => s.trim().parse::<f64>().ok().map(|f| f as i64)?,
        _ => return None,
    };
    (ts > 0).then(|| (topic.to_string(), author.to_string(), ts))
}

fn group_value(p: &Value) -> Value {
    let text = match p.get("text") {
        Some(Value::String(s)) => s.clone(),
        None | Some(Value::Null) => String::new(),
        Some(other) => other.to_string(),
    };
    if let Some(file) = p.get("file").filter(|f| f.is_object() || f.is_array()) {
        return json!({ "file": file, "origin": "human" });
    }
    if let Some(sys) = p.get("sys").filter(|s| s.is_object() || s.is_array()) {
        return json!({ "text": text, "sys": sys, "origin": "human" });
    }
    json!({ "text": text, "replyTo": p.get("replyTo").cloned().unwrap_or(Value::Null), "origin": "human" })
}

/// Group copies are folded here rather than in the browser: only the host frame says who really sent it
/// (upstream `GroupMailboxFoldListener`). Never fails, so a bad frame is not replayed forever.
pub fn fold_group_message(env: &dyn Env, frame: &Value) {
    if frame.get("type").and_then(Value::as_str) != Some("mailbox")
        || frame.get("app").and_then(Value::as_str) != Some(crate::transfer::APP)
        || frame.get("msg_type").and_then(Value::as_str) != Some(TYPE_GROUP_MSG)
    {
        return;
    }
    let p: Value = match frame.get("payload") {
        Some(Value::String(s)) => serde_json::from_str(s).unwrap_or(Value::Null),
        _ => return,
    };
    let sender = frame.get("sender").and_then(Value::as_str).unwrap_or_default();
    let Some((topic, author, ts)) = well_formed(&p) else { return };
    if author != sender {
        return;
    }
    let Ok(owner) = env.endpoint_id() else { return };
    let group = match find_group(env, &owner, &topic) {
        Ok(Some(g)) => g,
        Ok(None) => return,
        Err(e) => {
            env.log_warning("group copy could not read its group", &json!({ "id": frame.get("id"), "error": e }));
            return;
        }
    };
    if !group.members.iter().any(|m| *m == sender) || group.keys.is_empty() {
        return;
    }
    // Oldest first: the kernel encrypts with the key registered last.
    let written = group
        .keys
        .iter()
        .rev()
        .try_for_each(|k| env.doc_set_key_hex(&group.topic, &k.hex))
        .and_then(|_| env.doc_put(&group.topic, &format!("msg:{author}:{ts}"), &group_value(&p).to_string()));
    if let Err(e) = written {
        env.log_warning("group message copy could not be written to the doc", &json!({ "id": frame.get("id"), "error": e }));
        return;
    }
    crate::fold::pull_file_bytes(env, &p, &author);
    crate::notify::group_message(env, &group.title, &group.topic, &author, &ts.to_string(), &p);
}

pub fn index(env: &dyn Env, locale: &str) -> Result<Response, ApiError> {
    let Some(owner) = owner(env) else { return Ok(daemon_down(locale)) };
    let rows = env
        .query(&format!("SELECT {GROUP_COLUMNS} FROM dchat_groups WHERE owner_endpoint_id = ? ORDER BY id"), &[&owner])
        .map_err(db_err)?;
    let mut groups = Vec::new();
    for r in &rows {
        groups.push(group_from_row(env, r).map_err(db_err)?.to_client());
    }
    Ok(Response::json(&json!({ "groups": groups })))
}

fn validate_hex_list(e: &mut Errors, field: &str, list: &[Value]) -> Vec<String> {
    let mut out = Vec::new();
    for (i, item) in list.iter().enumerate() {
        let f = format!("{field}.{i}");
        if let Some(s) = v::string(e, &f, item) {
            if v::is_hex64(s) {
                out.push(s.to_string());
            } else {
                v::regex_fail(e, &f);
            }
        }
    }
    out
}

fn nullable_int(e: &mut Errors, data: &Map<String, Value>, field: &str) -> Option<i64> {
    data.get(field).filter(|x| !x.is_null()).and_then(|x| v::integer_min(e, field, x, 0))
}

fn is_avatar(s: &str) -> bool {
    ["jpeg", "png", "webp"].iter().any(|t| {
        s.strip_prefix(&format!("data:image/{t};base64,"))
            .is_some_and(|b| !b.is_empty() && b.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/' || c == b'='))
    })
}

/// Keys are merged, never replaced: a lost key leaves that epoch's messages unreadable.
pub fn upsert(env: &dyn Env, locale: &str, topic: &str, body: &[u8]) -> Result<Response, ApiError> {
    let Some(owner) = owner(env) else { return Ok(daemon_down(locale)) };
    let data = v::input(body);
    let mut e = Errors::default();

    let mut gid = String::new();
    if v::required(&mut e, &data, "id")
        && let Some(s) = v::string(&mut e, "id", &data["id"])
    {
        v::max_chars(&mut e, "id", s, 64);
        gid = s.to_string();
    }
    let mut title = String::new();
    if v::required(&mut e, &data, "title")
        && let Some(s) = v::string(&mut e, "title", &data["title"])
    {
        v::max_chars(&mut e, "title", s, 120);
        title = s.to_string();
    }
    let mut members = Vec::new();
    if v::present(&mut e, &data, "members")
        && let Some(list) = v::array(&mut e, "members", &data["members"], 256)
    {
        members = validate_hex_list(&mut e, "members", list);
    }
    let mut admins = Vec::new();
    if let Some(a) = data.get("admins").filter(|a| !a.is_null())
        && let Some(list) = v::array(&mut e, "admins", a, 256)
    {
        admins = validate_hex_list(&mut e, "admins", list);
    }
    let mut avatar = None;
    if let Some(a) = data.get("avatar").filter(|a| !a.is_null())
        && let Some(s) = v::string(&mut e, "avatar", a)
    {
        v::max_chars(&mut e, "avatar", s, 65536);
        if is_avatar(s) {
            avatar = Some(s.to_string());
        } else {
            v::regex_fail(&mut e, "avatar");
        }
    }
    let key_rotated = nullable_int(&mut e, &data, "keyRotatedAt");
    let mut incoming = Vec::new();
    if v::present(&mut e, &data, "keys")
        && let Some(list) = v::array(&mut e, "keys", &data["keys"], MAX_KEYS)
    {
        for (i, item) in list.iter().enumerate() {
            let obj = item.as_object().cloned().unwrap_or_default();
            let hf = format!("keys.{i}.hex");
            let ef = format!("keys.{i}.epoch");
            let mut hex = None;
            match obj.get("hex").filter(|x| !x.is_null()) {
                None => e.add(&hf, format!("The {hf} field is required.")),
                Some(h) => {
                    if let Some(s) = v::string(&mut e, &hf, h) {
                        if v::is_hex64(s) { hex = Some(s.to_string()) } else { v::regex_fail(&mut e, &hf) }
                    }
                }
            }
            let epoch = match obj.get("epoch").filter(|x| !x.is_null()) {
                None => {
                    e.add(&ef, format!("The {ef} field is required."));
                    None
                }
                Some(x) => v::integer_min(&mut e, &ef, x, 0),
            };
            if let (Some(hex), Some(epoch)) = (hex, epoch) {
                incoming.push(Key { hex, epoch });
            }
        }
    }
    let created = nullable_int(&mut e, &data, "createdAt");
    let updated = nullable_int(&mut e, &data, "updatedAt");
    if !e.is_empty() {
        return Ok(e.into_response());
    }

    let existing = find_group(env, &owner, topic).map_err(db_err)?;
    let incoming_ms = updated.unwrap_or(0);
    let newer = existing.as_ref().is_none_or(|g| incoming_ms >= g.updated_ms);
    let is_new = existing.is_none();
    let mut group = existing.unwrap_or(Group {
        gid: String::new(),
        topic: topic.to_string(),
        title: String::new(),
        members: Vec::new(),
        admins: Vec::new(),
        avatar: None,
        keys: Vec::new(),
        key_rotated_ms: 0,
        created_ms: 0,
        updated_ms: 0,
    });
    group.keys = merge_keys(&[&incoming, &group.keys]);
    group.key_rotated_ms = key_rotated.unwrap_or(0).max(group.key_rotated_ms);
    if newer {
        group.gid = gid;
        group.title = title;
        let mut m: Vec<String> = Vec::new();
        for x in members.into_iter().filter(|x| *x != owner) {
            if !m.contains(&x) {
                m.push(x);
            }
        }
        group.members = m;
        let mut a: Vec<String> = Vec::new();
        for x in admins {
            if !a.contains(&x) {
                a.push(x);
            }
        }
        group.admins = a;
        group.avatar = avatar;
        group.updated_ms = incoming_ms;
    }
    if group.created_ms == 0 {
        group.created_ms = created.unwrap_or(0);
    }

    let keys_cipher = env.encrypt(&keys_json(&group.keys).to_string()).map_err(db_err)?;
    let members_json = serde_json::to_string(&group.members).unwrap_or_default();
    let admins_json = serde_json::to_string(&group.admins).unwrap_or_default();
    let now = db_time(env.now());
    let (rot, cms, ums) = (group.key_rotated_ms.to_string(), group.created_ms.to_string(), group.updated_ms.to_string());
    let avatar_s = group.avatar.clone().unwrap_or_default();
    if is_new {
        env.execute(
            "INSERT INTO dchat_groups (owner_endpoint_id, topic, gid, title, members, admins, avatar, keys, key_rotated_ms, created_ms, updated_ms, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, NULLIF(?, ''), ?, ?, ?, ?, ?, ?)",
            &[&owner, topic, &group.gid, &group.title, &members_json, &admins_json, &avatar_s, &keys_cipher, &rot, &cms, &ums, &now, &now],
        )
    } else {
        env.execute(
            "UPDATE dchat_groups SET gid = ?, title = ?, members = ?, admins = ?, avatar = NULLIF(?, ''), keys = ?, key_rotated_ms = ?, created_ms = ?, updated_ms = ?, updated_at = ?
             WHERE owner_endpoint_id = ? AND topic = ?",
            &[&group.gid, &group.title, &members_json, &admins_json, &avatar_s, &keys_cipher, &rot, &cms, &ums, &now, &owner, topic],
        )
    }
    .map_err(db_err)?;

    Ok(Response::json(&json!({ "group": group.to_client() })))
}

pub fn destroy(env: &dyn Env, locale: &str, topic: &str) -> Result<Response, ApiError> {
    let Some(owner) = owner(env) else { return Ok(daemon_down(locale)) };
    env.execute("DELETE FROM dchat_groups WHERE owner_endpoint_id = ? AND topic = ?", &[&owner, topic])
        .map_err(db_err)?;
    Ok(Response::json(&json!({ "ok": true })))
}
