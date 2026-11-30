//! Inbound P2P frames (`p2p.inbound`): catalog feed, license-order mailbox and license-bundle mailbox; plus the artifact fetch job.

use dlabs_licensing::license::LicensePayload;
use dlabs_licensing::store::IngestResult;
use dlabs_plugin_sdk::capabilities::{bus, db, log, realtime};
use serde_json::{Value, json};

use crate::catalog::{CATALOG_APP, CatalogEnvelope, CatalogIngestPipeline, CatalogWireCodec, catalog_feed_id};
use crate::db::{now_stamp, text};
use crate::delivery::{PackageDeliveryService, STATE_VERIFIED};
use crate::host::HostInfo;
use crate::order::{
    LicenseOrderInbox, MSG_ORDER_ACCEPTED, MSG_ORDER_APPROVED, MSG_ORDER_REQUEST, MSG_ORDER_STATUS, MSG_PAYMENT_REPORTED,
    ORDER_APP, OrderRecords, OrderService, ROLE_BUYER,
};
use crate::package::{PackageEnvelope, PackageIngestPipeline, PackageWireCodec};
use crate::trust::{HostTrust, Trust};

pub const LICENSE_APP: &str = "dmarket-license";
pub const TELEMETRY_APP: &str = "dmarket-telemetry";
pub const MSG_LICENSE_BUNDLE: &str = "license-bundle";
pub const FETCH_ARTIFACT_JOB: &str = "fetch-artifact";
const ORDERS_CHANNEL: &str = "dmarket-orders";
const LICENSES_CHANNEL: &str = "licenses";

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Guest `on-event` entry for `p2p.inbound`; a bad frame is logged, never failed, so the mailbox acks it.
pub fn on_p2p_inbound(payload_json: &str) -> Result<(), String> {
    let Ok(frame) = serde_json::from_str::<Value>(payload_json) else { return Ok(()) };
    let field = |key: &str| frame.get(key).and_then(Value::as_str).unwrap_or_default();
    let trust = HostTrust;
    match (field("type"), field("app")) {
        ("feed", CATALOG_APP) => ingest_catalog_frame(&trust, &frame, now()),
        ("mailbox", ORDER_APP) => handle_order_frame(&trust, &frame),
        ("mailbox", LICENSE_APP) => handle_bundle_frame(&frame),
        ("mailbox", crate::submission::APP_PUBLISHER) => crate::submission::ingest_status(&frame),
        ("mailbox", TELEMETRY_APP) => handle_telemetry_frame(&trust, &frame),
        ("mailbox", crate::org::APP) => crate::org::ingest_frame(&frame),
        ("mailbox", crate::reseller::APP) => crate::reseller::ingest_frame(&frame),
        _ => Ok(()),
    }
}

/// Catalog/release feed frame (base64 JSON payload), then reprocess both quarantines.
pub fn ingest_catalog_frame(trust: &dyn Trust, frame: &Value, now: i64) -> Result<(), String> {
    if frame.get("feed_id").and_then(Value::as_str) != Some(catalog_feed_id(dlabs_licensing::domain_separation::NETWORK_ID).as_str()) {
        return Ok(());
    }
    let raw = frame.get("payload").and_then(Value::as_str).and_then(|p| base64_decode(p));
    let Some(decoded) = raw.and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok()).filter(Value::is_object) else {
        return Ok(());
    };
    ingest_catalog_object(trust, &decoded, now)?;
    Ok(())
}

/// One decoded catalog-feed object: verified before storage, unverified objects quarantined, invalid ones dropped.
pub fn ingest_catalog_object(trust: &dyn Trust, decoded: &Value, now: i64) -> Result<Option<IngestResult>, String> {
    let catalog = CatalogIngestPipeline::new(trust);
    let packages = PackageIngestPipeline::new(trust);
    let result = match CatalogWireCodec::decode_envelope(decoded) {
        Some(CatalogEnvelope::Product(product)) => Some(catalog.ingest_product(&product, now)?),
        Some(CatalogEnvelope::Offer { offer, binding }) => Some(catalog.ingest_offer(&offer, &binding, now)?),
        None => match PackageWireCodec::decode_envelope(decoded) {
            Some(PackageEnvelope::Release(release)) => Some(packages.ingest_release(&release, now)?),
            Some(PackageEnvelope::Withdrawal(withdrawal)) => Some(packages.ingest_withdrawal(&withdrawal, now)?),
            None => None,
        },
    };
    catalog.reprocess_quarantine(now)?;
    packages.reprocess_quarantine(now)?;
    Ok(result)
}

