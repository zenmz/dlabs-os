//! Store-side telemetry: install reports, sanitized error bursts, and real-buyer ratings.

use dlabs_licensing::canonical::CanonicalError;
use dlabs_licensing::domain_separation::{OBJECT_BUYER_RATING, SCHEMA_VERSION};
use dlabs_licensing::signed_struct::SignedStruct;
use dlabs_plugin_sdk::capabilities::db;
use serde_json::{Value, json};

use crate::wire::Fields;

/// Same window as upstream: one reported burst per buyer and fingerprint per five minutes.
pub const ERROR_DEDUP_WINDOW_SECONDS: i64 = 300;
pub const MAX_MESSAGE_BYTES: usize = 1024;
pub const MAX_FRAMES: usize = 30;

/// Strips home paths, bearer tokens and env-like secrets before a report leaves a buyer node.
pub fn sanitize_text(text: &str) -> String {
    let mut clean = text.to_string();
    // `/Users/<name>`, `/home/<name>` and `C:\\Users\\<name>` keep the family, lose the person.
    for root in ["/Users/", "/home/", "\\Users\\"] {
        clean = replace_after(&clean, root);
    }
    clean = redact_secret(&clean, "Bearer ", &[' ', ',', ';']);
    for key in ["APP_KEY", "DB_PASSWORD", "PASSPHRASE", "SECRET", "TOKEN", "API_KEY"] {
        clean = redact_after_key(&clean, key);
    }
    truncate_bytes(&clean, MAX_MESSAGE_BYTES)
}

fn replace_after(text: &str, root: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(index) = rest.find(root) {
        let (before, after_root) = rest.split_at(index + root.len());
        out.push_str(before);
        // Drop the user segment up to the next separator.
        let end = after_root.find(['/', '\\', ' ', ':', ',', ';']).unwrap_or(after_root.len());
        out.push_str("<user>");
        rest = &after_root[end..];
    }
    out.push_str(rest);
    out
}

fn redact_secret(text: &str, prefix: &str, stop: &[char]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(index) = rest.find(prefix) {
        let keep = index + prefix.len();
        out.push_str(&rest[..keep]);
        let after = &rest[keep..];
        let end = after.find(stop).unwrap_or(after.len());
        out.push_str("[REDACTED]");
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

fn redact_after_key(text: &str, key: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(index) = rest.find(key) {
        let after_key = &rest[index + key.len()..];
        // Only a `KEY=value` / `KEY: value` assignment carries a secret.
        let trimmed = after_key.trim_start();
        let Some(suffix) = trimmed.strip_prefix(['=', ':']) else {
            out.push_str(&rest[..index + key.len()]);
            rest = after_key;
            continue;
        };
        out.push_str(&rest[..index + key.len()]);
        out.push_str(&trimmed[..trimmed.len() - suffix.len()]);
        let value_start = suffix.trim_start();
        let end = value_start.find([' ', ',', ';']).unwrap_or(value_start.len());
        out.push_str("[REDACTED]");
        rest = &value_start[end..];
    }
    out.push_str(rest);
    out
}

fn truncate_bytes(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let mut end = max;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_string()
}

/// Home paths and secrets in each stack frame, at most `MAX_FRAMES` frames.
pub fn sanitize_frames(frames: &[String]) -> Vec<String> {
    frames.iter().take(MAX_FRAMES).map(|frame| sanitize_text(frame)).collect()
}

/// `ErrorReport::fingerprintFor`: product, runtime, class and the frame shape without numbers.
pub fn fingerprint_for(product_id: &str, runtime: &str, error_class: &str, frames: &[String]) -> String {
    // Sanitize first (so two users on one host share a fingerprint), then drop numbers (line/column).
    let shape: Vec<String> = frames
        .iter()
        .take(MAX_FRAMES)
        .map(|frame| sanitize_text(frame).chars().filter(|c| !c.is_ascii_digit()).collect::<String>())
        .collect();
    dlabs_licensing::canonical::Canonical::sha256_hex(format!("{product_id}|{runtime}|{error_class}|{}", shape.join("\n")).as_bytes())
}

fn now_stamp() -> String {
    crate::db::now_stamp()
}

fn signature_valid<T: SignedStruct>(object: &T, signature: &str, public_key: &str) -> bool {
    object.signature_valid_for(signature, public_key)
}

// ==========================================
// INSTALL REPORT
// ==========================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallReport {
    pub network_id: String,
    pub report_id: String,
    pub order_id: Option<String>,
    pub store_pubkey: String,
    pub product_id: String,
    pub version: String,
    pub status: String,
    pub os: Option<String>,
    pub dlabsos_version: Option<String>,
    pub error_code: Option<String>,
    pub error_detail: Option<String>,
    pub reported_at: i64,
    pub buyer_node_pubkey: String,
}

impl SignedStruct for InstallReport {
    fn object_type(&self) -> &'static str {
        "install-report"
    }

    fn payload(&self) -> Result<Value, CanonicalError> {
        Ok(json!({
            "schema_version": SCHEMA_VERSION,
            "network_id": self.network_id,
            "report_id": self.report_id,
            "order_id": self.order_id,
            "store_pubkey": self.store_pubkey,
            "product_id": self.product_id,
            "version": self.version,
            "status": self.status,
            "os": self.os,
            "dlabsos_version": self.dlabsos_version,
            "error_code": self.error_code,
            "error_detail": self.error_detail,
            "reported_at": self.reported_at,
            "buyer_node_pubkey": self.buyer_node_pubkey,
        }))
    }
}

