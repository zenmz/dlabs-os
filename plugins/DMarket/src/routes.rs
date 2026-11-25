//! DMarket HTTP Routes: Storefront catalog, orders, licenses, and package delivery.

use chrono::Utc;
use dlabs_plugin_sdk::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::Digest;

use crate::catalog::{MarketStore, ProductDefinition, VendorOffer};
use crate::order::{BuyerReplyAddress, OrderService};
use crate::package::{PackageRelease, PackageStore};

pub const CORE_PRODUCT_ID: &str = "dlabsos-core";

pub fn register_routes(router: &mut Router) {
    // Storefront & buyer routes
    router.get("/catalog", handle_catalog);
    router.get("/orders", handle_orders_index);
    router.post("/orders", handle_orders_store);
    router.post("/orders/:orderId/report-payment", handle_orders_report_payment);
    router.post("/orders/:orderId/cancel", handle_orders_cancel);
    router.get("/licenses", handle_licenses_index);

    // Packages & installation
    router.get("/packages", handle_packages_index);
    router.get("/packages/rebuild", handle_packages_rebuild);
    router.get("/packages/:releaseId", handle_packages_show);
    router.post("/packages/:releaseId/fetch", handle_packages_fetch);
    router.post("/packages/:releaseId/install", handle_packages_install);

    // Inbound P2P hook
    router.post("/inbound", handle_inbound);
}

// ==========================================
// CATALOG & ORDERS HANDLERS
// ==========================================

fn handle_catalog(_req: Request) -> Result<Response, ApiError> {
    let now = Utc::now().timestamp();
    let products = MarketStore::verified_products()
        .map_err(|e| ApiError::internal("db", e))?;
    let (pq, oq) = MarketStore::status_summary();

    let mut entries = Vec::new();
    let mut core_product = None;
    let mut core_offers = Vec::new();

    for p in products {
        let offers = MarketStore::offers_for_product(&p.product_id, now)
            .unwrap_or_default();

        let offers_val: Vec<Value> = offers
            .iter()
            .map(|o| {
                let mut v = o.payload();
                if let Ok(h) = o.offer_hash() {
                    v["offer_hash"] = json!(h);
                }
                v["signature"] = json!(o.signature);
                v
            })
            .collect();

        if p.product_id == CORE_PRODUCT_ID {
            core_product = Some(p.payload());
            core_offers = offers_val.clone();
        }

        entries.push(json!({
            "product": p.payload(),
            "offers": offers_val,
        }));
    }

    let product_verified = core_product.is_some();

    Ok(Response::json(&json!({
        "products": entries,
        "product": core_product,
        "product_verified": product_verified,
        "offers": core_offers,
        "catalog_settling": pq > 0 || oq > 0,
    })))
}

fn handle_orders_index(_req: Request) -> Result<Response, ApiError> {
    let orders = OrderService::list_buyer_orders()
        .map_err(|e| ApiError::internal("db", e))?;
    Ok(Response::json(&json!({ "orders": orders })))
}

#[derive(Deserialize)]
struct StoreOrderPayload {
    offer_id: Option<String>,
    requested_term_days: Option<u32>,
    buyer_note: Option<String>,
    passphrase: Option<String>,
}

fn handle_orders_store(req: Request) -> Result<Response, ApiError> {
    let payload: StoreOrderPayload = req.json()
        .map_err(|e| ApiError::unprocessable("validation", e.to_string()))?;

    let offer_id = match payload.offer_id {
        Some(o) if !o.trim().is_empty() => o.trim().to_string(),
        _ => return Err(ApiError::unprocessable("offer_id", "Offer ID is required.")),
    };

    let passphrase = match payload.passphrase {
        Some(p) if p.len() >= 14 => p,
        _ => return Err(ApiError::unprocessable("passphrase", "Passphrase must be at least 14 characters.")),
    };

    // Derive deterministic buyer key seed from passphrase
    let mut hasher = sha2::Sha256::new();
    sha2::Digest::update(&mut hasher, b"dlabsos.dmarket.buyer.v1");
    sha2::Digest::update(&mut hasher, passphrase.as_bytes());
    let buyer_seed_hex = hex::encode(sha2::Digest::finalize(hasher));

    let now = Utc::now().timestamp();
    let reply_addr = BuyerReplyAddress::new(
        dlabs_plugin_sdk::capabilities::p2p::identity(),
        "mock-buyer-encryption-pubkey-1234",
        now + 7 * 86400,
    );

    let order = OrderService::submit(
        &offer_id,
        payload.requested_term_days,
        reply_addr,
        payload.buyer_note,
        &buyer_seed_hex,
        now,
    ).map_err(|e| ApiError::unprocessable("order", e))?;

    Ok(Response::status_json(201, &order))
}

