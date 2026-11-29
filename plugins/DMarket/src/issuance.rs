//! Seller-side license issuance: continue this node's issuer forest, sign the event, and hand the buyer a bundle.
//!
//! The core owns the forest: `licensing.issue-issuer-event` verifies the cert capability, the event signature,
//! revocation and chain continuity before storing it. This module only decides *what* to issue and keeps the
//! private payload vault a bundle needs.

use dlabs_licensing::canonical::Canonical;
use dlabs_licensing::domain_separation::{LICENSE_PAYLOAD_TAG, NETWORK_ID};
use dlabs_licensing::license::{ACTION_ISSUE, IssuerEvent, IssuerEventFields, LicensePayload, KIND_LIFETIME, KIND_SUBSCRIPTION};
use dlabs_licensing::signed_struct::SignedStruct;
use dlabs_plugin_sdk::capabilities::{db, licensing};
use serde_json::{Value, json};

use crate::order::SigningKey;

/// What the order asks for, as the issuer needs it.
pub struct IssueRequest<'a> {
    pub cert_id: &'a str,
    pub product_id: &'a str,
    pub kind: &'a str,
    /// The buyer node's endpoint id: the license binds to it, not to a person.
    pub node_pubkey: &'a str,
    pub effective_expiry: Option<i64>,
    pub terms_hash: &'a str,
    pub order_ref_hash: &'a str,
}

fn now_stamp() -> String {
    crate::db::now_stamp()
}

/// Continues the issuer chain with one `issue` event, signs it, and lets the core ingest it.
pub fn issue(key: &SigningKey, request: IssueRequest<'_>, now: i64) -> Result<(IssuerEvent, LicensePayload), String> {
    if request.kind != KIND_LIFETIME && request.kind != KIND_SUBSCRIPTION {
        return Err(format!("Unknown license kind: {}.", request.kind));
    }
    let (sequence, prev_event_hash, issue_counter) = issuer_state(&key.public_key)?;
    let license_id = uuid::Uuid::new_v4().to_string();
    let commitment_salt = Canonical::sha256_hex(format!("{license_id}:{now}:{}", key.public_key).as_bytes());
    let payload = LicensePayload {
        network_id: NETWORK_ID.to_string(),
        payload_type: ACTION_ISSUE.to_string(),
        commitment_salt,
        license_id,
        product_id: request.product_id.to_string(),
        kind: request.kind.to_string(),
        node_pubkey: Some(request.node_pubkey.to_string()),
        issued_at: now,
        effective_expiry: request.effective_expiry,
        terms_hash: request.terms_hash.to_string(),
        replaces_commitment: None,
        order_ref_hash: Some(request.order_ref_hash.to_string()),
        reason_code: None,
        schema_version: dlabs_licensing::domain_separation::SCHEMA_VERSION,
    };
    let commitment = payload.commitment().map_err(|e| e.to_string())?;
    let mut event = IssuerEvent::new(IssuerEventFields {
        network_id: NETWORK_ID.to_string(),
        event_id: format!("ev-{}-{sequence}", payload.license_id),
        issuer_pubkey: key.public_key.clone(),
        issuer_cert_id: request.cert_id.to_string(),
        sequence: sequence + 1,
        prev_event_hash,
        issue_counter: issue_counter + 1,
        action: ACTION_ISSUE.to_string(),
        license_commitment: commitment.clone(),
        replaces_commitment: None,
        issued_at: now,
        authorization_refs: Vec::new(),
        signature: None,
        schema_version: i64::from(dlabs_licensing::domain_separation::SCHEMA_VERSION),
    })
    .map_err(|e| e.to_string())?;
    event.signature = Some(event.sign_with(&key.seed_hex).map_err(|e| e.to_string())?);

    let outcome = licensing::issue_issuer_event(&serde_json::to_value(&event).map_err(|e| e.to_string())?)?;
    let state = outcome.get("outcome").and_then(Value::as_str).unwrap_or_default();
    if state != "valid" && state != "duplicate" {
        return Err(format!(
            "The core refused the license event ({state}): {}",
            outcome.get("reason").and_then(Value::as_str).unwrap_or_default()
        ));
    }
    let event_hash = outcome.get("event_hash").and_then(Value::as_str).unwrap_or_default().to_string();

    let stamp = now_stamp();
    db::execute(
        "INSERT OR REPLACE INTO dmarket_issuer_events (event_hash, issuer_pubkey, sequence, event_json, created_at) VALUES (?, ?, ?, ?, ?)",
        &[&event_hash, &key.public_key, &event.sequence.to_string(), &serde_json::to_string(&event).map_err(|e| e.to_string())?, &stamp],
    )?;
    db::execute(
        "INSERT OR REPLACE INTO dmarket_license_payloads (commitment, license_id, issuer_pubkey, order_ref_hash, payload_json, created_at) \
         VALUES (?, ?, ?, ?, ?, ?)",
        &[
            &commitment,
            &payload.license_id,
            &key.public_key,
            request.order_ref_hash,
            &payload.to_value().to_string(),
            &stamp,
        ],
    )?;
    db::execute(
        "INSERT OR REPLACE INTO dmarket_issuer_state (issuer_pubkey, sequence, prev_event_hash, issue_counter, updated_at) VALUES (?, ?, ?, ?, ?)",
        &[
            &key.public_key,
            &event.sequence.to_string(),
            &event_hash,
            &event.issue_counter.to_string(),
            &stamp,
        ],
    )?;
    Ok((event, payload))
}

