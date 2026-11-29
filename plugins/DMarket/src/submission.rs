//! Publisher → signer submissions: a zipped package, its manifest, and the review answer.

use dlabs_plugin_sdk::capabilities::{bus, db, files, p2p};
use serde_json::{Value, json};

pub const APP_REVIEW: &str = "dmarket-ops";
pub const MSG_SUBMISSION: &str = "app-submission";
pub const APP_PUBLISHER: &str = "dmarket-submissions";
pub const MSG_STATUS: &str = "app-submission-status";
pub const MAX_ARTIFACT_BYTES: usize = 64 * 1024 * 1024;
pub const CATEGORIES: [&str; 6] = ["development", "productivity", "communication", "utilities", "operations", "system"];
pub const LOCAL_EVENT: &str = "dmarket.local-submission-created";
pub const MAIL_EVENT: &str = "dmarket.submission-mail-received";
const FILES_SCOPE: &str = "data";

/// `SubmissionTopic::PRODUCT_ID_PATTERN`: `plugin:` or `widget:` plus a lowercase slug.
pub fn valid_product_id(value: &str) -> bool {
    let Some(slug) = value.strip_prefix("plugin:").or_else(|| value.strip_prefix("widget:")) else {
        return false;
    };
    !slug.is_empty() && value.chars().count() <= 120 && slug.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// `PackageManifest::read`: `manifest.json` at the zip root, `None` when it is missing or unreadable.
pub fn read_manifest(archive: &[u8]) -> Option<Value> {
    use std::io::Read;
    let cursor = std::io::Cursor::new(archive);
    let mut zip = zip::ZipArchive::new(cursor).ok()?;
    let mut entry = zip.by_name("manifest.json").ok()?;
    let mut text = String::new();
    entry.read_to_string(&mut text).ok()?;
    serde_json::from_str::<Value>(&text).ok().filter(Value::is_object)
}

fn now_stamp() -> String {
    crate::db::now_stamp()
}

fn random_suffix() -> String {
    // 12 lowercase letters from the clock plus a counter: unique enough for a local id, and never a security token.
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    // No process id here: `std::process::id` is unsupported inside the wasm guest.
    let mixed = nanos ^ (COUNTER.fetch_add(1, Ordering::Relaxed) << 32);
    let letters: String = (0..12)
        .map(|i| (((mixed >> (i * 5)) % 26) as u8 + b'a') as char)
        .collect();
    letters
}

/// What the publisher form sends, already validated by `validate`.
pub struct Draft {
    pub publisher_name: String,
    pub product_id: String,
    pub display_name: String,
    pub category: String,
    pub icon: String,
    pub tagline: String,
    pub description: String,
    pub price_annual_idr: i64,
    pub price_lifetime_idr: Option<i64>,
    pub min_kernel: String,
    pub target_signer_endpoint_id: Option<String>,
}

/// Field limits from `SubmissionTopic`/the controller; the first failure wins, in form order.
pub fn validate(body: &Value, manifest: &Value) -> Result<Draft, String> {
    let text = |key: &str| body.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
    let limit = |value: Option<&str>, max: usize, field: &str| -> Result<Option<String>, String> {
        match value {
            Some(v) if v.chars().count() > max => Err(format!("The {field} field must not be greater than {max} characters.")),
            other => Ok(other.map(str::to_string)),
        }
    };

    let publisher_name = limit(text("publisher_name"), 120, "publisher name")?
        .ok_or_else(|| "Store profile must be created before submitting an app.".to_string())?;
    let product_id = limit(text("product_id"), 120, "product id")?
        .ok_or_else(|| "The product id field is required.".to_string())?;
    if !valid_product_id(&product_id) {
        return Err("The product id must look like plugin:name or widget:name.".to_string());
    }
    let display_name = limit(text("display_name"), 120, "display name")?
        .or_else(|| manifest.get("name").and_then(Value::as_str).map(str::to_string))
        .or_else(|| manifest.get("slug").and_then(Value::as_str).map(str::to_string))
        .ok_or_else(|| "The display name field is required.".to_string())?;
    let manifest_description = manifest.get("description").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
    let manifest_category = manifest.get("category").and_then(Value::as_str).unwrap_or_default();
    let raw_category = text("category").unwrap_or(manifest_category);
    let category = if CATEGORIES.contains(&raw_category) { raw_category.to_string() } else { "utilities".to_string() };
    let icon = limit(text("icon"), 60, "icon")?
        .or_else(|| manifest.get("icon").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_else(|| "package".to_string());
    let tagline = limit(text("tagline"), 200, "tagline")?
        .or_else(|| manifest_description.map(|d| d.chars().take(180).collect::<String>()))
        .unwrap_or_else(|| display_name.chars().take(180).collect());
    let description = limit(text("description"), 4000, "description")?
        .or_else(|| manifest_description.map(str::to_string))
        .unwrap_or_else(|| display_name.clone());
    let price_annual_idr = body
        .get("price_annual_idr")
        .and_then(Value::as_i64)
        .ok_or_else(|| "The price annual idr field is required.".to_string())?;
    if !(0..=100_000_000).contains(&price_annual_idr) {
        return Err("The price annual idr must be between 0 and 100000000.".to_string());
    }
    let price_lifetime_idr = match body.get("price_lifetime_idr") {
        None | Some(Value::Null) => None,
        Some(value) => {
            let amount = value.as_i64().ok_or_else(|| "The price lifetime idr must be an integer.".to_string())?;
            if !(0..=500_000_000).contains(&amount) {
                return Err("The price lifetime idr must be between 0 and 500000000.".to_string());
            }
            Some(amount)
        }
    };
    let min_kernel = limit(text("min_kernel"), 32, "min kernel")?
        .or_else(|| manifest.pointer("/compat/min_kernel").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_else(|| "1.3.0".to_string());
    let target = body.get("target_signer_endpoint_id").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
    if let Some(target) = target
        && !crate::storefront::is_sha256(target)
    {
        return Err("The target signer endpoint id must be 64 lowercase hex characters.".to_string());
    }
    let own = p2p::identity();
    let target_signer_endpoint_id = target.filter(|target| *target != own).map(str::to_string);

    Ok(Draft {
        publisher_name,
        product_id,
        display_name,
        category,
        icon,
        tagline,
        description,
        price_annual_idr,
        price_lifetime_idr,
        min_kernel,
        target_signer_endpoint_id,
    })
}

/// Copies the archive into this package's data dir and returns `(path, sha256, size)`.
pub fn store_artifact(archive: &[u8]) -> Result<(String, String, i64), String> {
    let sha = dlabs_licensing::canonical::Canonical::sha256_hex(archive);
    let path = format!("dmarket/submissions/{sha}.zip");
    files::write(FILES_SCOPE, &path, archive)?;
    Ok((path, sha, archive.len() as i64))
}

/// Creates the row, then either announces it locally or sends it to the signer over the mailbox.
pub fn create(draft: Draft, archive: &[u8]) -> Result<Value, String> {
    let (artifact_path, artifact_sha256, artifact_size) = store_artifact(archive)?;
    let submission_id = format!("sub-{}", random_suffix());
    let payload = json!({
        "submission_id": submission_id,
        "publisher_name": draft.publisher_name,
        "product_id": draft.product_id,
        "display_name": draft.display_name,
        "category": draft.category,
        "icon": draft.icon,
        "tagline": draft.tagline,
        "description": draft.description,
        "price_annual_idr": draft.price_annual_idr,
        "price_lifetime_idr": draft.price_lifetime_idr,
        "min_kernel": draft.min_kernel,
        "artifact_sha256": artifact_sha256,
        "artifact_size": artifact_size,
    });
    let now = now_stamp();
    db::execute(
        "INSERT INTO dmarket_outbound_submissions \
           (submission_id, target_signer_endpoint_id, product_id, display_name, payload_json, artifact_path, \
            artifact_sha256, artifact_size, status, delivery, created_at, updated_at) \
         VALUES (?, NULLIF(?, ''), ?, ?, ?, ?, ?, ?, 'pending_review', 'local', ?, ?)",
        &[
            &submission_id,
            draft.target_signer_endpoint_id.as_deref().unwrap_or(""),
            &draft.product_id,
            &draft.display_name,
            &payload.to_string(),
            &artifact_path,
            &artifact_sha256,
            &artifact_size.to_string(),
            &now,
            &now,
        ],
    )?;

    let row = find(&submission_id)?.ok_or_else(|| "submission row vanished".to_string())?;
    if draft.target_signer_endpoint_id.is_none() {
        let _ = bus::publish_json(LOCAL_EVENT, &row);
        return Ok(row);
    }
    match deliver(&submission_id) {
        Ok(row) => Ok(row),
        // A failed delivery is a stored fact, not an HTTP failure: the publisher may resend. The answer
        // says why, so the form can show it instead of a silent "failed".
        Err(error) => {
            let mut row = find(&submission_id)?.ok_or_else(|| "submission row vanished".to_string())?;
            row["delivery_error"] = json!(error);
            Ok(row)
        }
    }
}

/// Sends the zip as a pinned blob and the payload as a mailbox frame; records the outcome.
pub fn deliver(submission_id: &str) -> Result<Value, String> {
    // The artifact path is internal: read it here rather than widen the API shape.
    let Some(row) = db::query(
        "SELECT target_signer_endpoint_id, artifact_path, payload_json FROM dmarket_outbound_submissions WHERE submission_id = ?",
        &[submission_id],
    )?
    .into_iter()
    .next()
    else {
        return Err("Submission not found.".to_string());
    };
    let target = crate::db::opt_text(&row, "target_signer_endpoint_id").unwrap_or_default();
    if target.is_empty() {
        return Err("This submission is reviewed on this node; there is nothing to resend.".to_string());
    }
    let path = crate::db::opt_text(&row, "artifact_path").unwrap_or_default();
    let payload = crate::db::json(&row, "payload_json");
    let sent = (|| -> Result<(), String> {
        let archive = files::read(FILES_SCOPE, &path)?;
        // The zip is too big for a mailbox frame, so it travels as a blob the signer pulls.
        p2p::blob::put(&archive, "application/zip")?;
        p2p::mailbox::send_frame(&target, APP_REVIEW, MSG_SUBMISSION, submission_id, &payload.to_string())
    })();
    let delivery = if sent.is_ok() { "sent" } else { "failed" };
    update_delivery(submission_id, delivery)?;
    let row = find(submission_id)?.ok_or_else(|| "submission row vanished".to_string())?;
    match sent {
        Ok(()) => Ok(row),
        Err(error) => Err(error),
    }
}

fn update_delivery(submission_id: &str, delivery: &str) -> Result<(), String> {
    db::execute(
        "UPDATE dmarket_outbound_submissions SET delivery = ?, updated_at = ? WHERE submission_id = ?",
        &[delivery, &now_stamp(), submission_id],
    )?;
    Ok(())
}

/// One submission as the API answers it: the payload fields plus the review state.
pub fn find(submission_id: &str) -> Result<Option<Value>, String> {
    Ok(list_rows(
        "SELECT payload_json, target_signer_endpoint_id, status, delivery, reviewer_note, reviewed_at, created_at \
           FROM dmarket_outbound_submissions WHERE submission_id = ?",
        &[submission_id],
    )?
    .into_iter()
    .next())
}

/// Newest first, as the Submit page lists them.
pub fn list() -> Result<Vec<Value>, String> {
    list_rows(
        "SELECT payload_json, target_signer_endpoint_id, status, delivery, reviewer_note, reviewed_at, created_at \
           FROM dmarket_outbound_submissions ORDER BY id DESC",
        &[],
    )
}

fn list_rows(sql: &str, params: &[&str]) -> Result<Vec<Value>, String> {
    Ok(db::query(sql, params)?
        .iter()
        .map(|row| {
            let mut value = crate::db::json(row, "payload_json");
            for key in ["target_signer_endpoint_id", "status", "delivery", "reviewer_note", "reviewed_at", "created_at"] {
                value[key] = json!(crate::db::opt_text(row, key));
            }
            value
        })
        .collect())
}

/// A signer received a submission for review: hand it to whoever listens on this node.
pub fn ingest_mail_received(frame: &Value) -> Result<(), String> {
    let sender = frame.get("sender").and_then(Value::as_str).unwrap_or_default();
    if !crate::storefront::is_sha256(sender) {
        return Ok(());
    }
    let payload = frame.get("payload").and_then(Value::as_str).and_then(|p| serde_json::from_str::<Value>(p).ok());
    let _ = bus::publish_json(MAIL_EVENT, &json!({ "payload": payload.unwrap_or(Value::Null), "sender": sender }));
    Ok(())
}

/// The signer's answer about one of our submissions; only the targeted signer may change the row.
pub fn ingest_status(frame: &Value) -> Result<(), String> {
    let sender = frame.get("sender").and_then(Value::as_str).unwrap_or_default();
    if !crate::storefront::is_sha256(sender) {
        return Ok(());
    }
    let Some(payload) = frame
        .get("payload")
        .and_then(Value::as_str)
        .and_then(|p| serde_json::from_str::<Value>(p).ok())
    else {
        return Ok(());
    };
    let Some(submission_id) = payload.get("submission_id").and_then(Value::as_str).filter(|id| !id.is_empty()) else {
        return Ok(());
    };
    let Some(status) = payload
        .get("status")
        .and_then(Value::as_str)
        .filter(|s| matches!(*s, "changes_requested" | "rejected" | "published"))
    else {
        return Ok(());
    };
    let note: String = payload
        .get("reviewer_note")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .chars()
        .take(1000)
        .collect();
    let now = now_stamp();
    db::execute(
        "UPDATE dmarket_outbound_submissions SET status = ?, reviewer_note = ?, reviewed_at = ?, updated_at = ? \
          WHERE submission_id = ? AND target_signer_endpoint_id = ?",
        &[status, &note, &now, &now, submission_id, sender],
    )?;
    let _ = bus::publish_json(LOCAL_EVENT, &json!({ "submission_id": submission_id, "status": status }));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn product_ids_follow_the_upstream_pattern() {
        assert!(valid_product_id("plugin:dnote"));
        assert!(valid_product_id("widget:ai-chat-2"));
        assert!(!valid_product_id("plugin:"));
        assert!(!valid_product_id("Plugin:dnote"));
        assert!(!valid_product_id("plugin:dnote/../x"));
        assert!(!valid_product_id("dlabsos-core"));
    }

    #[test]
    fn a_zip_without_a_root_manifest_is_refused() {
        let mut cursor = std::io::Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut cursor);
            zip.start_file("nested/manifest.json", zip::write::SimpleFileOptions::default()).unwrap();
            std::io::Write::write_all(&mut zip, b"{\"slug\":\"x\"}").unwrap();
            zip.finish().unwrap();
        }
        assert!(read_manifest(cursor.get_ref()).is_none(), "only the root manifest counts");

        let mut cursor = std::io::Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut cursor);
            zip.start_file("manifest.json", zip::write::SimpleFileOptions::default()).unwrap();
            std::io::Write::write_all(&mut zip, b"{\"slug\":\"x\",\"name\":\"X\"}").unwrap();
            zip.finish().unwrap();
        }
        assert_eq!(read_manifest(cursor.get_ref()).unwrap()["slug"], "x");
    }

    #[test]
    fn the_generated_ids_are_twelve_lowercase_letters() {
        let id = random_suffix();
        assert_eq!(id.len(), 12);
        assert!(id.bytes().all(|b| b.is_ascii_lowercase()));
        assert_ne!(id, random_suffix());
    }
}