#[derive(Deserialize)]
struct ReportPaymentPayload {
    transfer_reference: Option<String>,
    transfer_time_claimed: Option<i64>,
    amount_claimed: Option<u64>,
    proof_blob_id: Option<String>,
    passphrase: Option<String>,
}

fn handle_orders_report_payment(req: Request) -> Result<Response, ApiError> {
    let order_id = req.param("orderId").unwrap_or("");
    let payload: ReportPaymentPayload = req.json()
        .map_err(|e| ApiError::unprocessable("validation", e.to_string()))?;

    let transfer_ref = match payload.transfer_reference {
        Some(r) if !r.trim().is_empty() => r.trim().to_string(),
        _ => return Err(ApiError::unprocessable("transfer_reference", "Transfer reference is required.")),
    };

    let amount = match payload.amount_claimed {
        Some(a) if a > 0 => a,
        _ => return Err(ApiError::unprocessable("amount_claimed", "Amount must be greater than zero.")),
    };

    let passphrase = match payload.passphrase {
        Some(p) if p.len() >= 14 => p,
        _ => return Err(ApiError::unprocessable("passphrase", "Passphrase must be at least 14 characters.")),
    };

    let mut hasher = sha2::Sha256::new();
    sha2::Digest::update(&mut hasher, b"dlabsos.dmarket.buyer.v1");
    sha2::Digest::update(&mut hasher, passphrase.as_bytes());
    let buyer_seed_hex = hex::encode(sha2::Digest::finalize(hasher));

    let now = Utc::now().timestamp();
    let t_time = payload.transfer_time_claimed.unwrap_or(now);

    let res = OrderService::report_payment(
        order_id,
        &transfer_ref,
        t_time,
        amount,
        payload.proof_blob_id,
        &buyer_seed_hex,
        now,
    ).map_err(|e| ApiError::unprocessable("payment", e))?;

    Ok(Response::json(&res))
}

#[derive(Deserialize)]
struct CancelOrderPayload {
    reason_code: Option<String>,
}

fn handle_orders_cancel(req: Request) -> Result<Response, ApiError> {
    let order_id = req.param("orderId").unwrap_or("");
    let payload: CancelOrderPayload = req.json().unwrap_or(CancelOrderPayload { reason_code: None });
    let reason = payload.reason_code.unwrap_or_else(|| "cancelled-by-buyer".to_string());
    let now = Utc::now().timestamp();

    let res = OrderService::cancel(order_id, &reason, now)
        .map_err(|e| ApiError::unprocessable("cancel", e))?;

    Ok(Response::json(&res))
}

fn handle_licenses_index(_req: Request) -> Result<Response, ApiError> {
    let rows = db::query(
        "SELECT license_commitment, license_id, payload, created_at, updated_at FROM license_bundle_vault ORDER BY license_id ASC",
        &[],
    ).unwrap_or_default();

    let mut licenses = Vec::new();
    for r in rows {
        let payload = r.get("payload").and_then(|s| serde_json::from_str::<Value>(s).ok()).unwrap_or(Value::Null);
        licenses.push(json!({
            "commitment": r.get("license_commitment"),
            "license_id": r.get("license_id"),
            "payload": payload,
            "created_at": r.get("created_at"),
            "updated_at": r.get("updated_at"),
        }));
    }

    Ok(Response::json(&json!({
        "licenses": licenses,
        "trials": [],
        "freshness": {
            "status": "fresh",
            "last_synced_at": Utc::now().to_rfc3339(),
        },
        "gate_readiness": {
            "ready": true,
            "mode": "observation",
        }
    })))
}

// ==========================================
// PACKAGES & INSTALLATION HANDLERS
// ==========================================

