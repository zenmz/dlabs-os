//! Reseller and influencer mode: agreements over the `dmarket-reseller` mailbox, dynamic quotas, and settled sales.

use dlabs_plugin_sdk::capabilities::{db, licensing, p2p};
use dlabs_plugin_sdk::capabilities::db::DbRow;
use serde_json::{Value, json};

use crate::db::{int, now_stamp, opt_int, opt_text, placeholders, text};

pub const APP: &str = "dmarket-reseller";
pub const MSG_APPLY: &str = "reseller-apply";
pub const MSG_DECISION: &str = "reseller-decision";
pub const MSG_COUNTER_ACCEPT: &str = "reseller-counter-accept";
pub const MSG_QUOTA_UPDATE: &str = "reseller-quota-update";
pub const MSG_SALE_REQUEST: &str = "reseller-sale-request";
pub const MSG_SALE_SETTLED: &str = "reseller-sale-settled";

const ROLES: [&str; 2] = ["reseller", "influencer"];
const MODES: [&str; 3] = ["prepaid", "consignment", "free_grant"];
const COMMISSION_TYPES: [&str; 2] = ["percent", "fixed"];

fn text_at<'a>(body: &'a Value, key: &str) -> Option<&'a str> {
    body.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
}

fn limit(value: &str, max: usize, field: &str) -> Result<(), String> {
    if value.chars().count() > max {
        return Err(format!("The {field} field must not be greater than {max} characters."));
    }
    Ok(())
}

fn endpoint() -> String {
    p2p::identity()
}

fn number(row: &DbRow, column: &str) -> Value {
    json!(int(row, column))
}

fn optional_number(row: &DbRow, column: &str) -> Value {
    match opt_int(row, column) {
        Some(value) => json!(value),
        None => Value::Null,
    }
}

fn agreement_json(row: &DbRow) -> Value {
    json!({
        "id": number(row, "id"),
        "agreement_id": text(row, "agreement_id"),
        "reseller_node_pubkey": text(row, "reseller_node_pubkey"),
        "reseller_endpoint_id": text(row, "reseller_endpoint_id"),
        "reseller_name": text(row, "reseller_name"),
        "target_store_pubkey": text(row, "target_store_pubkey"),
        "target_endpoint_id": text(row, "target_endpoint_id"),
        "target_name": text(row, "target_name"),
        "role": text(row, "role"),
        "settlement_mode": text(row, "settlement_mode"),
        "commission_type": text(row, "commission_type"),
        "commission_value": number(row, "commission_value"),
        "proposed_by": text(row, "proposed_by"),
        "dynamic_quota": optional_number(row, "dynamic_quota"),
        "used_quota": number(row, "used_quota"),
        "product_scope_json": crate::db::json(row, "product_scope_json"),
        "reseller_cert_id": opt_text(row, "reseller_cert_id"),
        "status": text(row, "status"),
        "terms_note": opt_text(row, "terms_note"),
        "created_at": opt_text(row, "created_at"),
        "updated_at": opt_text(row, "updated_at"),
    })
}

fn sale_json(row: &DbRow) -> Value {
    json!({
        "id": number(row, "id"),
        "sale_id": text(row, "sale_id"),
        "agreement_id": text(row, "agreement_id"),
        "order_id": opt_text(row, "order_id"),
        "buyer_node_pubkey": text(row, "buyer_node_pubkey"),
        "product_id": text(row, "product_id"),
        "license_id": opt_text(row, "license_id"),
        "gross_amount_minor": number(row, "gross_amount_minor"),
        "reseller_share_minor": number(row, "reseller_share_minor"),
        "store_share_minor": number(row, "store_share_minor"),
        "settlement_status": text(row, "settlement_status"),
        "created_at": opt_text(row, "created_at"),
        "updated_at": opt_text(row, "updated_at"),
    })
}