/// New governance can unlock quarantined artifacts and revocations must purge them (`ReleaseQuarantinedArtifacts`, `PurgeRevokedCertArtifacts`).
pub fn sweep_after_governance(trust: &dyn Trust, now: i64) -> Result<(), String> {
    for cert_id in trust.revoked_cert_ids()? {
        crate::catalog::purge_revoked_cert(&cert_id)?;
        crate::package::purge_revoked_cert(&cert_id)?;
    }
    CatalogIngestPipeline::new(trust).reprocess_quarantine(now)?;
    PackageIngestPipeline::new(trust).reprocess_quarantine(now)?;
    Ok(())
}

fn handle_order_frame(trust: &dyn Trust, frame: &Value) -> Result<(), String> {
    let msg_type = frame.get("msg_type").and_then(Value::as_str).unwrap_or_default().to_string();
    // The host fills `sender` from the mailbox envelope; a frame without one is treated as foreign.
    let sender = frame.get("sender").and_then(Value::as_str);
    let Some(decoded) = frame.get("payload").and_then(Value::as_str).and_then(|p| serde_json::from_str::<Value>(p).ok()).filter(Value::is_object)
    else {
        return Ok(());
    };
    let orders = OrderService::new(trust);
    let outcome = match msg_type.as_str() {
        MSG_ORDER_REQUEST => orders.ingest_incoming_request(&decoded, sender),
        MSG_ORDER_ACCEPTED => orders.ingest_accepted(&decoded, sender),
        MSG_PAYMENT_REPORTED => orders.ingest_payment_reported(&decoded, sender),
        MSG_ORDER_APPROVED => on_approved(&decoded, sender),
        MSG_ORDER_STATUS => orders.ingest_status_notice(&decoded, sender),
        // goods-vertical frames share this mailbox app and belong to DMarket Goods
        _ => return Ok(()),
    };
    match outcome {
        // tell the screen its list may be stale
        Ok(()) => {
            let _ = realtime::publish_json(ORDERS_CHANNEL, "dmarket.order-inbox-changed", &json!({ "msg_type": msg_type }));
        }
        Err(error) => log::warn(&format!(
            "DMarket: failed to process license order frame (msg_type={msg_type}, id={}): {error}",
            frame.get("id").and_then(Value::as_str).unwrap_or_default()
        )),
    }
    Ok(())
}

/// Approval: record the license, then queue the byte pull (a blob pull must not stall inbound delivery).
fn on_approved(decoded: &Value, sender: Option<&str>) -> Result<(), String> {
    LicenseOrderInbox::ingest_approved(decoded, sender)?;
    if let Some(order_id) = decoded.get("order_id").and_then(Value::as_str).filter(|id| !id.is_empty()) {
        bus::enqueue_json(FETCH_ARTIFACT_JOB, &json!({ "order_id": order_id }), None)?;
    }
    Ok(())
}

fn handle_bundle_frame(frame: &Value) -> Result<(), String> {
    if frame.get("msg_type").and_then(Value::as_str) != Some(MSG_LICENSE_BUNDLE) {
        return Ok(());
    }
    let Some(bundle) = frame.get("payload").and_then(Value::as_str).and_then(|p| serde_json::from_str::<Value>(p).ok()).filter(Value::is_object)
    else {
        return Ok(());
    };
    // a bad bundle must not stop inbound delivery (mailbox is at-least-once): log and continue
    if let Err(error) = import_license_bundle(&bundle, now()) {
        log::warn(&format!(
            "DMarket: failed to import mailbox bundle (id={}): {error}",
            frame.get("id").and_then(Value::as_str).unwrap_or_default()
        ));
    }
    Ok(())
}