/// `(sequence, prev_event_hash, issue_counter)` of this node's chain for `issuer_pubkey`.
fn issuer_state(issuer_pubkey: &str) -> Result<(i64, Option<String>, i64), String> {
    let Some(row) = db::query(
        "SELECT sequence, prev_event_hash, issue_counter FROM dmarket_issuer_state WHERE issuer_pubkey = ?",
        &[issuer_pubkey],
    )?
    .into_iter()
    .next()
    else {
        return Ok((0, None, 0));
    };
    Ok((
        crate::db::int(&row, "sequence"),
        crate::db::opt_text(&row, "prev_event_hash"),
        crate::db::int(&row, "issue_counter"),
    ))
}

/// The `LicenseBundle` a buyer imports offline: this event, its payload, the issuer cert, and the priors
/// this node published before it (the buyer may not have them yet).
pub fn assemble_bundle(key: &SigningKey, event: &IssuerEvent, payload: &LicensePayload, cert_id: &str) -> Result<Value, String> {
    let cert = licensing::resolve_cert(cert_id)?.ok_or_else(|| format!("Issuer cert {cert_id} is not in this node's governance store."))?;
    let mut prior_events: Vec<Value> = db::query(
        "SELECT event_json FROM dmarket_issuer_events WHERE issuer_pubkey = ? AND sequence < ? ORDER BY sequence ASC",
        &[&key.public_key, &event.sequence.to_string()],
    )?
    .iter()
    .filter_map(|row| serde_json::from_str(&crate::db::text(row, "event_json")).ok())
    .collect();
    prior_events.retain(|value| value.get("event_hash") != Some(&json!(event.event_hash().unwrap_or_default())));
    Ok(json!({
        "event": event,
        "payload": payload.to_value(),
        "issuer_cert_chain": [{ "cert_type": cert.get("cert_type").cloned().unwrap_or(Value::Null), "cert": cert.get("cert").cloned().unwrap_or(Value::Null) }],
        "authorization_objects": [],
        "relevant_governance_events": [],
        "prior_events": prior_events,
    }))
}

/// The payload vault of one license, for a bundle that replaces or renews it.
pub fn held_payloads(license_id: &str) -> Result<Vec<Value>, String> {
    Ok(db::query("SELECT payload_json FROM dmarket_license_payloads WHERE license_id = ?", &[license_id])?
        .iter()
        .filter_map(|row| serde_json::from_str(&crate::db::text(row, "payload_json")).ok())
        .collect())
}

/// The `license_payload_tag` the commitment hashes with, exposed for tests of the wire shape.
pub fn payload_tag() -> &'static str {
    LICENSE_PAYLOAD_TAG
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_kind_is_refused_before_the_core() {
        let key = SigningKey { public_key: "aa".repeat(32), seed_hex: format!("{:064x}", 9) };
        let error = issue(
            &key,
            IssueRequest {
                cert_id: "c",
                product_id: "p",
                kind: "forever",
                node_pubkey: "n",
                effective_expiry: None,
                terms_hash: "t",
                order_ref_hash: "o",
            },
            1000,
        )
        .unwrap_err();
        assert!(error.contains("Unknown license kind"), "{error}");
    }

    #[test]
    fn the_payload_tag_is_the_domain_separation_one() {
        assert_eq!(payload_tag(), dlabs_licensing::domain_separation::LICENSE_PAYLOAD_TAG);
        assert!(payload_tag().contains("LICENSE-PAYLOAD"));
    }
}