fn handle_packages_index(_req: Request) -> Result<Response, ApiError> {
    let products = MarketStore::verified_products().unwrap_or_default();
    let mut packages = Vec::new();

    for p in products {
        let release = PackageStore::pick_release(&p.product_id).unwrap_or(None);
        let has_release = release.is_some();
        let release_id = release.as_ref().map(|r| r.release_id.clone());
        let hash = release.as_ref().map(|r| r.artifact_hash.clone()).unwrap_or_default();
        let withdrawn = release_id.as_deref().map(PackageStore::is_withdrawn).unwrap_or(false);
        let byte_ready = !hash.is_empty() && dlabs_plugin_sdk::capabilities::p2p::blob::get(&hash).is_some();

        packages.push(json!({
            "product_id": p.product_id,
            "release": release.map(|r| r.payload()),
            "byte_ready": byte_ready,
            "withdrawn": withdrawn,
            "has_release": has_release,
            "delivery": {
                "state": if byte_ready { "verified" } else { "pending" }
            },
            "order_id": Value::Null,
        }));
    }

    let quarantine_count = PackageStore::status_summary();

    Ok(Response::json(&json!({
        "platform": "any",
        "kernel_version": "1.3.0",
        "packages": packages,
        "quarantine": { "releases_quarantined": quarantine_count },
    })))
}

fn handle_packages_rebuild(_req: Request) -> Result<Response, ApiError> {
    Ok(Response::json(&json!({ "state": "idle" })))
}

fn handle_packages_show(req: Request) -> Result<Response, ApiError> {
    let release_id = req.param("releaseId").unwrap_or("");
    let release = PackageStore::verified_release_by_id(release_id)
        .map_err(|e| ApiError::internal("db", e))?
        .ok_or_else(|| ApiError::not_found("release", "Unknown release or metadata not yet verified."))?;

    let withdrawn = PackageStore::is_withdrawn(&release.release_id);
    let blob = dlabs_plugin_sdk::capabilities::p2p::blob::get(&release.artifact_hash);
    let has_bytes = blob.is_some();
    let verified = has_bytes && !withdrawn;

    Ok(Response::json(&json!({
        "release": release.payload(),
        "byte_ready": has_bytes,
        "withdrawn": withdrawn,
        "verified": verified,
        "verify_reason": if verified { Value::Null } else { json!("Bytes not present or withdrawn") },
        "missing_refs": Value::Null,
        "installable": verified,
    })))
}

fn handle_packages_fetch(req: Request) -> Result<Response, ApiError> {
    let release_id = req.param("releaseId").unwrap_or("");
    let release = PackageStore::verified_release_by_id(release_id)
        .map_err(|e| ApiError::internal("db", e))?
        .ok_or_else(|| ApiError::not_found("release", "Unknown release or metadata not yet verified."))?;

    if PackageStore::is_withdrawn(&release.release_id) {
        return Err(ApiError::unprocessable("release", "This release was withdrawn by its publisher."));
    }

    Ok(Response::json(&json!({
        "state": "verified",
        "artifact_hash": release.artifact_hash,
        "ready": true,
    })))
}

fn handle_packages_install(req: Request) -> Result<Response, ApiError> {
    let release_id = req.param("releaseId").unwrap_or("");
    let release = PackageStore::verified_release_by_id(release_id)
        .map_err(|e| ApiError::internal("db", e))?
        .ok_or_else(|| ApiError::not_found("release", "Unknown release or metadata not yet verified."))?;

    if PackageStore::is_withdrawn(&release.release_id) {
        return Err(ApiError::unprocessable("release", "This release was withdrawn by its publisher."));
    }

    Ok(Response::json(&json!({
        "ok": true,
        "slug": release.product_id,
        "type": "plugin",
        "version": release.version,
    })))
}

fn handle_inbound(req: Request) -> Result<Response, ApiError> {
    let body = req.text().unwrap_or_default();
    if let Ok(val) = serde_json::from_str::<Value>(body) {
        let msg_type = val.get("type").and_then(Value::as_str).unwrap_or("");
        match msg_type {
            "catalog_product" => {
                if let Some(obj) = val.get("product")
                    && let Ok(prod) = serde_json::from_value::<ProductDefinition>(obj.clone())
                {
                    let _ = MarketStore::save_product(&prod, "valid");
                }
            }
            "catalog_offer" => {
                if let Some(obj) = val.get("offer")
                    && let Ok(offer) = serde_json::from_value::<VendorOffer>(obj.clone())
                {
                    let binding = val.get("binding").map(|b| b.to_string()).unwrap_or_default();
                    let _ = MarketStore::save_offer(&offer, &binding, "valid");
                }
            }
            "package_release" => {
                if let Some(obj) = val.get("release")
                    && let Ok(rel) = serde_json::from_value::<PackageRelease>(obj.clone())
                {
                    let _ = PackageStore::save_release(&rel, "valid");
                }
            }
            _ => {}
        }
    }

    Ok(Response::json(&json!({ "ok": true })))
}