fn policy_json(row: &DbRow) -> Value {
    json!({
        "id": number(row, "id"),
        "store_pubkey": text(row, "store_pubkey"),
        "open_for_reseller": int(row, "open_for_reseller") != 0,
        "auto_approve": int(row, "auto_approve") != 0,
        "default_settlement_mode": text(row, "default_settlement_mode"),
        "default_commission_type": text(row, "default_commission_type"),
        "default_commission_value": number(row, "default_commission_value"),
        "default_quota_limit": optional_number(row, "default_quota_limit"),
        "created_at": opt_text(row, "created_at"),
        "updated_at": opt_text(row, "updated_at"),
    })
}

/// Both sides of every agreement this node is part of, the sales they produced, and the store policy.
pub fn overview() -> Result<Value, String> {
    let node = endpoint();
    let my = db::query(
        "SELECT * FROM dmarket_reseller_agreements WHERE reseller_node_pubkey = ? OR reseller_endpoint_id = ? \
           ORDER BY id DESC",
        &[&node, &node],
    )?;
    let store = db::query(
        "SELECT * FROM dmarket_reseller_agreements WHERE target_store_pubkey = ? OR target_endpoint_id = ? \
           ORDER BY id DESC",
        &[&node, &node],
    )?;

    let mut ids: Vec<String> = my.iter().chain(store.iter()).map(|row| text(row, "agreement_id")).collect();
    ids.sort();
    ids.dedup();
    let sales: Vec<Value> = if ids.is_empty() {
        Vec::new()
    } else {
        let placeholders = placeholders(ids.len());
        let params: Vec<&str> = ids.iter().map(String::as_str).collect();
        db::query(
            &format!("SELECT * FROM dmarket_reseller_sales WHERE agreement_id IN ({placeholders}) ORDER BY id DESC LIMIT 100"),
            &params,
        )?
        .iter()
        .map(sale_json)
        .collect()
    };

    let local_reseller_certs: Vec<Value> = {
        let mut seen: Vec<String> = Vec::new();
        let mut certs = Vec::new();
        for row in &my {
            let Some(cert_id) = opt_text(row, "reseller_cert_id") else { continue };
            if seen.contains(&cert_id) {
                continue;
            }
            seen.push(cert_id.clone());
            if let Ok(Some(cert)) = licensing::resolve_cert(&cert_id) {
                certs.push(json!({ "cert_id": cert_id, "cert": cert }));
            }
        }
        certs
    };

    let policy = db::query(
        "SELECT * FROM dmarket_reseller_store_policies WHERE store_pubkey IN (?, ?) LIMIT 1",
        &[&node, &node],
    )?
    .first()
    .map(policy_json);

    Ok(json!({
        "node_pubkey": node,
        "endpoint_id": node,
        "local_reseller_certs": local_reseller_certs,
        "my_agreements": my.iter().map(agreement_json).collect::<Vec<_>>(),
        "store_agreements": store.iter().map(agreement_json).collect::<Vec<_>>(),
        "sales": sales,
        "store_policy": policy,
    }))
}

