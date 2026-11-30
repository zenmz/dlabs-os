//! Member-side organization mode: enroll with an organization and ask it for seats over the `dlicense-org` mailbox.

use dlabs_plugin_sdk::capabilities::{db, p2p};
use serde_json::{Value, json};

use crate::db::{now_stamp, opt_text, row_json, text};

pub const APP: &str = "dlicense-org";
pub const MSG_JOIN_REQUEST: &str = "org-join-request";
pub const MSG_LICENSE_REQUEST: &str = "org-license-request";
pub const MSG_JOIN_DECISION: &str = "org-join-decision";
pub const MSG_REQUEST_DECISION: &str = "org-request-decision";
pub const MSG_SEAT_REVOKED: &str = "org-seat-revoked";

fn text_at<'a>(body: &'a Value, key: &str) -> Option<&'a str> {
    body.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
}

fn limit(value: &str, max: usize, field: &str) -> Result<(), String> {
    if value.chars().count() > max {
        return Err(format!("The {field} field must not be greater than {max} characters."));
    }
    Ok(())
}

fn node_pubkey() -> String {
    p2p::identity()
}

/// The open membership (pending or active) and the last 50 seat requests.
pub fn status() -> Result<Value, String> {
    let membership = db::query(
        "SELECT * FROM dmarket_org_memberships WHERE status IN ('pending', 'active') ORDER BY id DESC LIMIT 1",
        &[],
    )?
    .first()
    .map(row_json);
    let requests: Vec<Value> = db::query(
        "SELECT * FROM dmarket_org_client_requests ORDER BY id DESC LIMIT 50",
        &[],
    )?
    .iter()
    .map(row_json)
    .collect();
    Ok(json!({ "membership": membership, "requests": requests }))
}

/// Leaves any open membership and asks the given organization to enroll this node.
pub fn join(body: &Value) -> Result<Value, String> {
    let org_endpoint_id = text_at(body, "org_endpoint_id")
        .ok_or_else(|| "The organization endpoint ID field is required.".to_string())?;
    limit(org_endpoint_id, 128, "organization endpoint ID")?;
    let display_name = text_at(body, "display_name")
        .ok_or_else(|| "The display name field is required.".to_string())?;
    limit(display_name, 120, "display name")?;
    let department = text_at(body, "department");
    if let Some(department) = department {
        limit(department, 80, "department")?;
    }
    let invite_token = text_at(body, "invite_token");
    if let Some(token) = invite_token {
        limit(token, 64, "invite token")?;
    }

    let member_id = format!("mem_{}", crate::submission::random_suffix());
    let node = node_pubkey();
    let now = now_stamp();
    db::execute(
        "UPDATE dmarket_org_memberships SET status = 'left', updated_at = ? WHERE status IN ('pending', 'active')",
        &[&now],
    )?;
    db::execute(
        "INSERT INTO dmarket_org_memberships \
           (org_endpoint_id, member_id, member_node_pubkey, display_name, department, status, created_at, updated_at) \
         VALUES (?, ?, ?, ?, NULLIF(?, ''), 'pending', ?, ?)",
        &[org_endpoint_id, &member_id, &node, display_name, department.unwrap_or(""), &now, &now],
    )?;

    let payload = json!({
        "member_id": member_id,
        "member_node_pubkey": node,
        "display_name": display_name,
        "department": department,
        "invite_token": invite_token,
    });
    let _ = p2p::mailbox::send_frame(org_endpoint_id, APP, MSG_JOIN_REQUEST, &format!("join_{member_id}"), &payload.to_string());

    row(&member_id).map(|row| json!({ "membership": row }))
}

/// Marks every open membership as left; the organization is not told.
pub fn leave() -> Result<Value, String> {
    db::execute(
        "UPDATE dmarket_org_memberships SET status = 'left', updated_at = ? WHERE status IN ('pending', 'active')",
        &[&now_stamp()],
    )?;
    Ok(json!({ "left": true }))
}

