//! DMarket buyer HTTP routes: storefront, orders, License Center and Packages & Installation.

use dlabs_plugin_sdk::capabilities::{keyvault, licensing, p2p, packages};
use dlabs_plugin_sdk::prelude::*;
use serde_json::{Value, json};

use crate::catalog::{MarketStore, VendorOffer};
use crate::delivery::{PackageDelivery, PackageDeliveryService, STATE_VERIFIED};
use crate::host::HostInfo;
use crate::inbound::ingest_catalog_object;
use crate::order::{BuyerReplyAddress, OrderRecords, OrderService, SigningKey};
use crate::package::{ArtifactVerifier, PackageRelease, PackageStore};
use crate::trust::HostTrust;
use dlabs_licensing::store::IngestOutcome;

/// OS activation is a product with its own screen, not a scope limit.
pub const CORE_PRODUCT_ID: &str = "dlabsos-core";
const BUYER_ROLE: &str = "buyer";
const REPLY_ADDRESS_TTL_SECONDS: i64 = 7 * 86400;

pub fn register_routes(router: &mut Router) {
    router.get("/catalog", handle_catalog);
    router.get("/orders", handle_orders_index);
    router.post("/orders", handle_orders_store);
    router.post("/orders/:orderId/report-payment", handle_orders_report_payment);
    router.post("/orders/:orderId/cancel", handle_orders_cancel);
    router.get("/licenses", handle_licenses_index);

    // `rebuild` precedes `:releaseId` so the wildcard never swallows it
    router.get("/packages", handle_packages_index);
    router.get("/packages/rebuild", handle_packages_rebuild);
    router.get("/packages/:releaseId", handle_packages_show);
    router.post("/packages/:releaseId/fetch", handle_packages_fetch);
    router.post("/packages/:releaseId/install", handle_packages_install);

    router.post("/inbound", handle_inbound);
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

fn message(status: u16, key: &str, text: impl Into<String>) -> Response {
    Response::status_json(status, &json!({ "key": key, "message": text.into() }))
}

/// Laravel validation failure shape: `{message, errors: {field: [..]}}`.
fn validation(field: &str, text: &str) -> Response {
    Response::status_json(422, &json!({ "message": text, "errors": { field: [text] } }))
}

fn internal(error: String) -> ApiError {
    ApiError::internal("dmarket::errors.internal", error)
}

fn body(req: &Request) -> Value {
    req.text().ok().and_then(|raw| serde_json::from_str::<Value>(raw).ok()).filter(Value::is_object).unwrap_or_else(|| json!({}))
}

fn opt_string(body: &Value, field: &str) -> Result<Option<String>, Response> {
    match body.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(validation(field, &format!("The {field} field must be a string."))),
    }
}

fn opt_int(body: &Value, field: &str, min: i64) -> Result<Option<i64>, Response> {
    match body.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => match v.as_i64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())) {
            Some(n) if n >= min => Ok(Some(n)),
            Some(_) => Err(validation(field, &format!("The {field} field must be at least {min}."))),
            None => Err(validation(field, &format!("The {field} field must be an integer."))),
        },
    }
}

fn required_string(body: &Value, field: &str) -> Result<String, Response> {
    match opt_string(body, field)? {
        Some(s) if !s.is_empty() => Ok(s),
        _ => Err(validation(field, &format!("The {field} field is required."))),
    }
}

fn passphrase(body: &Value) -> Result<String, Response> {
    let pass = required_string(body, "passphrase")?;
    if pass.chars().count() < 14 {
        return Err(validation("passphrase", "The passphrase field must be at least 14 characters."));
    }
    Ok(pass)
}

/// `UnlocksRoleKey`: `None` means the envelope is missing or the passphrase is wrong (deliberately indistinguishable).
fn unlock_buyer_key(pass: &str) -> Result<Option<SigningKey>, ApiError> {
    Ok(keyvault::unlock(BUYER_ROLE, pass)
        .map_err(internal)?
        .map(|key| SigningKey { public_key: key.public_key, seed_hex: key.seed_hex }))
}

fn buyer_key_rejected() -> Response {
    message(422, "dmarket::errors.buyer_key", "Buyer key is not ready or the passphrase is wrong.")
}