/// Telemetry frame: the seller keeps the report only when its own store profile is the addressee.
fn handle_telemetry_frame(trust: &dyn Trust, frame: &Value) -> Result<(), String> {
    let _ = trust;
    let msg_type = frame.get("msg_type").and_then(Value::as_str).unwrap_or_default();
    let Some(payload) = frame.get("payload").and_then(Value::as_str).and_then(|p| serde_json::from_str::<Value>(p).ok()) else {
        return Ok(());
    };
    let Some(own) = crate::store::own_profile()?.map(|profile| profile.store_pubkey) else {
        return Ok(());
    };
    let signature = payload.get("signature").and_then(Value::as_str).unwrap_or_default();
    match msg_type {
        "install-report" => {
            let report = crate::telemetry::InstallReport::from_array(&payload)?;
            let _ = crate::telemetry::ingest_install(&report, signature, &own)?;
        }
        "error-report" => {
            let report = crate::telemetry::ErrorReport::from_array(&payload)?;
            let _ = crate::telemetry::ingest_error(&report, signature, &own)?;
        }
        "buyer-rating" => {
            let rating = crate::telemetry::BuyerRating::from_array(&payload)?;
            if rating.store_pubkey == own {
                crate::telemetry::ingest_rating(&rating, signature)?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// `LicenseBundleImporter::import()`: core verifies and ingests offline, this package keeps the private payload vault.
pub fn import_license_bundle(bundle: &Value, now: i64) -> Result<Value, String> {
    let payload: LicensePayload = serde_json::from_value(bundle.get("payload").cloned().unwrap_or(Value::Null))
        .map_err(|e| format!("LicenseBundle payload is malformed: {e}"))?;
    let commitment = payload.commitment().map_err(|e| e.to_string())?;
    let held: Vec<Value> = db::query("SELECT payload FROM license_bundle_vault WHERE license_id = ?", &[&payload.license_id])?
        .iter()
        .filter_map(|row| serde_json::from_str(&text(row, "payload")).ok())
        .collect();

    let outcome = dlabs_plugin_sdk::capabilities::licensing::import_bundle(bundle, &Value::Array(held))?;

    let stamp = now_stamp();
    db::execute(
        "INSERT INTO license_bundle_vault (license_commitment, license_id, payload, created_at, updated_at) VALUES (?, ?, ?, ?, ?) \
         ON CONFLICT(license_commitment) DO UPDATE SET license_id = excluded.license_id, payload = excluded.payload, updated_at = excluded.updated_at",
        &[&commitment, &payload.license_id, &payload.to_value().to_string(), &stamp, &stamp],
    )?;

    let entitlement = outcome.get("entitlement").cloned().unwrap_or(Value::Null);
    if outcome.get("changed").and_then(Value::as_bool) == Some(true) {
        let _ = realtime::publish_json(
            LICENSES_CHANNEL,
            "license.entitlement-changed",
            &json!({
                "product_id": entitlement.get("product_id"),
                "license_id": entitlement.get("license_id"),
                "state": entitlement.get("state"),
            }),
        );
    }

    // bundle from an order: mark it delivered; a manual bundle has no order
    if let Some(order_id) = payload.order_ref_hash.as_deref() {
        LicenseOrderInbox::mark_delivered(order_id)?;
    }
    sweep_after_governance(&HostTrust, now)?;
    Ok(entitlement)
}

/// `FetchPurchasedArtifactJob`: an error result asks the queue to retry later (seller may be offline at approve time).
pub fn run_fetch_artifact_job(payload_json: &str) -> Result<String, String> {
    let payload: Value = serde_json::from_str(payload_json).map_err(|e| e.to_string())?;
    let order_id = payload.get("order_id").and_then(Value::as_str).unwrap_or_default();
    let Some(record) = OrderRecords::find(order_id, ROLE_BUYER)? else {
        return Ok(json!({ "skipped": "unknown order" }).to_string());
    };
    let host = HostInfo::current()?;
    let delivery = PackageDeliveryService::new(&HostTrust, host).deliver_for_order(&record, now())?;
    if delivery.state == STATE_VERIFIED || !delivery.retryable {
        if delivery.state != STATE_VERIFIED {
            log::info(&format!(
                "DMarket: artifact bytes not fetched for order {order_id}: {}",
                delivery.reason.clone().unwrap_or_default()
            ));
        }
        return Ok(delivery.to_array().to_string());
    }
    Err(format!(
        "artifact bytes not yet fetched for order {order_id} ({}): {}",
        delivery.state,
        delivery.reason.unwrap_or_default()
    ))
}

fn base64_decode(input: &str) -> Option<Vec<u8>> {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buffer = 0u32;
    let mut bits = 0u8;
    for byte in input.bytes().filter(|b| !b.is_ascii_whitespace()) {
        if byte == b'=' {
            break;
        }
        let value = TABLE.iter().position(|&c| c == byte)? as u32;
        buffer = (buffer << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Some(out)
}