impl InstallReport {
    pub fn from_array(data: &Value) -> Result<Self, String> {
        let f = Fields(data);
        Ok(Self {
            network_id: f.string("network_id")?,
            report_id: f.string("report_id")?,
            order_id: f.opt_string("order_id")?,
            store_pubkey: f.string("store_pubkey")?,
            product_id: f.string("product_id")?,
            version: f.string("version")?,
            status: f.string("status")?,
            os: f.opt_string("os")?,
            dlabsos_version: f.opt_string("dlabsos_version")?,
            error_code: f.opt_string("error_code")?,
            error_detail: f.opt_string("error_detail")?,
            reported_at: f.int("reported_at")?,
            buyer_node_pubkey: f.string("buyer_node_pubkey")?,
        })
    }
}

// ==========================================
// ERROR REPORT
// ==========================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorReport {
    pub network_id: String,
    pub report_id: String,
    pub store_pubkey: String,
    pub product_id: String,
    pub version: String,
    pub runtime: Option<String>,
    pub error_class: String,
    pub message: String,
    pub sanitized_stack_trace: Vec<String>,
    pub fingerprint: String,
    pub buyer_node_pubkey: String,
    pub occurred_at: i64,
}

impl SignedStruct for ErrorReport {
    fn object_type(&self) -> &'static str {
        "error-report"
    }

    fn payload(&self) -> Result<Value, CanonicalError> {
        Ok(json!({
            "schema_version": SCHEMA_VERSION,
            "network_id": self.network_id,
            "report_id": self.report_id,
            "store_pubkey": self.store_pubkey,
            "product_id": self.product_id,
            "version": self.version,
            "runtime": self.runtime,
            "error_class": self.error_class,
            "message": self.message,
            "sanitized_stack_trace": self.sanitized_stack_trace,
            "fingerprint": self.fingerprint,
            "buyer_node_pubkey": self.buyer_node_pubkey,
            "occurred_at": self.occurred_at,
        }))
    }
}

impl ErrorReport {
    pub fn from_array(data: &Value) -> Result<Self, String> {
        let f = Fields(data);
        Ok(Self {
            network_id: f.string("network_id")?,
            report_id: f.string("report_id")?,
            store_pubkey: f.string("store_pubkey")?,
            product_id: f.string("product_id")?,
            version: f.string("version")?,
            runtime: f.opt_string("runtime")?,
            error_class: f.string("error_class")?,
            message: f.string("message")?,
            sanitized_stack_trace: f.strings("sanitized_stack_trace").unwrap_or_default(),
            fingerprint: f.string("fingerprint")?,
            buyer_node_pubkey: f.string("buyer_node_pubkey")?,
            occurred_at: f.int("occurred_at")?,
        })
    }
}