/// This node's own P2P identity: `endpoint_id` from the node, `encryption_pubkey` from its own contact-directory entry.
fn buyer_reply_address() -> Option<BuyerReplyAddress> {
    let endpoint_id = p2p::identity();
    if endpoint_id.is_empty() {
        return None;
    }
    let contacts: Value = serde_json::from_str(&p2p::contacts()).ok()?;
    let me = contacts.as_array()?.iter().find(|c| c.get("endpoint_id").and_then(Value::as_str) == Some(endpoint_id.as_str()))?;
    let encryption_pubkey = me.get("enc_pubkey").and_then(Value::as_str).filter(|k| !k.is_empty())?.to_string();
    Some(BuyerReplyAddress { endpoint_id, encryption_pubkey, valid_until: now() + REPLY_ADDRESS_TTL_SECONDS })
}

// ==========================================
// STOREFRONT + ORDERS
// ==========================================

fn offer_entry(offer: &VendorOffer) -> Value {
    let mut value = offer.to_array();
    value["offer_hash"] = json!(offer.offer_hash());
    value
}

/// Verified products only (quarantined ones are absent).
fn handle_catalog(_req: Request) -> Result<Response, ApiError> {
    let now = now();
    let market = MarketStore::new(&HostTrust);
    let summary = market.status_summary().map_err(internal)?;
    let mut entries = Vec::new();
    let mut core: Option<(Value, Vec<Value>)> = None;
    for product in market.verified_products().map_err(internal)? {
        let offers: Vec<Value> = market.offers_for_product(&product.product_id, now).map_err(internal)?.iter().map(offer_entry).collect();
        if product.product_id == CORE_PRODUCT_ID {
            core = Some((product.to_array(), offers.clone()));
        }
        entries.push(json!({ "product": product.to_array(), "offers": offers }));
    }
    let quarantined = |key: &str| summary.get(key).and_then(Value::as_i64).unwrap_or(0) > 0;
    Ok(Response::json(&json!({
        "products": entries,
        // single `product`/`offers` keep the OS activation screen's shape
        "product": core.as_ref().map(|(p, _)| p.clone()),
        "product_verified": core.is_some(),
        "offers": core.map(|(_, o)| o).unwrap_or_default(),
        // unverified objects exist (cert/binding not caught up yet): the UI shows a settling hint
        "catalog_settling": quarantined("products_quarantined") || quarantined("offers_quarantined"),
    })))
}

fn handle_orders_index(_req: Request) -> Result<Response, ApiError> {
    let orders: Vec<Value> = OrderRecords::buyer_orders().map_err(internal)?.iter().map(|o| o.to_json()).collect();
    Ok(Response::json(&json!({ "orders": orders })))
}

fn handle_orders_store(req: Request) -> Result<Response, ApiError> {
    let body = body(&req);
    let parsed = (|| {
        let offer_id = required_string(&body, "offer_id")?;
        let term = opt_int(&body, "requested_term_days", 1)?;
        let note = opt_string(&body, "buyer_note")?;
        if note.as_ref().is_some_and(|n| n.chars().count() > 1000) {
            return Err(validation("buyer_note", "The buyer note field must not be greater than 1000 characters."));
        }
        Ok((offer_id, term, note, passphrase(&body)?))
    })();
    let (offer_id, term, note, pass) = match parsed {
        Ok(parsed) => parsed,
        Err(response) => return Ok(response),
    };

    let Some(key) = unlock_buyer_key(&pass)? else { return Ok(buyer_key_rejected()) };
    let Some(reply) = buyer_reply_address() else {
        return Ok(message(
            409,
            "dmarket::errors.identity_not_ready",
            "This device's P2P identity is not ready (the node has not asserted enc_pubkey yet) — try again shortly.",
        ));
    };

    match OrderService::new(&HostTrust).submit(&offer_id, term, reply, note, &key, now()) {
        Ok(record) => Ok(Response::status_json(201, &record.to_json())),
        Err(error) => Ok(message(422, "dmarket::errors.order", error)),
    }
}

fn handle_orders_report_payment(req: Request) -> Result<Response, ApiError> {
    let order_id = req.param("orderId").unwrap_or_default().to_string();
    let body = body(&req);
    let parsed = (|| {
        let reference = required_string(&body, "transfer_reference")?;
        if reference.chars().count() > 255 {
            return Err(validation("transfer_reference", "The transfer reference field must not be greater than 255 characters."));
        }
        let claimed_at = opt_int(&body, "transfer_time_claimed", i64::MIN)?;
        let amount = opt_int(&body, "amount_claimed", 1)?.ok_or_else(|| validation("amount_claimed", "The amount claimed field is required."))?;
        let proof = opt_string(&body, "proof_blob_id")?;
        Ok((reference, claimed_at, amount, proof, passphrase(&body)?))
    })();
    let (reference, claimed_at, amount, proof, pass) = match parsed {
        Ok(parsed) => parsed,
        Err(response) => return Ok(response),
    };

    let Some(key) = unlock_buyer_key(&pass)? else { return Ok(buyer_key_rejected()) };
    let now = now();
    match OrderService::new(&HostTrust).report_payment(&order_id, &reference, claimed_at.unwrap_or(now), amount, proof, &key) {
        Ok(record) => Ok(Response::json(&record.to_json())),
        Err(error) => Ok(message(422, "dmarket::errors.order", error)),
    }
}