/// A buyer node proposes to sell a store's products.
pub fn apply(body: &Value) -> Result<Value, String> {
    let target_store_pubkey = text_at(body, "target_store_pubkey")
        .ok_or_else(|| "The target store pubkey field is required.".to_string())?;
    limit(target_store_pubkey, 128, "target store pubkey")?;
    let target_endpoint_id = text_at(body, "target_endpoint_id")
        .ok_or_else(|| "The target endpoint ID field is required.".to_string())?;
    limit(target_endpoint_id, 128, "target endpoint ID")?;
    let reseller_name = text_at(body, "reseller_name")
        .ok_or_else(|| "The reseller name field is required.".to_string())?;
    limit(reseller_name, 120, "reseller name")?;
    let target_name = text_at(body, "target_name");
    if let Some(target_name) = target_name {
        limit(target_name, 120, "target name")?;
    }
    let role = text_at(body, "role").unwrap_or("reseller");
    if !ROLES.contains(&role) {
        return Err("The role must be one of reseller, influencer.".to_string());
    }
    let settlement_mode = text_at(body, "settlement_mode").unwrap_or("consignment");
    if !MODES.contains(&settlement_mode) {
        return Err("The settlement mode must be one of prepaid, consignment, free_grant.".to_string());
    }
    let commission_type = text_at(body, "commission_type").unwrap_or("percent");
    if !COMMISSION_TYPES.contains(&commission_type) {
        return Err("The commission type must be one of percent, fixed.".to_string());
    }
    let commission_value = body.get("commission_value").and_then(Value::as_i64).unwrap_or(20);
    if commission_value < 0 {
        return Err("The commission value field must be at least 0.".to_string());
    }
    let dynamic_quota = body.get("dynamic_quota").and_then(Value::as_i64).filter(|quota| *quota >= 1);
    let terms_note = text_at(body, "terms_note");
    if let Some(note) = terms_note {
        limit(note, 500, "terms note")?;
    }

    let agreement_id = format!("agr_{}", crate::submission::random_suffix());
    let node = endpoint();
    let now = now_stamp();
    db::execute(
        "INSERT INTO dmarket_reseller_agreements \
           (agreement_id, reseller_node_pubkey, reseller_endpoint_id, reseller_name, target_store_pubkey, \
            target_endpoint_id, target_name, role, settlement_mode, commission_type, commission_value, proposed_by, \
            dynamic_quota, used_quota, status, terms_note, created_at, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'reseller', ?, 0, 'pending_store', NULLIF(?, ''), ?, ?)",
        &[
            &agreement_id,
            &node,
            &node,
            reseller_name,
            target_store_pubkey,
            target_endpoint_id,
            target_name.unwrap_or("Store"),
            role,
            settlement_mode,
            commission_type,
            &commission_value.to_string(),
            &dynamic_quota.map(|quota| quota.to_string()).unwrap_or_default(),
            terms_note.unwrap_or(""),
            &now,
            &now,
        ],
    )?;

    let row = agreement(&agreement_id)?;
    let payload = agreement_json(&row);
    let _ = p2p::mailbox::send_frame(
        target_endpoint_id,
        APP,
        MSG_APPLY,
        &agreement_id,
        &payload.to_string(),
    );
    Ok(json!({ "agreement": payload }))
}

/// The store receives a proposal; an open policy with auto-approve activates it immediately.
pub fn ingest_application(payload: &Value, sender: &str) -> Result<(), String> {
    let Some(agreement_id) = payload.get("agreement_id").and_then(Value::as_str).filter(|id| !id.is_empty()) else {
        return Ok(());
    };
    if !db::query("SELECT id FROM dmarket_reseller_agreements WHERE agreement_id = ?", &[agreement_id])?.is_empty() {
        return Ok(());
    }

    let node = endpoint();
    let target_store_pubkey = text_at(payload, "target_store_pubkey").unwrap_or(&node);
    let target_endpoint_id = text_at(payload, "target_endpoint_id").unwrap_or(&node);
    let policy = db::query(
        "SELECT * FROM dmarket_reseller_store_policies WHERE store_pubkey IN (?, ?, ?) LIMIT 1",
        &[&node, target_store_pubkey, target_endpoint_id],
    )?
    .into_iter()
    .next();

    let auto_approve = policy
        .as_ref()
        .is_some_and(|row| int(row, "open_for_reseller") != 0 && int(row, "auto_approve") != 0);
    let mode = match &policy {
        Some(row) if auto_approve => text(row, "default_settlement_mode"),
        _ => payload.get("settlement_mode").and_then(Value::as_str).unwrap_or("consignment").to_string(),
    };
    let commission_type = match &policy {
        Some(row) if auto_approve => text(row, "default_commission_type"),
        _ => payload.get("commission_type").and_then(Value::as_str).unwrap_or("percent").to_string(),
    };
    let commission_value = match &policy {
        Some(row) if auto_approve => int(row, "default_commission_value"),
        _ => payload.get("commission_value").and_then(Value::as_i64).unwrap_or(20),
    };
    let dynamic_quota = match &policy {
        Some(row) if auto_approve => opt_int(row, "default_quota_limit"),
        _ => payload.get("dynamic_quota").and_then(Value::as_i64),
    };
    let reseller_endpoint = if sender.is_empty() {
        text_at(payload, "reseller_endpoint_id").unwrap_or("")
    } else {
        sender
    };
    let status = if auto_approve { "active" } else { "pending_store" };
    let now = now_stamp();
    db::execute(
        "INSERT INTO dmarket_reseller_agreements \
           (agreement_id, reseller_node_pubkey, reseller_endpoint_id, reseller_name, target_store_pubkey, \
            target_endpoint_id, target_name, role, settlement_mode, commission_type, commission_value, proposed_by, \
            dynamic_quota, used_quota, status, terms_note, created_at, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0, ?, NULLIF(?, ''), ?, ?)",
        &[
            agreement_id,
            payload.get("reseller_node_pubkey").and_then(Value::as_str).unwrap_or(""),
            reseller_endpoint,
            payload.get("reseller_name").and_then(Value::as_str).unwrap_or("Reseller"),
            target_store_pubkey,
            target_endpoint_id,
            payload.get("target_name").and_then(Value::as_str).unwrap_or("Store"),
            payload.get("role").and_then(Value::as_str).unwrap_or("reseller"),
            &mode,
            &commission_type,
            &commission_value.to_string(),
            if auto_approve { "store" } else { "reseller" },
            &dynamic_quota.map(|quota| quota.to_string()).unwrap_or_default(),
            status,
            payload.get("terms_note").and_then(Value::as_str).unwrap_or(""),
            &now,
            &now,
        ],
    )?;

    if auto_approve && !reseller_endpoint.is_empty() {
        let decision = json!({
            "agreement_id": agreement_id,
            "status": "active",
            "settlement_mode": mode,
            "commission_type": commission_type,
            "commission_value": commission_value,
            "dynamic_quota": dynamic_quota,
            "proposed_by": "store",
        });
        let _ = p2p::mailbox::send_frame(
            reseller_endpoint,
            APP,
            MSG_DECISION,
            &format!("dec_{agreement_id}_auto"),
            &decision.to_string(),
        );
    }
    Ok(())
}