// ==========================================
// INGEST + AGGREGATION
// ==========================================

/// Only the store the report names may keep it, and the report must be signed by the buyer it names.
pub fn ingest_install(report: &InstallReport, signature: &str, expected_store_pubkey: &str) -> Result<bool, String> {
    if report.store_pubkey != expected_store_pubkey {
        return Ok(false);
    }
    if !signature_valid(report, signature, &report.buyer_node_pubkey) {
        return Err("Invalid InstallReport signature.".to_string());
    }
    let stamp = now_stamp();
    db::execute(
        "INSERT OR REPLACE INTO dmarket_install_reports \
           (report_id, order_id, store_pubkey, product_id, version, status, os, dlabsos_version, error_code, error_detail, \
            buyer_node_pubkey, reported_at, created_at, updated_at) \
         VALUES (?, NULLIF(?, ''), ?, ?, ?, ?, NULLIF(?, ''), NULLIF(?, ''), NULLIF(?, ''), NULLIF(?, ''), ?, ?, ?, ?)",
        &[
            &report.report_id,
            report.order_id.as_deref().unwrap_or(""),
            &report.store_pubkey,
            &report.product_id,
            &report.version,
            &report.status,
            report.os.as_deref().unwrap_or(""),
            report.dlabsos_version.as_deref().unwrap_or(""),
            report.error_code.as_deref().unwrap_or(""),
            report.error_detail.as_deref().unwrap_or(""),
            &report.buyer_node_pubkey,
            &report.reported_at.to_string(),
            &stamp,
            &stamp,
        ],
    )?;
    Ok(true)
}

/// Stores an error burst once per buyer and fingerprint per window; `false` means it was a duplicate burst.
pub fn ingest_error(report: &ErrorReport, signature: &str, expected_store_pubkey: &str) -> Result<bool, String> {
    if report.store_pubkey != expected_store_pubkey {
        return Ok(false);
    }
    if !signature_valid(report, signature, &report.buyer_node_pubkey) {
        return Err("Invalid ErrorReport signature.".to_string());
    }
    let recent = crate::db::count(
        "SELECT COUNT(*) FROM dmarket_error_reports \
          WHERE buyer_node_pubkey = ? AND fingerprint = ? AND occurred_at >= ?",
        &[
            &report.buyer_node_pubkey,
            &report.fingerprint,
            &(report.occurred_at - ERROR_DEDUP_WINDOW_SECONDS).to_string(),
        ],
    )?;
    if recent > 0 {
        return Ok(false);
    }
    let stamp = now_stamp();
    db::execute(
        "INSERT OR REPLACE INTO dmarket_error_reports \
           (report_id, store_pubkey, product_id, version, runtime, error_class, message, sanitized_stack_trace, fingerprint, \
            buyer_node_pubkey, occurred_at, created_at, updated_at) \
         VALUES (?, ?, ?, ?, NULLIF(?, ''), ?, ?, ?, ?, ?, ?, ?, ?)",
        &[
            &report.report_id,
            &report.store_pubkey,
            &report.product_id,
            &report.version,
            report.runtime.as_deref().unwrap_or(""),
            &report.error_class,
            &sanitize_text(&report.message),
            &json!(sanitize_frames(&report.sanitized_stack_trace)).to_string(),
            &report.fingerprint,
            &report.buyer_node_pubkey,
            &report.occurred_at.to_string(),
            &stamp,
            &stamp,
        ],
    )?;
    Ok(true)
}

/// One row per fingerprint, newest burst kept: what the Developer Console shows.
pub fn grouped_errors(store_pubkey: &str, product_id: &str) -> Result<Vec<Value>, String> {
    Ok(db::query(
        "SELECT fingerprint, version, runtime, error_class, MAX(message) AS message, COUNT(*) AS occurrences, \
                COUNT(DISTINCT buyer_node_pubkey) AS affected_devices, MAX(occurred_at) AS last_seen \
           FROM dmarket_error_reports WHERE store_pubkey = ? AND product_id = ? \
          GROUP BY fingerprint, version, runtime, error_class ORDER BY occurrences DESC",
        &[store_pubkey, product_id],
    )?
    .iter()
    .map(|row| {
        json!({
            "fingerprint": crate::db::text(row, "fingerprint"),
            "version": crate::db::text(row, "version"),
            "runtime": crate::db::opt_text(row, "runtime"),
            "error_class": crate::db::text(row, "error_class"),
            "message": crate::db::text(row, "message"),
            "occurrences": crate::db::int(row, "occurrences"),
            "affected_devices": crate::db::int(row, "affected_devices"),
            "last_seen": crate::db::int(row, "last_seen"),
        })
    })
    .collect())
}