/// Cancel is a local transition with no new buyer signature, so no passphrase.
fn handle_orders_cancel(req: Request) -> Result<Response, ApiError> {
    let order_id = req.param("orderId").unwrap_or_default().to_string();
    let body = body(&req);
    let reason = match opt_string(&body, "reason_code") {
        Ok(Some(r)) if r.chars().count() > 255 => {
            return Ok(validation("reason_code", "The reason code field must not be greater than 255 characters."));
        }
        Ok(r) => r.unwrap_or_else(|| "cancelled-by-buyer".to_string()),
        Err(response) => return Ok(response),
    };
    match OrderService::new(&HostTrust).cancel(&order_id, &reason, now()) {
        Ok(record) => Ok(Response::json(&record.to_json())),
        Err(error) => Ok(message(422, "dmarket::errors.order", error)),
    }
}

/// License Center: every entitlement (hiding expired/revoked ones would hide why something stopped unlocking).
fn handle_licenses_index(_req: Request) -> Result<Response, ApiError> {
    Ok(Response::json(&licensing::overview().map_err(internal)?))
}

// ==========================================
// PACKAGES & INSTALLATION
// ==========================================

fn unknown_release() -> Response {
    message(404, "dmarket::errors.unknown_release", "Unknown release or metadata not yet verified.")
}

/// Per-product summary for active licenses; no byte verification here (hashing every artifact is too costly for a polled list).
fn handle_packages_index(_req: Request) -> Result<Response, ApiError> {
    let host = HostInfo::current().map_err(internal)?;
    let overview = licensing::overview().map_err(internal)?;
    let mut product_ids: Vec<String> = Vec::new();
    for license in overview.get("licenses").and_then(Value::as_array).into_iter().flatten() {
        if license.get("state").and_then(Value::as_str) == Some("active")
            && let Some(id) = license.get("product_id").and_then(Value::as_str)
            && !product_ids.iter().any(|known| known == id)
        {
            product_ids.push(id.to_string());
        }
    }

    let store = PackageStore::new(&HostTrust);
    let delivery = PackageDeliveryService::new(&HostTrust, host.clone());
    let mut items = Vec::new();
    for product_id in product_ids {
        let release = delivery.pick_release(&product_id).map_err(internal)?;
        let order = OrderRecords::latest_buyer_order_for(&product_id).map_err(internal)?;
        let withdrawn = match &release {
            Some(r) => store.is_withdrawn(&r.release_id).map_err(internal)?,
            None => false,
        };
        items.push(json!({
            "product_id": product_id,
            "release": release.as_ref().map(PackageRelease::to_array),
            "byte_ready": release.as_ref().is_some_and(|r| p2p::blob::has(&r.artifact_hash)),
            "withdrawn": withdrawn,
            "has_release": release.is_some(),
            "delivery": order.as_ref().and_then(PackageDelivery::of).map(|d| d.to_array()),
            "order_id": order.as_ref().map(|o| o.order_id.clone()),
        }));
    }

    Ok(Response::json(&json!({
        "platform": host.platform,
        "kernel_version": host.kernel_version,
        "packages": items,
        "quarantine": store.status_summary().map_err(internal)?,
    })))
}

/// There is no asset rebuild in the native kernel: installed packages load without a frontend build.
fn handle_packages_rebuild(_req: Request) -> Result<Response, ApiError> {
    Ok(Response::json(&json!({ "state": "idle" })))
}