/// The store sets the terms a new agreement starts from.
pub fn update_policy(body: &Value) -> Result<Value, String> {
    let open_for_reseller = body.get("open_for_reseller").and_then(Value::as_bool).unwrap_or(true);
    let auto_approve = body.get("auto_approve").and_then(Value::as_bool).unwrap_or(false);
    let mode = text_at(body, "default_settlement_mode").unwrap_or("consignment");
    if !MODES.contains(&mode) {
        return Err("The default settlement mode must be one of prepaid, consignment, free_grant.".to_string());
    }
    let commission_type = text_at(body, "default_commission_type").unwrap_or("percent");
    if !COMMISSION_TYPES.contains(&commission_type) {
        return Err("The default commission type must be one of percent, fixed.".to_string());
    }
    let commission_value = body.get("default_commission_value").and_then(Value::as_i64).unwrap_or(20);
    if commission_value < 0 {
        return Err("The default commission value field must be at least 0.".to_string());
    }
    let quota_limit = body.get("default_quota_limit").and_then(Value::as_i64).filter(|quota| *quota >= 1);

    let store = endpoint();
    let now = now_stamp();
    let exists = !db::query("SELECT id FROM dmarket_reseller_store_policies WHERE store_pubkey = ?", &[&store])?.is_empty();
    if exists {
        db::execute(
            "UPDATE dmarket_reseller_store_policies SET open_for_reseller = ?, auto_approve = ?, \
               default_settlement_mode = ?, default_commission_type = ?, default_commission_value = ?, \
               default_quota_limit = ?, updated_at = ? WHERE store_pubkey = ?",
            &[
                if open_for_reseller { "1" } else { "0" },
                if auto_approve { "1" } else { "0" },
                &mode,
                &commission_type,
                &commission_value.to_string(),
                &quota_limit.map(|quota| quota.to_string()).unwrap_or_default(),
                &now,
                &store,
            ],
        )?;
    } else {
        db::execute(
            "INSERT INTO dmarket_reseller_store_policies \
               (store_pubkey, open_for_reseller, auto_approve, default_settlement_mode, default_commission_type, \
                default_commission_value, default_quota_limit, created_at, updated_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
            &[
                &store,
                if open_for_reseller { "1" } else { "0" },
                if auto_approve { "1" } else { "0" },
                &mode,
                &commission_type,
                &commission_value.to_string(),
                &quota_limit.map(|quota| quota.to_string()).unwrap_or_default(),
                &now,
                &now,
            ],
        )?;
    }
    let row = db::query("SELECT * FROM dmarket_reseller_store_policies WHERE store_pubkey = ?", &[&store])?
        .first()
        .map(policy_json)
        .unwrap_or(Value::Null);
    Ok(json!({ "policy": row }))
}