/// Asks the active organization for a seat on one product.
pub fn submit_request(body: &Value) -> Result<Value, String> {
    let membership = db::query(
        "SELECT * FROM dmarket_org_memberships WHERE status = 'active' ORDER BY id DESC LIMIT 1",
        &[],
    )?
    .into_iter()
    .next()
    .ok_or_else(|| "An active organization membership is required.".to_string())?;

    let product_id = text_at(body, "product_id").ok_or_else(|| "The product id field is required.".to_string())?;
    limit(product_id, 120, "product id")?;
    let request_type = text_at(body, "request_type").unwrap_or("issue");
    if !matches!(request_type, "issue" | "renew" | "migrate") {
        return Err("The request type must be one of issue, renew, migrate.".to_string());
    }
    let term_days = body.get("term_days").and_then(Value::as_i64).unwrap_or(365).clamp(1, 365);
    let justification = text_at(body, "justification");
    if let Some(justification) = justification {
        limit(justification, 500, "justification")?;
    }
    let offer_hash = text_at(body, "offer_hash");
    if let Some(offer_hash) = offer_hash {
        limit(offer_hash, 128, "offer hash")?;
    }

    let request_id = format!("req_{}", crate::submission::random_suffix());
    let org_endpoint_id = text(&membership, "org_endpoint_id");
    let member_node_pubkey = text(&membership, "member_node_pubkey");
    let now = now_stamp();
    db::execute(
        "INSERT INTO dmarket_org_client_requests \
           (request_id, org_id, org_endpoint_id, product_id, offer_hash, request_type, term_days, justification, status, \
            created_at, updated_at) \
         VALUES (?, NULLIF(?, ''), ?, ?, NULLIF(?, ''), ?, ?, NULLIF(?, ''), 'requested', ?, ?)",
        &[
            &request_id,
            &opt_text(&membership, "org_id").unwrap_or_default(),
            &org_endpoint_id,
            product_id,
            offer_hash.unwrap_or(""),
            request_type,
            &term_days.to_string(),
            justification.unwrap_or(""),
            &now,
            &now,
        ],
    )?;

    let payload = json!({
        "request_id": request_id,
        "member_node_pubkey": member_node_pubkey,
        "product_id": product_id,
        "offer_hash": offer_hash,
        "request_type": request_type,
        "term_days": term_days,
        "justification": justification,
    });
    let _ = p2p::mailbox::send_frame(&org_endpoint_id, APP, MSG_LICENSE_REQUEST, &request_id, &payload.to_string());

    let row = db::query(
        "SELECT * FROM dmarket_org_client_requests WHERE request_id = ?",
        &[&request_id],
    )?
    .first()
    .map(row_json)
    .unwrap_or(Value::Null);
    Ok(json!({ "request": row }))
}

/// The organization's answers: enrollment, seat decision, seat revocation.
pub fn ingest_frame(frame: &Value) -> Result<(), String> {
    let msg_type = frame.get("msg_type").and_then(Value::as_str).unwrap_or_default();
    let Some(payload) = frame
        .get("payload")
        .and_then(Value::as_str)
        .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
    else {
        return Ok(());
    };
    let sender = frame.get("sender").and_then(Value::as_str).unwrap_or_default();
    match msg_type {
        MSG_JOIN_DECISION => ingest_join_decision(&payload, sender),
        MSG_REQUEST_DECISION => ingest_request_decision(&payload, sender),
        MSG_SEAT_REVOKED => ingest_seat_revoked(&payload),
        _ => Ok(()),
    }
}

fn ingest_join_decision(payload: &Value, sender: &str) -> Result<(), String> {
    let Some(member_id) = payload.get("member_id").and_then(Value::as_str).filter(|id| !id.is_empty()) else {
        return Ok(());
    };
    let approved = payload.get("approved").and_then(Value::as_bool).unwrap_or(false);
    let rows = db::query("SELECT * FROM dmarket_org_memberships WHERE member_id = ?", &[member_id])?;
    let Some(membership) = rows.first() else { return Ok(()) };
    if !sender.is_empty() && sender != text(membership, "org_endpoint_id") {
        return Ok(());
    }
    let now = now_stamp();
    db::execute(
        "UPDATE dmarket_org_memberships SET org_id = NULLIF(?, ''), org_name = ?, org_pubkey = NULLIF(?, ''), \
           status = ?, enrolled_at = ?, updated_at = ? WHERE member_id = ?",
        &[
            payload.get("org_id").and_then(Value::as_str).unwrap_or(""),
            payload.get("org_name").and_then(Value::as_str).unwrap_or("Organization"),
            payload.get("org_pubkey").and_then(Value::as_str).unwrap_or(""),
            if approved { "active" } else { "rejected" },
            if approved { now.as_str() } else { "" },
            &now,
            member_id,
        ],
    )?;
    Ok(())
}

fn ingest_request_decision(payload: &Value, sender: &str) -> Result<(), String> {
    let Some(request_id) = payload.get("request_id").and_then(Value::as_str).filter(|id| !id.is_empty()) else {
        return Ok(());
    };
    let rows = db::query("SELECT * FROM dmarket_org_client_requests WHERE request_id = ?", &[request_id])?;
    let Some(request) = rows.first() else { return Ok(()) };
    if !sender.is_empty() && sender != text(request, "org_endpoint_id") {
        return Ok(());
    }
    let status = payload.get("status").and_then(Value::as_str).unwrap_or("org_approved");
    db::execute(
        "UPDATE dmarket_org_client_requests SET status = ?, review_note = NULLIF(?, ''), updated_at = ? WHERE request_id = ?",
        &[
            status,
            payload.get("note").and_then(Value::as_str).unwrap_or(""),
            &now_stamp(),
            request_id,
        ],
    )?;
    Ok(())
}

fn ingest_seat_revoked(payload: &Value) -> Result<(), String> {
    let Some(product_id) = payload.get("product_id").and_then(Value::as_str).filter(|id| !id.is_empty()) else {
        return Ok(());
    };
    db::execute(
        "UPDATE dmarket_org_client_requests SET status = 'revoked', review_note = ?, updated_at = ? \
           WHERE product_id = ? AND status = 'active'",
        &[
            payload.get("reason").and_then(Value::as_str).unwrap_or("seat_revoked"),
            &now_stamp(),
            product_id,
        ],
    )?;
    Ok(())
}

fn row(member_id: &str) -> Result<Value, String> {
    Ok(db::query("SELECT * FROM dmarket_org_memberships WHERE member_id = ?", &[member_id])?
        .first()
        .map(row_json)
        .unwrap_or(Value::Null))
}