/// Verification panel for one release; the only place bytes are actually checked.
fn handle_packages_show(req: Request) -> Result<Response, ApiError> {
    let release_id = req.param("releaseId").unwrap_or_default();
    let store = PackageStore::new(&HostTrust);
    let Some(release) = store.verified_release_by_id(release_id).map_err(internal)? else { return Ok(unknown_release()) };
    let withdrawn = store.is_withdrawn(&release.release_id).map_err(internal)?;
    let bytes = if p2p::blob::has(&release.artifact_hash) { p2p::blob::get(&release.artifact_hash) } else { None };
    let verify = match &bytes {
        Some(bytes) => {
            let host = HostInfo::current().map_err(internal)?;
            Some(ArtifactVerifier::verify(&release, bytes, withdrawn, &host.platform, &host.kernel_version))
        }
        None => None,
    };
    let verified = verify.as_ref().is_some_and(|v| v.valid);
    Ok(Response::json(&json!({
        "release": release.to_array(),
        "byte_ready": bytes.is_some(),
        "withdrawn": withdrawn,
        "verified": verified,
        "verify_reason": verify.as_ref().and_then(|v| v.reason.clone()),
        "missing_refs": verify.as_ref().and_then(|v| v.missing_refs.clone()),
        "installable": verified && !withdrawn,
    })))
}

/// Fetch bytes now (retry button): synchronous because the user is waiting.
fn handle_packages_fetch(req: Request) -> Result<Response, ApiError> {
    let release_id = req.param("releaseId").unwrap_or_default();
    let store = PackageStore::new(&HostTrust);
    let Some(release) = store.verified_release_by_id(release_id).map_err(internal)? else { return Ok(unknown_release()) };
    if store.is_withdrawn(&release.release_id).map_err(internal)? {
        return Ok(message(
            422,
            "dmarket::errors.release_withdrawn",
            "This release was withdrawn by its publisher — no need to fetch its bytes.",
        ));
    }
    let order = OrderRecords::latest_buyer_order_for(&release.product_id).map_err(internal)?;
    let peers: Vec<String> = order.as_ref().map(|o| o.counterparty()).filter(|s| !s.is_empty()).into_iter().collect();
    let host = HostInfo::current().map_err(internal)?;
    let result = PackageDeliveryService::new(&HostTrust, host).deliver(&release, &peers, order.as_ref(), now());
    match result {
        Ok(delivery) => {
            let status = if delivery.state == STATE_VERIFIED { 200 } else { 409 };
            Ok(Response::status_json(status, &delivery.to_array()))
        }
        Err(error) => Ok(message(502, "dmarket::errors.fetch", error)),
    }
}

/// Install through the core package installer, re-verifying the bytes right before handing them over.
fn handle_packages_install(req: Request) -> Result<Response, ApiError> {
    let release_id = req.param("releaseId").unwrap_or_default();
    let store = PackageStore::new(&HostTrust);
    let Some(release) = store.verified_release_by_id(release_id).map_err(internal)? else { return Ok(unknown_release()) };
    let withdrawn = store.is_withdrawn(&release.release_id).map_err(internal)?;
    if withdrawn {
        return Ok(message(
            422,
            "dmarket::errors.release_withdrawn",
            "This release was withdrawn by its publisher — new installs are blocked.",
        ));
    }
    let bytes = if p2p::blob::has(&release.artifact_hash) { p2p::blob::get(&release.artifact_hash) } else { None };
    let Some(bytes) = bytes else {
        return Ok(message(409, "dmarket::errors.bytes_missing", "Artifact bytes are not on this node yet — fetch them first."));
    };
    let host = HostInfo::current().map_err(internal)?;
    let verify = ArtifactVerifier::verify(&release, &bytes, withdrawn, &host.platform, &host.kernel_version);
    if !verify.valid {
        return Ok(message(
            422,
            "dmarket::errors.install",
            format!("Artifact failed verification, install aborted: {}", verify.reason.unwrap_or_default()),
        ));
    }
    let kind = if release.is_widget() { "widget" } else { "plugin" };
    match packages::install(kind, &bytes) {
        Ok(installed) => {
            let mut body = json!({ "ok": true, "type": kind });
            if let (Value::Object(map), Value::Object(extra)) = (&mut body, installed) {
                map.extend(extra);
            }
            Ok(Response::json(&body))
        }
        Err(error) => Ok(message(422, "dmarket::errors.install", error)),
    }
}

/// Manual hand-off of one catalog-feed object: verified like the feed, unverified objects are quarantined, invalid ones rejected.
fn handle_inbound(req: Request) -> Result<Response, ApiError> {
    let envelope = body(&req);
    match ingest_catalog_object(&HostTrust, &envelope, now()).map_err(internal)? {
        None => Ok(message(422, "dmarket::errors.inbound_unknown", "Not a catalog or package feed object.")),
        Some(result) => {
            let status = if result.outcome == IngestOutcome::Invalid { 422 } else { 200 };
            Ok(Response::status_json(status, &json!({
                "outcome": result.outcome,
                "content_hash": result.event_hash,
                "reason": result.reason,
            })))
        }
    }
}