/// The store approves, rejects, or answers with a counter-offer.
pub fn review(agreement_id: &str, body: &Value) -> Result<Value, String> {
    let row = agreement(agreement_id)?;
    if text(&row, "status") == "rejected" {
        return Err(format!("Agreement {agreement_id} was already rejected."));
    }
    let decision = text_at(body, "decision").unwrap_or("approve");
    let status = match decision {
        "approve" => "active",
        "counter" => "counter_offered",
        "reject" => "rejected",
        _ => return Err("The decision must be one of approve, counter, reject.".to_string()),
    };
    let settlement_mode = text_at(body, "settlement_mode").unwrap_or(&text(&row, "settlement_mode")).to_string();
    if !MODES.contains(&settlement_mode.as_str()) {
        return Err("The settlement mode must be one of prepaid, consignment, free_grant.".to_string());
    }
    let commission_type = text_at(body, "commission_type").unwrap_or(&text(&row, "commission_type")).to_string();
    if !COMMISSION_TYPES.contains(&commission_type.as_str()) {
        return Err("The commission type must be one of percent, fixed.".to_string());
    }
    let commission_value = body
        .get("commission_value")
        .and_then(Value::as_i64)
        .unwrap_or_else(|| int(&row, "commission_value"));
    if commission_value < 0 {
        return Err("The commission value field must be at least 0.".to_string());
    }
    let dynamic_quota = match body.get("dynamic_quota") {
        Some(Value::Null) => None,
        Some(value) => value.as_i64().filter(|quota| *quota >= 1),
        None => opt_int(&row, "dynamic_quota"),
    };
    let proposed_by = if decision == "counter" { "store".to_string() } else { text(&row, "proposed_by") };
    let terms_note = text_at(body, "terms_note").map(str::to_string).or_else(|| opt_text(&row, "terms_note"));
    let now = now_stamp();
    db::execute(
        "UPDATE dmarket_reseller_agreements SET status = ?, settlement_mode = ?, commission_type = ?, \
           commission_value = ?, dynamic_quota = ?, proposed_by = ?, terms_note = NULLIF(?, ''), updated_at = ? \
         WHERE agreement_id = ?",
        &[
            status,
            &settlement_mode,
            &commission_type,
            &commission_value.to_string(),
            &dynamic_quota.map(|quota| quota.to_string()).unwrap_or_default(),
            &proposed_by,
            terms_note.as_deref().unwrap_or(""),
            &now,
            agreement_id,
        ],
    )?;

    let updated = agreement(agreement_id)?;
    let reseller_endpoint = text(&updated, "reseller_endpoint_id");
    if !reseller_endpoint.is_empty() {
        let decision_payload = json!({
            "agreement_id": agreement_id,
            "status": status,
            "settlement_mode": settlement_mode,
            "commission_type": commission_type,
            "commission_value": commission_value,
            "dynamic_quota": dynamic_quota,
            "proposed_by": proposed_by,
            "terms_note": terms_note,
        });
        let _ = p2p::mailbox::send_frame(
            &reseller_endpoint,
            APP,
            MSG_DECISION,
            &format!("dec_{agreement_id}_{}", crate::submission::random_suffix()),
            &decision_payload.to_string(),
        );
    }
    Ok(json!({ "agreement": agreement_json(&updated) }))
}