/// Installs per status for one product of this store.
pub fn install_summary(store_pubkey: &str, product_id: &str) -> Result<Value, String> {
    let rows = db::query(
        "SELECT status, COUNT(*) AS total FROM dmarket_install_reports WHERE store_pubkey = ? AND product_id = ? GROUP BY status",
        &[store_pubkey, product_id],
    )?;
    let mut summary = serde_json::Map::new();
    for row in rows {
        summary.insert(crate::db::text(&row, "status"), json!(crate::db::int(&row, "total")));
    }
    Ok(Value::Object(summary))
}

// ==========================================
// BUYER RATING
// ==========================================

/// Signed real-buyer rating bound to a license this node can see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuyerRating {
    pub network_id: String,
    pub rating_id: String,
    pub product_id: String,
    pub store_pubkey: String,
    pub license_id: String,
    pub buyer_node_pubkey: String,
    pub stars: i64,
    pub comment: Option<String>,
    pub rated_at: i64,
}

impl SignedStruct for BuyerRating {
    fn object_type(&self) -> &'static str {
        OBJECT_BUYER_RATING
    }

    fn payload(&self) -> Result<Value, CanonicalError> {
        Ok(json!({
            "schema_version": SCHEMA_VERSION,
            "network_id": self.network_id,
            "rating_id": self.rating_id,
            "product_id": self.product_id,
            "store_pubkey": self.store_pubkey,
            "license_id": self.license_id,
            "buyer_node_pubkey": self.buyer_node_pubkey,
            "stars": self.stars,
            "comment": self.comment,
            "rated_at": self.rated_at,
        }))
    }
}

impl BuyerRating {
    pub fn from_array(data: &Value) -> Result<Self, String> {
        let f = Fields(data);
        let stars = f.int("stars")?;
        if !(1..=5).contains(&stars) {
            return Err("Rating stars must be between 1 and 5.".to_string());
        }
        Ok(Self {
            network_id: f.string("network_id")?,
            rating_id: f.string("rating_id")?,
            product_id: f.string("product_id")?,
            store_pubkey: f.string("store_pubkey")?,
            license_id: f.string("license_id")?,
            buyer_node_pubkey: f.string("buyer_node_pubkey")?,
            stars,
            comment: f.opt_string("comment")?,
            rated_at: f.int("rated_at")?,
        })
    }
}

/// Only a real buyer whose license is in this node's entitlement cache may rate the product.
pub fn ingest_rating(rating: &BuyerRating, signature: &str) -> Result<(), String> {
    if !signature_valid(rating, signature, &rating.buyer_node_pubkey) {
        return Err("Invalid BuyerRating signature.".to_string());
    }
    if !license_known(&rating.license_id)? {
        return Err(format!("Cannot publish rating: license {} not found in the license store.", rating.license_id));
    }
    let mut value = rating.payload().map_err(|e: CanonicalError| e.to_string())?;
    value["signature"] = json!(signature);
    let stamp = now_stamp();
    db::execute(
        "INSERT OR REPLACE INTO dmarket_product_ratings \
           (license_id, rating_id, product_id, store_pubkey, buyer_node_pubkey, stars, comment, rated_at, rating_json, created_at, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?, NULLIF(?, ''), ?, ?, ?, ?)",
        &[
            &rating.license_id,
            &rating.rating_id,
            &rating.product_id,
            &rating.store_pubkey,
            &rating.buyer_node_pubkey,
            &rating.stars.to_string(),
            rating.comment.as_deref().unwrap_or(""),
            &rating.rated_at.to_string(),
            &value.to_string(),
            &stamp,
            &stamp,
        ],
    )?;
    Ok(())
}