/// The reseller's side of a store decision; fields the store did not send stay as they were.
pub fn ingest_decision(payload: &Value) -> Result<(), String> {
    let Some(agreement_id) = payload.get("agreement_id").and_then(Value::as_str).filter(|id| !id.is_empty()) else {
        return Ok(());
    };
    let field = |key: &str| payload.get(key).and_then(Value::as_str).map(str::to_string);
    let quota = payload.get("dynamic_quota");
    db::execute(
        "UPDATE dmarket_reseller_agreements SET status = COALESCE(NULLIF(?, ''), status), \
           settlement_mode = COALESCE(NULLIF(?, ''), settlement_mode), \
           commission_type = COALESCE(NULLIF(?, ''), commission_type), \
           commission_value = COALESCE(NULLIF(?, ''), commission_value), dynamic_quota = NULLIF(?, ''), \
           proposed_by = COALESCE(NULLIF(?, ''), proposed_by), \
           terms_note = COALESCE(NULLIF(?, ''), terms_note), updated_at = ? WHERE agreement_id = ?",
        &[
            &field("status").unwrap_or_default(),
            &field("settlement_mode").unwrap_or_default(),
            &field("commission_type").unwrap_or_default(),
            &payload.get("commission_value").and_then(Value::as_i64).map(|value| value.to_string()).unwrap_or_default(),
            &quota.and_then(Value::as_i64).map(|value| value.to_string()).unwrap_or_default(),
            &field("proposed_by").unwrap_or_default(),
            &field("terms_note").unwrap_or_default(),
            &now_stamp(),
            agreement_id,
        ],
    )?;
    Ok(())
}

/// The reseller accepts a counter-offer, which activates the agreement.
pub fn accept_counter(agreement_id: &str) -> Result<Value, String> {
    let row = agreement(agreement_id)?;
    if text(&row, "status") != "counter_offered" {
        return Err("Agreement is not in counter_offered state.".to_string());
    }
    db::execute(
        "UPDATE dmarket_reseller_agreements SET status = 'active', updated_at = ? WHERE agreement_id = ?",
        &[&now_stamp(), agreement_id],
    )?;
    let target = text(&row, "target_endpoint_id");
    if !target.is_empty() {
        let payload = json!({ "agreement_id": agreement_id });
        let _ = p2p::mailbox::send_frame(&target, APP, MSG_COUNTER_ACCEPT, &format!("acc_{agreement_id}"), &payload.to_string());
    }
    Ok(json!({ "agreement": agreement_json(&agreement(agreement_id)?) }))
}

pub fn ingest_counter_accept(payload: &Value) -> Result<(), String> {
    let Some(agreement_id) = payload.get("agreement_id").and_then(Value::as_str).filter(|id| !id.is_empty()) else {
        return Ok(());
    };
    db::execute(
        "UPDATE dmarket_reseller_agreements SET status = 'active', updated_at = ? \
           WHERE agreement_id = ? AND status = 'counter_offered'",
        &[&now_stamp(), agreement_id],
    )?;
    Ok(())
}

/// The store raises or removes the reseller's quota; `null` is unlimited.
pub fn adjust_quota(agreement_id: &str, quota: Option<i64>) -> Result<Value, String> {
    let row = agreement(agreement_id)?;
    if quota.is_some_and(|value| value < 0) {
        return Err("The dynamic quota field must be at least 0.".to_string());
    }
    db::execute(
        "UPDATE dmarket_reseller_agreements SET dynamic_quota = ?, updated_at = ? WHERE agreement_id = ?",
        &[&quota.map(|value| value.to_string()).unwrap_or_default(), &now_stamp(), agreement_id],
    )?;
    let reseller_endpoint = text(&row, "reseller_endpoint_id");
    if !reseller_endpoint.is_empty() {
        let payload = json!({ "agreement_id": agreement_id, "dynamic_quota": quota });
        let id = format!("quota_{agreement_id}_{}", crate::submission::random_suffix());
        let _ = p2p::mailbox::send_frame(&reseller_endpoint, APP, MSG_QUOTA_UPDATE, &id, &payload.to_string());
    }
    Ok(json!({ "agreement": agreement_json(&agreement(agreement_id)?) }))
}

pub fn ingest_quota_update(payload: &Value) -> Result<(), String> {
    let Some(agreement_id) = payload.get("agreement_id").and_then(Value::as_str).filter(|id| !id.is_empty()) else {
        return Ok(());
    };
    let quota = payload.get("dynamic_quota").and_then(Value::as_i64);
    db::execute(
        "UPDATE dmarket_reseller_agreements SET dynamic_quota = ?, updated_at = ? WHERE agreement_id = ?",
        &[&quota.map(|value| value.to_string()).unwrap_or_default(), &now_stamp(), agreement_id],
    )?;
    Ok(())
}

/// A sale (or a free influencer grant) under an active agreement, with the quota consumed.
pub fn record_sale(agreement_id: &str, body: &Value) -> Result<Value, String> {
    let row = agreement(agreement_id)?;
    if text(&row, "status") != "active" {
        return Err("Active reseller agreement is required.".to_string());
    }
    let quota = opt_int(&row, "dynamic_quota");
    if quota.is_some_and(|quota| int(&row, "used_quota") >= quota) {
        return Err("Dynamic reseller quota exhausted.".to_string());
    }
    let buyer_node_pubkey = text_at(body, "buyer_node_pubkey")
        .ok_or_else(|| "The buyer node pubkey field is required.".to_string())?;
    limit(buyer_node_pubkey, 128, "buyer node pubkey")?;
    let product_id = text_at(body, "product_id").ok_or_else(|| "The product id field is required.".to_string())?;
    limit(product_id, 120, "product id")?;
    let order_id = text_at(body, "order_id");
    if let Some(order_id) = order_id {
        limit(order_id, 120, "order id")?;
    }
    let gross = body.get("gross_amount_minor").and_then(Value::as_i64).unwrap_or(0);
    if gross < 0 {
        return Err("The gross amount field must be at least 0.".to_string());
    }

    let mode = text(&row, "settlement_mode");
    let (reseller_share, store_share, settlement_status) = if mode == "free_grant" {
        (0_i64, 0_i64, "free_grant")
    } else {
        let value = int(&row, "commission_value");
        let share = if text(&row, "commission_type") == "percent" {
            gross * value.clamp(0, 100) / 100
        } else {
            gross.min(value.max(0))
        };
        (share, (gross - share).max(0), "pending")
    };

    let sale_id = format!("sale_{}", crate::submission::random_suffix());
    let license_id = format!("lic_{}", crate::submission::random_suffix());
    let now = now_stamp();
    db::execute(
        "INSERT INTO dmarket_reseller_sales \
           (sale_id, agreement_id, order_id, buyer_node_pubkey, product_id, license_id, gross_amount_minor, \
            reseller_share_minor, store_share_minor, settlement_status, created_at, updated_at) \
         VALUES (?, ?, NULLIF(?, ''), ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        &[
            &sale_id,
            agreement_id,
            order_id.unwrap_or(""),
            buyer_node_pubkey,
            product_id,
            &license_id,
            &gross.to_string(),
            &reseller_share.to_string(),
            &store_share.to_string(),
            settlement_status,
            &now,
            &now,
        ],
    )?;
    db::execute(
        "UPDATE dmarket_reseller_agreements SET used_quota = used_quota + 1, updated_at = ? WHERE agreement_id = ?",
        &[&now, agreement_id],
    )?;

    let sale = sale(&sale_id)?;
    let payload = sale_json(&sale);
    let target = text(&row, "target_endpoint_id");
    if !target.is_empty() && target != endpoint() {
        let _ = p2p::mailbox::send_frame(&target, APP, MSG_SALE_REQUEST, &sale_id, &payload.to_string());
    }
    Ok(json!({ "sale": payload }))
}