fn license_known(license_id: &str) -> Result<bool, String> {
    let overview = dlabs_plugin_sdk::capabilities::licensing::overview()?;
    Ok(overview
        .get("licenses")
        .and_then(Value::as_array)
        .is_some_and(|licenses| licenses.iter().any(|license| license.get("license_id").and_then(Value::as_str) == Some(license_id))))
}

/// Average stars and count for one product.
pub fn rating_summary(product_id: &str) -> Result<Value, String> {
    let rows = db::query(
        "SELECT AVG(stars) AS avg_stars, COUNT(*) AS total FROM dmarket_product_ratings WHERE product_id = ?",
        &[product_id],
    )?;
    let (count, average) = match rows.first() {
        Some(row) => (
            crate::db::int(row, "total"),
            row.get("avg_stars").and_then(|raw| raw.parse::<f64>().ok()),
        ),
        None => (0, None),
    };
    let average = average.filter(|_| count > 0);
    Ok(json!({ "average": average.map(|a| (a * 100.0).round() / 100.0), "count": count }))
}

/// Buyer side: build and sign an install report with this node's `buyer` key.
pub fn sign_install_report(key: &crate::order::SigningKey, report: InstallReport) -> Result<Value, String> {
    let signature = report.sign_with(&key.seed_hex).map_err(|e| e.to_string())?;
    let mut value = report.payload().map_err(|e| e.to_string())?;
    value["signature"] = json!(signature);
    Ok(value)
}

/// Buyer side: build and sign an error report; the text is sanitized here, before it leaves.
pub fn sign_error_report(key: &crate::order::SigningKey, report: ErrorReport) -> Result<Value, String> {
    let mut sanitized = report;
    sanitized.message = sanitize_text(&sanitized.message);
    sanitized.sanitized_stack_trace = sanitize_frames(&sanitized.sanitized_stack_trace);
    let signature = sanitized.sign_with(&key.seed_hex).map_err(|e| e.to_string())?;
    let mut value = sanitized.payload().map_err(|e| e.to_string())?;
    value["signature"] = json!(signature);
    Ok(value)
}

/// Buyer side: sign a rating bound to a license this node holds.
pub fn sign_rating(key: &crate::order::SigningKey, rating: &BuyerRating) -> Result<Value, String> {
    let signature = rating.sign_with(&key.seed_hex).map_err(|e| e.to_string())?;
    let mut value = rating.payload().map_err(|e| e.to_string())?;
    value["signature"] = json!(signature);
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_paths_and_secrets_never_survive_the_sanitizer() {
        let raw = "Error in /Users/alice/projects/app.php: APP_KEY=base64:secret123 Bearer abc.def.ghi";
        let clean = sanitize_text(raw);
        assert!(!clean.contains("alice"), "{clean}");
        assert!(!clean.contains("secret123"), "{clean}");
        assert!(!clean.contains("abc.def.ghi"), "{clean}");
        assert!(clean.contains("/Users/<user>"), "{clean}");
        assert_eq!(clean.matches("[REDACTED]").count(), 2, "{clean}");
    }

    #[test]
    fn windows_home_paths_and_home_slash_home_are_covered() {
        let clean = sanitize_text("at /home/bob/site and C:\\Users\\bob\\x.php");
        assert!(!clean.contains("bob"), "{clean}");
    }

    #[test]
    fn a_plain_key_name_without_a_value_is_left_alone() {
        let text = "the TOKEN field is required";
        assert_eq!(sanitize_text(text), text);
    }

    #[test]
    fn long_messages_are_cut_at_the_byte_limit() {
        let long = "x".repeat(MAX_MESSAGE_BYTES + 50);
        assert_eq!(sanitize_text(&long).len(), MAX_MESSAGE_BYTES);
    }

    #[test]
    fn the_fingerprint_ignores_numbers_in_the_frames() {
        let a = fingerprint_for("p", "php", "E", &["at /Users/a/x.php:10".into()]);
        let b = fingerprint_for("p", "php", "E", &["at /Users/b/x.php:99".into()]);
        assert_eq!(a, b, "same shape, same fingerprint");
    }
}