pub fn ingest_sale_request(payload: &Value) -> Result<(), String> {
    let Some(sale_id) = payload.get("sale_id").and_then(Value::as_str).filter(|id| !id.is_empty()) else {
        return Ok(());
    };
    if !db::query("SELECT id FROM dmarket_reseller_sales WHERE sale_id = ?", &[sale_id])?.is_empty() {
        return Ok(());
    }
    let Some(agreement_id) = payload.get("agreement_id").and_then(Value::as_str).filter(|id| !id.is_empty()) else {
        return Ok(());
    };
    let now = now_stamp();
    db::execute(
        "INSERT INTO dmarket_reseller_sales \
           (sale_id, agreement_id, order_id, buyer_node_pubkey, product_id, license_id, gross_amount_minor, \
            reseller_share_minor, store_share_minor, settlement_status, created_at, updated_at) \
         VALUES (?, ?, NULLIF(?, ''), ?, ?, NULLIF(?, ''), ?, ?, ?, ?, ?, ?)",
        &[
            sale_id,
            agreement_id,
            payload.get("order_id").and_then(Value::as_str).unwrap_or(""),
            payload.get("buyer_node_pubkey").and_then(Value::as_str).unwrap_or(""),
            payload.get("product_id").and_then(Value::as_str).unwrap_or(""),
            payload.get("license_id").and_then(Value::as_str).unwrap_or(""),
            &payload.get("gross_amount_minor").and_then(Value::as_i64).unwrap_or(0).to_string(),
            &payload.get("reseller_share_minor").and_then(Value::as_i64).unwrap_or(0).to_string(),
            &payload.get("store_share_minor").and_then(Value::as_i64).unwrap_or(0).to_string(),
            payload.get("settlement_status").and_then(Value::as_str).unwrap_or("pending"),
            &now,
            &now,
        ],
    )?;
    db::execute(
        "UPDATE dmarket_reseller_agreements SET used_quota = used_quota + 1, updated_at = ? WHERE agreement_id = ?",
        &[&now, agreement_id],
    )?;
    Ok(())
}

/// The store marks a sale paid out and tells the reseller.
pub fn settle_sale(sale_id: &str) -> Result<Value, String> {
    let row = sale(&sale_id.to_string())?;
    db::execute(
        "UPDATE dmarket_reseller_sales SET settlement_status = 'settled', updated_at = ? WHERE sale_id = ?",
        &[&now_stamp(), sale_id],
    )?;
    if let Some(agreement_row) = db::query(
        "SELECT * FROM dmarket_reseller_agreements WHERE agreement_id = ?",
        &[&text(&row, "agreement_id")],
    )?
    .into_iter()
    .next()
    {
        let target = text(&agreement_row, "reseller_endpoint_id");
        if !target.is_empty() && target != endpoint() {
            let payload = json!({ "sale_id": sale_id });
            let _ = p2p::mailbox::send_frame(&target, APP, MSG_SALE_SETTLED, &format!("stl_{sale_id}"), &payload.to_string());
        }
    }
    Ok(json!({ "sale": sale_json(&sale(&sale_id.to_string())?) }))
}

pub fn ingest_sale_settled(payload: &Value) -> Result<(), String> {
    let Some(sale_id) = payload.get("sale_id").and_then(Value::as_str).filter(|id| !id.is_empty()) else {
        return Ok(());
    };
    db::execute(
        "UPDATE dmarket_reseller_sales SET settlement_status = 'settled', updated_at = ? WHERE sale_id = ?",
        &[&now_stamp(), sale_id],
    )?;
    Ok(())
}

/// Every frame on `dmarket-reseller`; a frame for an unknown row is kept for later, not failed.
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
        MSG_APPLY => ingest_application(&payload, sender),
        MSG_DECISION => ingest_decision(&payload),
        MSG_COUNTER_ACCEPT => ingest_counter_accept(&payload),
        MSG_QUOTA_UPDATE => ingest_quota_update(&payload),
        MSG_SALE_REQUEST => ingest_sale_request(&payload),
        MSG_SALE_SETTLED => ingest_sale_settled(&payload),
        _ => Ok(()),
    }
}

fn agreement(agreement_id: &str) -> Result<DbRow, String> {
    db::query("SELECT * FROM dmarket_reseller_agreements WHERE agreement_id = ?", &[agreement_id])?
        .into_iter()
        .next()
        .ok_or_else(|| format!("Agreement {agreement_id} not found."))
}

fn sale(sale_id: &str) -> Result<DbRow, String> {
    db::query("SELECT * FROM dmarket_reseller_sales WHERE sale_id = ?", &[sale_id])?
        .into_iter()
        .next()
        .ok_or_else(|| format!("Sale {sale_id} not found."))
}
