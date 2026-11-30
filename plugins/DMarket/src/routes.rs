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

    // Buyer key and storefront images: a buyer node without the package still sees what it bought.
    router.get("/buyer-key", handle_buyer_key_status);
    router.post("/buyer-key", handle_buyer_key_create);
    router.post("/orders/:orderId/payment-proof", handle_payment_proof);
    router.get("/assets/:filename", handle_asset);
    router.get("/plugins/:slug/assets/:filename", handle_plugin_asset);

    // Publisher submissions: one row per zip, reviewed here or by a remote signer.
    router.get("/submissions", handle_submissions_index);
    router.post("/submissions", handle_submissions_store);
    router.post("/submissions/:submissionId/resend", handle_submission_resend);

    // Discovery: who is around, and connect to their store.
    router.get("/discovery/nearby", handle_discovery_nearby);
    router.post("/discovery/connect", handle_discovery_connect);

    // Seller: publish signed catalog objects with a key this node holds.
    router.post("/seller/key", handle_seller_key_create);
    router.get("/seller/signers", handle_seller_signers);
    router.post("/seller/products", handle_seller_product);
    router.post("/seller/offers", handle_seller_offer);
    router.get("/seller/orders", handle_seller_orders);
    router.post("/seller/orders/:orderId/accept", handle_seller_accept);
    router.post("/seller/orders/:orderId/reject", handle_seller_reject);
    router.post("/seller/orders/:orderId/expire", handle_seller_expire);
    router.post("/seller/orders/:orderId/approve", handle_seller_approve);
    router.get("/seller/releases", handle_seller_releases);
    router.post("/seller/releases", handle_seller_release_publish);
    router.post("/seller/releases/:releaseId/withdraw", handle_seller_release_withdraw);

    // Store identity: the key that signs this node's catalog entries, and the buyer's trust of others.
    router.get("/store-key", handle_store_key_status);
    router.post("/store-key", handle_store_key_create);
    router.get("/store-profile", handle_store_profile_show);
    router.put("/store-profile", handle_store_profile_put);
    router.get("/stores", handle_stores_index);
    router.post("/stores/:storePubkey/trust", handle_store_trust);
    router.delete("/stores/:storePubkey/trust", handle_store_untrust);

    // Device migration: one license moves to one new device, never forks.
    router.get("/migrations", handle_migrations_index);
    router.post("/migrations", handle_migration_request);
    router.post("/migrations/:migrationId/accept", handle_migration_accept);
    router.post("/migrations/:migrationId/reject", handle_migration_reject);
    router.post("/migrations/:migrationId/claim", handle_migration_claim);

    // Member organization mode: enroll, leave, and ask the org for a seat.
    router.get("/org/status", handle_org_status);
    router.post("/org/join", handle_org_join);
    router.post("/org/leave", handle_org_leave);
    router.post("/org/requests", handle_org_request);

    // Reseller and influencer mode: both sides of an agreement, and the store's policy.
    router.get("/reseller/overview", handle_reseller_overview);
    router.post("/reseller/apply", handle_reseller_apply);
    router.post("/reseller/agreements/:agreementId/accept-counter", handle_reseller_accept_counter);
    router.post("/reseller/agreements/:agreementId/issue", handle_reseller_issue);
    router.post("/reseller/store/policy", handle_reseller_policy);
    router.post("/reseller/store/agreements/:agreementId/review", handle_reseller_review);
    router.post("/reseller/store/agreements/:agreementId/quota", handle_reseller_quota);
    router.post("/reseller/store/sales/:saleId/settle", handle_reseller_settle);

    // Locally installed plugins the owner may submit without zipping by hand.
    router.get("/local-plugins", handle_local_plugins);

    // Telemetry and ratings: buyers report back, the store reads the aggregate.
    router.post("/telemetry/install", handle_telemetry_install);
    router.post("/telemetry/error", handle_telemetry_error);
    router.post("/ratings", handle_rating_store);
    router.get("/ratings/:productId", handle_rating_show);
    router.post("/telemetry/report-install", handle_buyer_report_install);
    router.post("/telemetry/report-error", handle_buyer_report_error);
    router.post("/ratings/publish", handle_buyer_rating);

    // Demo catalog: what a fresh store shows before a real publisher exists.
    router.post("/catalog/seed", handle_catalog_seed);
    router.post("/catalog/purge", handle_catalog_purge);
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Upstream `asset()`: a 64-hex name is a blob, a lowercase image filename is bundled, anything else is a 404.
fn handle_asset(req: Request) -> Result<Response, ApiError> {
    let filename = req.param("filename").unwrap_or_default().to_string();
    let peer = req.query_params().get("peer").cloned();
    Ok(serve_asset(&filename, peer.as_deref()))
}

/// Upstream `pluginAsset()`: an installed package's own image, else the blob of the same name.
fn handle_plugin_asset(req: Request) -> Result<Response, ApiError> {
    let slug = req.param("slug").unwrap_or_default().to_string();
    let filename = req.param("filename").unwrap_or_default().to_string();
    let query = req.query_params();
    if crate::storefront::is_sha256(&filename) {
        return Ok(serve_asset(&filename, query.get("peer").map(String::as_str)));
    }
    let extension = crate::storefront::mime_for_filename(&filename);
    if extension.is_none() || !filename.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.') {
        return Ok(message(404, "dmarket::errors.asset_invalid", "Invalid asset filename."));
    }
    // A blob of the same name wins: the package icon may have been updated after install.
    if let Some(blob) = query.get("blob_id").filter(|id| crate::storefront::is_sha256(id))
        && p2p::blob::has(blob)
    {
        return Ok(serve_asset(blob, None));
    }
    // Bundled images live in the package dir, which a guest cannot read: the kernel serves them and answers
    // 404 itself for an unknown package or file.
    let mut response = Response::new(302);
    response.headers.set("location", format!("/api/plugins/{slug}/public/images/{filename}"));
    Ok(response)
}

fn serve_asset(name: &str, peer: Option<&str>) -> Response {
    if crate::storefront::is_sha256(name) {
        let Some(mime) = p2p::blob::mime(name) else {
            if let Some(peer) = peer.filter(|p| !p.is_empty()) {
                crate::blobs::queue_pull(peer, name);
                let mut response = message(
                    404,
                    "dmarket::errors.asset_fetching",
                    "Image is being fetched from the peer; retry shortly.",
                );
                response.headers.set("retry-after", "10");
                return response;
            }
            return message(404, "dmarket::errors.asset_missing", "Image not found.");
        };
        if !crate::storefront::ASSET_MIMES.contains(&mime.as_str()) {
            return message(415, "dmarket::errors.asset_type", "Only image blobs are served here.");
        }
        let Some(bytes) = p2p::blob::get(name) else {
            return message(404, "dmarket::errors.asset_missing", "Image not found.");
        };
        let mut response = Response::new(200).header("content-type", mime);
        response.headers.set("cache-control", "private, max-age=86400");
        response.headers.set("content-security-policy", "default-src 'none'; style-src 'unsafe-inline'; sandbox");
        response.headers.set("x-content-type-options", "nosniff");
        response.body = bytes;
        return response;
    }
    match crate::storefront::mime_for_filename(name) {
        Some(_) if name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.') => message(
            404,
            "dmarket::errors.asset_missing",
            "Bundled images are served by the package route.",
        ),
        _ => message(404, "dmarket::errors.asset_invalid", "Invalid asset filename."),
    }
}

const STORE_KEY_HINT: &str = "Store key is not ready or the passphrase is wrong.";

fn seller_key(passphrase: &str) -> Result<Option<SigningKey>, ApiError> {
    Ok(keyvault::unlock(SELLER_ROLE, passphrase)
        .map_err(internal)?
        .map(|key| SigningKey { public_key: key.public_key, seed_hex: key.seed_hex }))
}

fn handle_seller_releases(_req: Request) -> Result<Response, ApiError> {
    let store = PackageStore::new(&HostTrust);
    let released = store.verified_releases().map_err(internal)?;
    let entries: Vec<Value> = released
        .iter()
        .map(|release| json!({ "release": release.to_array(), "withdrawn": store.is_withdrawn(&release.release_id).unwrap_or(false) }))
        .collect();
    Ok(Response::json(&json!({ "releases": entries })))
}

/// Multipart: the package zip plus its version/platform facts; the release signer key unlocks here.
fn handle_seller_release_publish(req: Request) -> Result<Response, ApiError> {
    let parts = req.multipart().map_err(|error| ApiError::bad_request("dmarket::errors.upload", error))?;
    let field = |name: &str| {
        parts
            .iter()
            .find(|part| part.name == name)
            .and_then(|part| String::from_utf8(part.bytes.clone()).ok())
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    };
    let Some(artifact) = parts.iter().find(|part| part.name == "artifact") else {
        return Ok(validation("artifact", "The artifact field is required."));
    };
    if artifact.bytes.len() > crate::submission::MAX_ARTIFACT_BYTES {
        return Ok(validation("artifact", "The artifact may not be larger than 64 MB."));
    }
    let (Some(product_id), Some(version), Some(cert_id)) = (field("product_id"), field("version"), field("cert_id")) else {
        return Ok(validation("product_id", "product_id, version and cert_id are required."));
    };
    let passphrase = field("passphrase").unwrap_or_default();
    let Some(key) = keyvault::unlock(RELEASE_SIGNER_ROLE, &passphrase)
        .map_err(internal)?
        .map(|key| SigningKey { public_key: key.public_key, seed_hex: key.seed_hex })
    else {
        return Ok(message(422, "dmarket::errors.release_key", "Release signer key is not ready or the passphrase is wrong."));
    };
    let platform = field("platform").unwrap_or_else(|| "any".to_string());
    let source_protection = field("source_protection").unwrap_or_else(|| "none".to_string());
    let draft = crate::publish::ReleaseDraft {
        product_id: &product_id,
        version: &version,
        platform: &platform,
        min_kernel: "1.3.0",
        max_kernel: None,
        source_protection: &source_protection,
        release_signer_cert_id: &cert_id,
    };
    match crate::publish::publish_release(&key, draft, &artifact.bytes, now()) {
        Ok(release) => Ok(Response::status_json(201, &json!({ "release": release.to_array() }))),
        Err(error) => Ok(message(422, "dmarket::errors.publish", error)),
    }
}

fn handle_seller_release_withdraw(req: Request) -> Result<Response, ApiError> {
    let release_id = req.param("releaseId").unwrap_or_default().to_string();
    let body = body(&req);
    let reason = body.get("reason_code").and_then(Value::as_str).unwrap_or("withdrawn-by-publisher").to_string();
    let cert_id = body.get("cert_id").and_then(Value::as_str).unwrap_or_default().to_string();
    let passphrase = body.get("passphrase").and_then(Value::as_str).unwrap_or_default();
    let Some(key) = keyvault::unlock(RELEASE_SIGNER_ROLE, passphrase)
        .map_err(internal)?
        .map(|key| SigningKey { public_key: key.public_key, seed_hex: key.seed_hex })
    else {
        return Ok(message(422, "dmarket::errors.release_key", "Release signer key is not ready or the passphrase is wrong."));
    };
    match crate::publish::withdraw_release(&key, &release_id, &reason, &cert_id, now()) {
        Ok(withdrawal) => Ok(Response::json(&json!({ "withdrawal": withdrawal.to_array() }))),
        Err(error) => Ok(message(422, "dmarket::errors.publish", error)),
    }
}

fn handle_seller_orders(_req: Request) -> Result<Response, ApiError> {
    let orders: Vec<Value> = OrderRecords::seller_orders().map_err(internal)?.iter().map(|o| o.to_json()).collect();
    Ok(Response::json(&json!({ "orders": orders })))
}

fn handle_seller_accept(req: Request) -> Result<Response, ApiError> {
    let order_id = req.param("orderId").unwrap_or_default().to_string();
    let body = body(&req);
    let instructions = body.get("payment_instructions").and_then(Value::as_str).unwrap_or_default().trim().to_string();
    if instructions.is_empty() {
        return Ok(validation("payment_instructions", "Tell the buyer how to pay before accepting."));
    }
    let deadline = body.get("payment_deadline").and_then(Value::as_i64).unwrap_or_else(|| now() + 3 * 86400);
    let Some(key) = seller_key(body.get("passphrase").and_then(Value::as_str).unwrap_or_default())? else {
        return Ok(message(422, "dmarket::errors.seller_key", "Seller key is not ready or the passphrase is wrong."));
    };
    match OrderService::new(&HostTrust).accept(&order_id, &instructions, deadline, &key, now()) {
        Ok(record) => Ok(Response::json(&record.to_json())),
        Err(error) => Ok(message(422, "dmarket::errors.order", error)),
    }
}

/// Issues the license for the order and hands back the bundle the buyer imports.
fn handle_seller_approve(req: Request) -> Result<Response, ApiError> {
    let order_id = req.param("orderId").unwrap_or_default().to_string();
    let body = body(&req);
    let cert_id = body.get("cert_id").and_then(Value::as_str).unwrap_or_default().to_string();
    if cert_id.is_empty() {
        return Ok(validation("cert_id", "The cert id field is required."));
    }
    let Some(key) = seller_key(body.get("passphrase").and_then(Value::as_str).unwrap_or_default())? else {
        return Ok(message(422, "dmarket::errors.seller_key", "Seller key is not ready or the passphrase is wrong."));
    };
    match OrderService::new(&HostTrust).approve(&order_id, &cert_id, &key, now()) {
        Ok((record, bundle)) => Ok(Response::json(&json!({ "order": record.to_json(), "bundle": bundle }))),
        Err(error) => Ok(message(422, "dmarket::errors.order", error)),
    }
}

fn handle_seller_reject(req: Request) -> Result<Response, ApiError> {
    let order_id = req.param("orderId").unwrap_or_default().to_string();
    let reason = body(&req)
        .get("reason_code")
        .and_then(Value::as_str)
        .unwrap_or("rejected-by-seller")
        .to_string();
    match OrderService::new(&HostTrust).close(&order_id, crate::order::status::REJECTED, &reason, now()) {
        Ok(record) => Ok(Response::json(&record.to_json())),
        Err(error) => Ok(message(422, "dmarket::errors.order", error)),
    }
}

fn handle_seller_expire(req: Request) -> Result<Response, ApiError> {
    let order_id = req.param("orderId").unwrap_or_default().to_string();
    match OrderService::new(&HostTrust).close(&order_id, crate::order::status::EXPIRED, "expired", now()) {
        Ok(record) => Ok(Response::json(&record.to_json())),
        Err(error) => Ok(message(422, "dmarket::errors.order", error)),
    }
}
/// The seller-side signer role; one key per node, matching the single-store-key plan.
const SELLER_ROLE: &str = "operational";
/// Releases are signed by their own cert type, never by the catalog signer.
const RELEASE_SIGNER_ROLE: &str = "release-signer";

fn handle_seller_key_create(req: Request) -> Result<Response, ApiError> {
    let body = body(&req);
    let passphrase = body.get("passphrase").and_then(Value::as_str).unwrap_or("").to_string();
    if !(14..=512).contains(&passphrase.chars().count()) {
        return Ok(validation("passphrase", "The passphrase field must be between 14 and 512 characters."));
    }
    if keyvault::exists(SELLER_ROLE) {
        return Ok(message(409, "dmarket::errors.seller_key_exists", "This node already has a seller key."));
    }
    match keyvault::generate(SELLER_ROLE, &passphrase) {
        Ok(()) => {
            // The pubkey is what a cert request names; the dialog shows it right away.
            let public_key = keyvault::unlock(SELLER_ROLE, &passphrase)
                .map_err(internal)?
                .map(|key| key.public_key)
                .unwrap_or_default();
            Ok(Response::status_json(201, &json!({ "exists": true, "public_key": public_key })))
        }
        Err(error) => Ok(message(422, "dmarket::errors.seller_key", error)),
    }
}

/// Cert ids this node holds a key for and that the core trust store resolves; the seller form picks one.
fn handle_seller_signers(_req: Request) -> Result<Response, ApiError> {
    let mut signers = Vec::new();
    for cert_id in seller_cert_ids()? {
        let Some(cert) = licensing::resolve_cert(&cert_id).map_err(internal)? else { continue };
        let kind = cert.get("cert_type").and_then(Value::as_str).unwrap_or_default();
        if kind != "operational" {
            continue;
        }
        let holder = cert.get("cert").and_then(|c| c.get("holder_pubkey")).and_then(Value::as_str).unwrap_or_default();
        signers.push(json!({ "cert_id": cert_id, "holder_pubkey": holder, "cert_type": kind }));
    }
    Ok(Response::json(&json!({ "key_exists": keyvault::exists(SELLER_ROLE), "signers": signers })))
}

/// Cert ids the trust store knows, from the catalog objects this node already holds.
fn seller_cert_ids() -> Result<Vec<String>, ApiError> {
    use crate::db::VERIFY_VALID;
    let rows = dlabs_plugin_sdk::capabilities::db::query(
        "SELECT DISTINCT publisher_cert_id AS id FROM dmarket_catalog_products WHERE verify_status = ?          UNION SELECT DISTINCT seller_cert_id FROM dmarket_catalog_offers WHERE verify_status = ?",
        &[VERIFY_VALID, VERIFY_VALID],
    )
    .map_err(internal)?;
    Ok(rows.iter().map(|row| crate::db::text(row, "id")).filter(|id| !id.is_empty()).collect())
}

fn handle_seller_product(req: Request) -> Result<Response, ApiError> {
    let body = body(&req);
    let text = |key: &str| body.get(key).and_then(Value::as_str);
    let (Some(product_id), Some(display_name), Some(cert_id)) =
        (text("product_id"), text("display_name"), text("cert_id"))
    else {
        return Ok(validation("product_id", "product_id, display_name and cert_id are required."));
    };
    let Some(kinds) = body.get("available_kinds").and_then(Value::as_array) else {
        return Ok(validation("available_kinds", "The available kinds field is required."));
    };
    let available_kinds: Vec<String> = kinds.iter().filter_map(Value::as_str).map(str::to_string).collect();
    if available_kinds.is_empty() || available_kinds.iter().any(|k| k != "lifetime" && k != "subscription") {
        return Ok(validation("available_kinds", "available_kinds must list lifetime and/or subscription."));
    }
    let allowed_terms_days = body
        .get("allowed_terms_days")
        .and_then(Value::as_array)
        .map(|days| days.iter().filter_map(Value::as_i64).collect::<Vec<_>>());
    let passphrase = text("passphrase").unwrap_or_default();
    let Some(key) = keyvault::unlock(SELLER_ROLE, passphrase)
        .map_err(internal)?
        .map(|key| SigningKey { public_key: key.public_key, seed_hex: key.seed_hex })
    else {
        return Ok(message(422, "dmarket::errors.seller_key", "Seller key is not ready or the passphrase is wrong."));
    };
    let draft = crate::publish::ProductDraft {
        product_id,
        display_name,
        description: text("description").unwrap_or_default(),
        available_kinds,
        allowed_terms_days,
        min_kernel: text("min_kernel").unwrap_or("1.3.0"),
        max_kernel: text("max_kernel"),
        terms_version: text("terms_version").unwrap_or("v1"),
        terms_hash: text("terms_hash").unwrap_or_default(),
        status: text("status").unwrap_or("active"),
        catalog_version: body.get("catalog_version").and_then(Value::as_i64).unwrap_or(1),
        publisher_cert_id: cert_id,
        category: text("category"),
        tagline: text("tagline"),
        icon: text("icon"),
        bundle_items: body.get("bundle_items").and_then(Value::as_array).map(|items| items.iter().filter_map(Value::as_str).map(str::to_string).collect()),
        screenshots: body.get("screenshots").and_then(Value::as_array).map(|items| items.iter().filter_map(Value::as_str).map(str::to_string).collect()),
        assets: body.get("assets").and_then(Value::as_array).cloned(),
    };
    match crate::publish::publish_product(&key, draft, now()) {
        Ok(product) => Ok(Response::status_json(201, &json!({
            "product": product.to_array(),
            "content_hash": dlabs_licensing::signed_struct::SignedStruct::content_hash(&product).map_err(|e| e.to_string()).map_err(internal)?,
        }))),
        Err(error) => Ok(message(422, "dmarket::errors.publish", error)),
    }
}

fn handle_seller_offer(req: Request) -> Result<Response, ApiError> {
    let body = body(&req);
    let text = |key: &str| body.get(key).and_then(Value::as_str);
    let (Some(offer_id), Some(product_id), Some(cert_id)) = (text("offer_id"), text("product_id"), text("cert_id")) else {
        return Ok(validation("offer_id", "offer_id, product_id and cert_id are required."));
    };
    let Some(amount) = body.get("amount_minor").and_then(Value::as_i64) else {
        return Ok(validation("amount_minor", "The amount minor field is required."));
    };
    let valid_from = body.get("valid_from").and_then(Value::as_i64).unwrap_or_else(now);
    let valid_until = body.get("valid_until").and_then(Value::as_i64).unwrap_or(now() + 365 * 86400);
    if valid_until <= valid_from {
        return Ok(validation("valid_until", "valid_until must be after valid_from."));
    }
    let passphrase = text("passphrase").unwrap_or_default();
    let Some(key) = keyvault::unlock(SELLER_ROLE, passphrase)
        .map_err(internal)?
        .map(|key| SigningKey { public_key: key.public_key, seed_hex: key.seed_hex })
    else {
        return Ok(message(422, "dmarket::errors.seller_key", "Seller key is not ready or the passphrase is wrong."));
    };
    let draft = crate::publish::OfferDraft {
        offer_id,
        seller_cert_id: cert_id,
        product_id,
        kind: text("kind").unwrap_or("lifetime"),
        term_days: body.get("term_days").and_then(Value::as_i64),
        currency: text("currency").unwrap_or("idr"),
        amount_minor: amount,
        valid_from,
        valid_until,
        note: text("note"),
        original_amount_minor: body.get("original_amount_minor").and_then(Value::as_i64),
        payment_channels: body.get("payment_channels").and_then(Value::as_array).cloned(),
        endpoint_id: text("endpoint_id"),
        encryption_pubkey: text("encryption_pubkey"),
    };
    match crate::publish::publish_offer(&key, draft, now()) {
        Ok(offer) => Ok(Response::status_json(201, &json!({
            "offer": offer.to_array(),
            "offer_hash": offer.offer_hash(),
        }))),
        Err(error) => Ok(message(422, "dmarket::errors.publish", error)),
    }
}

fn handle_store_key_status(_req: Request) -> Result<Response, ApiError> {
    Ok(Response::json(&json!({ "exists": keyvault::exists(crate::store::STORE_ROLE) })))
}

fn handle_store_key_create(req: Request) -> Result<Response, ApiError> {
    let body = body(&req);
    let passphrase = body.get("passphrase").and_then(Value::as_str).unwrap_or("").to_string();
    if !(14..=512).contains(&passphrase.chars().count()) {
        return Ok(validation("passphrase", "The passphrase field must be between 14 and 512 characters."));
    }
    if keyvault::exists(crate::store::STORE_ROLE) {
        return Ok(message(409, "dmarket::errors.store_key_exists", "This node already has a store key."));
    }
    match keyvault::generate(crate::store::STORE_ROLE, &passphrase) {
        Ok(()) => Ok(Response::status_json(201, &json!({ "exists": true }))),
        Err(error) => Ok(message(422, "dmarket::errors.store_key", error)),
    }
}

fn handle_store_profile_show(_req: Request) -> Result<Response, ApiError> {
    match crate::store::own_profile().map_err(internal)? {
        Some(profile) => Ok(Response::json(&json!({
            "profile": profile.to_array(),
            "tier": crate::store::tier_for(&profile.store_pubkey).unwrap_or(crate::store::TIER_COMMUNITY),
        }))),
        None => Ok(Response::json(&json!({ "profile": Value::Null }))),
    }
}

/// Creates or bumps this node's signed profile; the key is unlocked here and never leaves the host.
fn handle_store_profile_put(req: Request) -> Result<Response, ApiError> {
    let body = body(&req);
    let display_name = body.get("display_name").and_then(Value::as_str).map(str::trim).unwrap_or_default().to_string();
    if display_name.is_empty() || display_name.chars().count() > 120 {
        return Ok(validation("display_name", "The display name field is required and may not exceed 120 characters."));
    }
    let description = body.get("description").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
    if description.is_some_and(|d| d.chars().count() > 2000) {
        return Ok(validation("description", "The description field must not be greater than 2000 characters."));
    }
    let logo = body.get("logo_blob_sha256").and_then(Value::as_str).filter(|s| !s.is_empty());
    if logo.is_some_and(|id| !crate::storefront::is_sha256(id)) {
        return Ok(validation("logo_blob_sha256", "The logo must be a sha256 blob id."));
    }
    let contact = body.get("contact_method").and_then(Value::as_str).filter(|s| !s.is_empty());
    if contact.is_some_and(|c| c.chars().count() > 255) {
        return Ok(validation("contact_method", "The contact method field must not be greater than 255 characters."));
    }
    let passphrase = body.get("passphrase").and_then(Value::as_str).unwrap_or_default();
    let Some(key) = keyvault::unlock(crate::store::STORE_ROLE, passphrase)
        .map_err(internal)?
        .map(|key| SigningKey { public_key: key.public_key, seed_hex: key.seed_hex })
    else {
        return Ok(message(422, "dmarket::errors.store_key", STORE_KEY_HINT));
    };
    match crate::store::publish_profile(&key, &display_name, description, logo, contact) {
        Ok(profile) => Ok(Response::json(&json!({
            "profile": profile.to_array(),
            "tier": crate::store::tier_for(&profile.store_pubkey).unwrap_or(crate::store::TIER_COMMUNITY),
        }))),
        Err(error) => Ok(message(422, "dmarket::errors.store_profile", error)),
    }
}

fn handle_stores_index(_req: Request) -> Result<Response, ApiError> {
    Ok(Response::json(&json!({ "stores": crate::store::list().map_err(internal)? })))
}

fn handle_store_trust(req: Request) -> Result<Response, ApiError> {
    let store = req.param("storePubkey").unwrap_or_default().to_string();
    match crate::store::trust(&store) {
        Ok(()) => Ok(Response::json(&json!({ "trusted": true, "store_pubkey": store }))),
        Err(error) => Ok(validation("store_pubkey", &error)),
    }
}

fn handle_store_untrust(req: Request) -> Result<Response, ApiError> {
    let store = req.param("storePubkey").unwrap_or_default().to_string();
    crate::store::untrust(&store).map_err(internal)?;
    Ok(Response::json(&json!({ "trusted": false, "store_pubkey": store })))
}

fn handle_reseller_overview(_req: Request) -> Result<Response, ApiError> {
    Ok(Response::json(&crate::reseller::overview().map_err(internal)?))
}

fn handle_reseller_apply(req: Request) -> Result<Response, ApiError> {
    match crate::reseller::apply(&body(&req)) {
        Ok(value) => Ok(Response::json(&value)),
        Err(error) => Ok(Response::status_json(422, &json!({ "message": error }))),
    }
}

fn handle_reseller_accept_counter(req: Request) -> Result<Response, ApiError> {
    let id = req.param("agreementId").unwrap_or_default().to_string();
    match crate::reseller::accept_counter(&id) {
        Ok(value) => Ok(Response::json(&value)),
        Err(error) => Ok(Response::status_json(422, &json!({ "message": error }))),
    }
}

fn handle_reseller_issue(req: Request) -> Result<Response, ApiError> {
    let id = req.param("agreementId").unwrap_or_default().to_string();
    match crate::reseller::record_sale(&id, &body(&req)) {
        Ok(value) => Ok(Response::json(&value)),
        Err(error) => Ok(Response::status_json(422, &json!({ "message": error }))),
    }
}

fn handle_reseller_policy(req: Request) -> Result<Response, ApiError> {
    match crate::reseller::update_policy(&body(&req)) {
        Ok(value) => Ok(Response::json(&value)),
        Err(error) => Ok(Response::status_json(422, &json!({ "message": error }))),
    }
}

fn handle_reseller_review(req: Request) -> Result<Response, ApiError> {
    let id = req.param("agreementId").unwrap_or_default().to_string();
    match crate::reseller::review(&id, &body(&req)) {
        Ok(value) => Ok(Response::json(&value)),
        Err(error) => Ok(Response::status_json(422, &json!({ "message": error }))),
    }
}

fn handle_reseller_quota(req: Request) -> Result<Response, ApiError> {
    let id = req.param("agreementId").unwrap_or_default().to_string();
    let quota = body(&req).get("dynamic_quota").and_then(Value::as_i64);
    match crate::reseller::adjust_quota(&id, quota) {
        Ok(value) => Ok(Response::json(&value)),
        Err(error) => Ok(Response::status_json(422, &json!({ "message": error }))),
    }
}

fn handle_reseller_settle(req: Request) -> Result<Response, ApiError> {
    let id = req.param("saleId").unwrap_or_default().to_string();
    match crate::reseller::settle_sale(&id) {
        Ok(value) => Ok(Response::json(&value)),
        Err(error) => Ok(Response::status_json(422, &json!({ "message": error }))),
    }
}

fn handle_org_status(_req: Request) -> Result<Response, ApiError> {
    Ok(Response::json(&crate::org::status().map_err(internal)?))
}

fn handle_org_join(req: Request) -> Result<Response, ApiError> {
    match crate::org::join(&body(&req)) {
        Ok(value) => Ok(Response::json(&value)),
        Err(error) => Ok(Response::status_json(422, &json!({ "message": error }))),
    }
}

fn handle_org_leave(_req: Request) -> Result<Response, ApiError> {
    Ok(Response::json(&crate::org::leave().map_err(internal)?))
}

fn handle_org_request(req: Request) -> Result<Response, ApiError> {
    match crate::org::submit_request(&body(&req)) {
        Ok(value) => Ok(Response::json(&value)),
        Err(error) => Ok(Response::status_json(422, &json!({ "message": error }))),
    }
}

/// Installed plugins that are not protected and can be packed: the submit form's shortcut.
fn handle_local_plugins(_req: Request) -> Result<Response, ApiError> {
    let Some(list) = packages::list_installed().ok().and_then(|value| value.as_array().cloned()) else {
        return Ok(Response::json(&json!({ "plugins": [] })));
    };
    let plugins: Vec<Value> = list
        .iter()
        .filter(|package| package.get("kind").and_then(Value::as_str) == Some("plugin"))
        .filter(|package| package.get("protected").and_then(Value::as_bool) != Some(true))
        .filter(|package| package.get("has_frontend").and_then(Value::as_bool) == Some(true))
        .map(|package| {
            json!({
                "slug": package.get("slug"),
                "name": package.get("name"),
                "product_id": package.get("slug").and_then(Value::as_str).map(|slug| format!("plugin:{slug}")),
            })
        })
        .collect();
    Ok(Response::json(&json!({ "plugins": plugins })))
}

fn handle_migrations_index(_req: Request) -> Result<Response, ApiError> {
    Ok(Response::json(&json!({ "migrations": crate::migration::list().map_err(internal)? })))
}

/// The new device asks and signs with its own buyer key; the old device is named, not contacted yet.
fn handle_migration_request(req: Request) -> Result<Response, ApiError> {
    use dlabs_licensing::signed_struct::SignedStruct;
    let body = body(&req);
    let text = |name: &str| body.get(name).and_then(Value::as_str).map(str::trim).filter(|v| !v.is_empty());
    let (Some(license_id), Some(product_id), Some(store_pubkey), Some(old_node)) =
        (text("license_id"), text("product_id"), text("store_pubkey"), text("old_node_pubkey"))
    else {
        return Ok(validation("license_id", "license_id, product_id, store_pubkey and old_node_pubkey are required."));
    };
    let Some(key) = buyer_key(body.get("passphrase").and_then(Value::as_str).unwrap_or_default())? else {
        return Ok(buyer_key_rejected());
    };
    let mut request = crate::migration::MigrationRequest {
        network_id: dlabs_licensing::domain_separation::NETWORK_ID.to_string(),
        migration_id: format!("mig-{}", uuid::Uuid::new_v4()),
        license_id: license_id.to_string(),
        product_id: product_id.to_string(),
        store_pubkey: store_pubkey.to_string(),
        old_node_pubkey: old_node.to_string(),
        new_node_pubkey: key.public_key.clone(),
        reason: text("reason").unwrap_or("new device").to_string(),
        requested_at: now(),
        signature: String::new(),
    };
    request.signature = request.sign_with(&key.seed_hex).map_err(|e| e.to_string()).map_err(internal)?;
    let current_expiry = body.get("current_expiry").and_then(Value::as_i64);
    match crate::migration::request(&request, &request.signature.clone(), current_expiry) {
        Ok(row) => Ok(Response::status_json(201, &row)),
        Err(error) => Ok(validation("signature", &error)),
    }
}

fn handle_migration_accept(req: Request) -> Result<Response, ApiError> {
    migration_answer(req, true)
}

fn handle_migration_reject(req: Request) -> Result<Response, ApiError> {
    migration_answer(req, false)
}

fn migration_answer(req: Request, accept: bool) -> Result<Response, ApiError> {
    let migration_id = req.param("migrationId").unwrap_or_default().to_string();
    let body = body(&req);
    let Some(key) = buyer_key(body.get("passphrase").and_then(Value::as_str).unwrap_or_default())? else {
        return Ok(buyer_key_rejected());
    };
    match crate::migration::answer(&migration_id, &key, accept, now()) {
        Ok(row) => Ok(Response::json(&row)),
        Err(error) => Ok(message(422, "dmarket::errors.migration", error)),
    }
}

fn handle_migration_claim(req: Request) -> Result<Response, ApiError> {
    let migration_id = req.param("migrationId").unwrap_or_default().to_string();
    match crate::migration::claim(&migration_id, now()) {
        Ok(row) => Ok(Response::json(&row)),
        Err(error) => Ok(message(422, "dmarket::errors.migration", error)),
    }
}

/// Which store may keep a report: this node's own store profile, when it has one.
fn own_store_pubkey() -> Result<Option<String>, ApiError> {
    Ok(crate::store::own_profile().map_err(internal)?.map(|profile| profile.store_pubkey))
}

fn handle_telemetry_install(req: Request) -> Result<Response, ApiError> {
    let body = body(&req);
    let report = crate::telemetry::InstallReport::from_array(&body).map_err(|error| ApiError::unprocessable("dmarket::errors.report", error))?;
    let signature = body.get("signature").and_then(Value::as_str).unwrap_or_default();
    let Some(own) = own_store_pubkey()? else {
        return Ok(message(409, "dmarket::errors.store_profile", "Create the store profile before collecting telemetry."));
    };
    match crate::telemetry::ingest_install(&report, signature, &own) {
        Ok(true) => Ok(Response::status_json(201, &json!({ "accepted": true }))),
        Ok(false) => Ok(message(422, "dmarket::errors.report_store", "This report is addressed to another store.")),
        Err(error) => Ok(validation("signature", &error)),
    }
}

fn handle_telemetry_error(req: Request) -> Result<Response, ApiError> {
    let body = body(&req);
    let report = crate::telemetry::ErrorReport::from_array(&body).map_err(|error| ApiError::unprocessable("dmarket::errors.report", error))?;
    let signature = body.get("signature").and_then(Value::as_str).unwrap_or_default();
    let Some(own) = own_store_pubkey()? else {
        return Ok(message(409, "dmarket::errors.store_profile", "Create the store profile before collecting telemetry."));
    };
    match crate::telemetry::ingest_error(&report, signature, &own) {
        Ok(true) => Ok(Response::status_json(201, &json!({ "accepted": true }))),
        Ok(false) => Ok(Response::json(&json!({ "accepted": false, "reason": "duplicate-burst" }))),
        Err(error) => Ok(validation("signature", &error)),
    }
}

fn handle_rating_store(req: Request) -> Result<Response, ApiError> {
    let body = body(&req);
    let rating = crate::telemetry::BuyerRating::from_array(&body).map_err(|error| ApiError::unprocessable("dmarket::errors.rating", error))?;
    let signature = body.get("signature").and_then(Value::as_str).unwrap_or_default();
    match crate::telemetry::ingest_rating(&rating, signature) {
        Ok(()) => Ok(Response::status_json(201, &json!({ "stored": true }))),
        Err(error) => Ok(validation("rating", &error)),
    }
}

/// Buyer side of telemetry: sign with the `buyer` key and send to the store's mailbox.
fn handle_buyer_report_install(req: Request) -> Result<Response, ApiError> {
    let body = body(&req);
    let Some(key) = buyer_key(body.get("passphrase").and_then(Value::as_str).unwrap_or_default())? else {
        return Ok(buyer_key_rejected());
    };
    let text = |name: &str| body.get(name).and_then(Value::as_str).map(str::to_string);
    let report = crate::telemetry::InstallReport {
        network_id: dlabs_licensing::domain_separation::NETWORK_ID.to_string(),
        report_id: format!("rep-{}", uuid::Uuid::new_v4()),
        order_id: text("order_id"),
        store_pubkey: text("store_pubkey").unwrap_or_default(),
        product_id: text("product_id").unwrap_or_default(),
        version: text("version").unwrap_or_default(),
        status: text("status").unwrap_or_else(|| "installed".to_string()),
        os: text("os"),
        dlabsos_version: text("dlabsos_version"),
        error_code: text("error_code"),
        error_detail: text("error_detail"),
        reported_at: now(),
        buyer_node_pubkey: key.public_key.clone(),
    };
    let signed = crate::telemetry::sign_install_report(&key, report).map_err(internal)?;
    Ok(Response::status_json(201, &json!({ "report": signed })))
}

fn handle_buyer_report_error(req: Request) -> Result<Response, ApiError> {
    let body = body(&req);
    let Some(key) = buyer_key(body.get("passphrase").and_then(Value::as_str).unwrap_or_default())? else {
        return Ok(buyer_key_rejected());
    };
    let text = |name: &str| body.get(name).and_then(Value::as_str).map(str::to_string);
    let frames: Vec<String> = body
        .get("sanitized_stack_trace")
        .and_then(Value::as_array)
        .map(|frames| frames.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default();
    let error_class = text("error_class").unwrap_or_else(|| "Error".to_string());
    let runtime = text("runtime");
    let fingerprint = crate::telemetry::fingerprint_for(
        &text("product_id").unwrap_or_default(),
        runtime.as_deref().unwrap_or(""),
        &error_class,
        &frames,
    );
    let report = crate::telemetry::ErrorReport {
        network_id: dlabs_licensing::domain_separation::NETWORK_ID.to_string(),
        report_id: format!("err-{}", uuid::Uuid::new_v4()),
        store_pubkey: text("store_pubkey").unwrap_or_default(),
        product_id: text("product_id").unwrap_or_default(),
        version: text("version").unwrap_or_default(),
        runtime,
        error_class,
        message: text("message").unwrap_or_default(),
        sanitized_stack_trace: frames,
        fingerprint,
        buyer_node_pubkey: key.public_key.clone(),
        occurred_at: now(),
    };
    let signed = crate::telemetry::sign_error_report(&key, report).map_err(internal)?;
    Ok(Response::status_json(201, &json!({ "report": signed })))
}

fn handle_buyer_rating(req: Request) -> Result<Response, ApiError> {
    let body = body(&req);
    let Some(key) = buyer_key(body.get("passphrase").and_then(Value::as_str).unwrap_or_default())? else {
        return Ok(buyer_key_rejected());
    };
    let text = |name: &str| body.get(name).and_then(Value::as_str).map(str::to_string);
    let rating = crate::telemetry::BuyerRating {
        network_id: dlabs_licensing::domain_separation::NETWORK_ID.to_string(),
        rating_id: format!("rat-{}", uuid::Uuid::new_v4()),
        product_id: text("product_id").unwrap_or_default(),
        store_pubkey: text("store_pubkey").unwrap_or_default(),
        license_id: text("license_id").unwrap_or_default(),
        buyer_node_pubkey: key.public_key.clone(),
        stars: body.get("stars").and_then(Value::as_i64).unwrap_or(0),
        comment: text("comment"),
        rated_at: now(),
    };
    if !(1..=5).contains(&rating.stars) {
        return Ok(validation("stars", "Rating stars must be between 1 and 5."));
    }
    let signed = crate::telemetry::sign_rating(&key, &rating).map_err(internal)?;
    Ok(Response::status_json(201, &json!({ "rating": signed })))
}

fn buyer_key(passphrase: &str) -> Result<Option<SigningKey>, ApiError> {
    keyvault::unlock(BUYER_ROLE, passphrase)
        .map_err(internal)
        .map(|key| key.map(|key| SigningKey { public_key: key.public_key, seed_hex: key.seed_hex }))
}

fn handle_rating_show(req: Request) -> Result<Response, ApiError> {
    let product_id = req.param("productId").unwrap_or_default().to_string();
    Ok(Response::json(&crate::telemetry::rating_summary(&product_id).map_err(internal)?))
}

fn handle_catalog_seed(req: Request) -> Result<Response, ApiError> {
    // Demo rows are unsigned: an explicit `force` keeps a route call from becoming an accident.
    if body(&req).get("force").and_then(Value::as_bool) != Some(true) {
        return Ok(validation("force", "Seeding the demo catalog requires {\"force\": true}."));
    }
    match crate::seeder::seed(now()) {
        Ok(report) => Ok(Response::json(&report)),
        Err(error) => Ok(message(500, "dmarket::errors.seed", error)),
    }
}

fn handle_catalog_purge(req: Request) -> Result<Response, ApiError> {
    if body(&req).get("force").and_then(Value::as_bool) != Some(true) {
        return Ok(validation("force", "Purging the demo catalog requires {\"force\": true}."));
    }
    match crate::seeder::purge() {
        Ok(report) => Ok(Response::json(&report)),
        Err(error) => Ok(message(500, "dmarket::errors.seed", error)),
    }
}

fn handle_discovery_nearby(_req: Request) -> Result<Response, ApiError> {
    match crate::discovery::nearby(now()) {
        Ok(body) => Ok(Response::json(&body)),
        // Discovery never fails the page: an empty list is the honest answer when the node is quiet.
        Err(error) => {
            dlabs_plugin_sdk::capabilities::log::warn(&format!("DMarket discovery listing failed: {error}"));
            Ok(Response::json(&json!({ "reachable_contacts": [], "nearby_peers": [] })))
        }
    }
}

fn handle_discovery_connect(req: Request) -> Result<Response, ApiError> {
    let body = body(&req);
    let endpoint = body.get("endpoint_id").and_then(Value::as_str).unwrap_or_default().to_string();
    match crate::discovery::connect(&endpoint) {
        Ok(()) => Ok(Response::json(&json!({ "connected": true, "endpoint_id": endpoint }))),
        Err(error) if error.contains("64 lowercase hex") || error.contains("this node") => {
            Ok(validation("endpoint_id", &error))
        }
        Err(error) => Ok(message(502, "dmarket::errors.discovery", error)),
    }
}

fn handle_submissions_index(_req: Request) -> Result<Response, ApiError> {
    Ok(Response::json(&json!({ "submissions": crate::submission::list().map_err(internal)? })))
}

/// The publisher form: one zip plus its storefront fields, delivered locally or to a signer.
fn handle_submissions_store(req: Request) -> Result<Response, ApiError> {
    let parts = req.multipart().map_err(|error| ApiError::bad_request("dmarket::errors.upload", error))?;
    let field = |name: &str| {
        parts
            .iter()
            .find(|part| part.name == name)
            .and_then(|part| String::from_utf8(part.bytes.clone()).ok())
            .map(|text| Value::String(text))
    };
    // A locally installed plugin is packed here, so the form does not ask for a zip the owner already has.
    let local_slug = parts
        .iter()
        .find(|part| part.name == "local_plugin_slug")
        .and_then(|part| String::from_utf8(part.bytes.clone()).ok())
        .map(|slug| slug.trim().to_string())
        .filter(|slug| !slug.is_empty());
    let artifact_bytes = match parts.iter().find(|part| part.name == "artifact") {
        Some(part) => part.bytes.clone(),
        None => match &local_slug {
            Some(slug) => match packages::pack("plugin", slug) {
                Ok(bytes) => bytes,
                Err(error) => {
                    return Ok(validation("local_plugin_slug", &format!("Local plugin not found or cannot be packed: {error}")));
                }
            },
            None => return Ok(validation("artifact", "The artifact field is required.")),
        },
    };
    if artifact_bytes.len() > crate::submission::MAX_ARTIFACT_BYTES {
        return Ok(validation("artifact", "The artifact may not be larger than 64 MB."));
    }
    let Some(manifest) = crate::submission::read_manifest(&artifact_bytes) else {
        return Ok(validation(
            "artifact",
            "The archive has no manifest.json at its root; build it with plugin:pack or widget:pack.",
        ));
    };

    let mut body = serde_json::Map::new();
    if local_slug.is_some()
        && let Some(product_id) = manifest.get("slug").and_then(Value::as_str)
    {
        body.insert("product_id".to_string(), json!(format!("plugin:{product_id}")));
    }
    for name in [
        "publisher_name",
        "product_id",
        "display_name",
        "category",
        "icon",
        "tagline",
        "description",
        "min_kernel",
        "target_signer_endpoint_id",
    ] {
        if let Some(value) = field(name) {
            body.insert(name.to_string(), value);
        }
    }
    for name in ["price_annual_idr", "price_lifetime_idr"] {
        if let Some(part) = parts.iter().find(|part| part.name == name)
            && let Ok(text) = String::from_utf8(part.bytes.clone())
            && let Ok(amount) = text.trim().parse::<i64>()
        {
            body.insert(name.to_string(), json!(amount));
        }
    }
    // The publisher name defaults to this node's own signed store profile.
    if !body.get("publisher_name").and_then(Value::as_str).is_some_and(|name| !name.trim().is_empty())
        && let Some(profile) = crate::store::own_profile().map_err(internal)?
    {
        body.insert("publisher_name".to_string(), json!(profile.display_name));
    }
    let body = Value::Object(body);
    let draft = match crate::submission::validate(&body, &manifest) {
        Ok(draft) => draft,
        Err(message) => return Ok(validation("submission", &message)),
    };
    match crate::submission::create(draft, &artifact_bytes) {
        Ok(row) => Ok(Response::status_json(201, &row)),
        Err(error) => Ok(message(502, "dmarket::errors.submission", error)),
    }
}

fn handle_submission_resend(req: Request) -> Result<Response, ApiError> {
    let submission_id = req.param("submissionId").unwrap_or_default().to_string();
    if crate::submission::find(&submission_id).map_err(internal)?.is_none() {
        return Ok(message(404, "dmarket::errors.submission_missing", "Submission not found."));
    }
    match crate::submission::deliver(&submission_id) {
        Ok(row) => Ok(Response::json(&row)),
        Err(error) if error.contains("reviewed on this node") => Ok(message(
            422,
            "dmarket::errors.submission_local",
            "This submission is reviewed on this node; there is nothing to resend.",
        )),
        Err(error) => Ok(message(502, "dmarket::errors.submission", error)),
    }
}

fn handle_buyer_key_status(_req: Request) -> Result<Response, ApiError> {
    Ok(Response::json(&json!({ "exists": keyvault::exists(BUYER_ROLE) })))
}

fn handle_buyer_key_create(req: Request) -> Result<Response, ApiError> {
    let body = body(&req);
    let passphrase = body.get("passphrase").and_then(Value::as_str).unwrap_or("").to_string();
    if !(14..=512).contains(&passphrase.chars().count()) {
        return Ok(validation(
            "passphrase",
            "The passphrase field must be between 14 and 512 characters.",
        ));
    }
    // The dialog asks for the passphrase twice; the confirmation never travels further than here.
    if let Some(confirmation) = body.get("passphrase_confirmation").and_then(Value::as_str)
        && confirmation != passphrase
    {
        return Ok(validation("passphrase", "The passphrase confirmation does not match."));
    }
    if keyvault::exists(BUYER_ROLE) {
        return Ok(message(
            409,
            "dmarket::errors.buyer_key_exists",
            "This node already has a buyer key.",
        ));
    }
    match keyvault::generate(BUYER_ROLE, &passphrase) {
        Ok(()) => Ok(Response::status_json(201, &json!({ "exists": true }))),
        Err(error) => Ok(message(422, "dmarket::errors.buyer_key", error)),
    }
}

/// Upstream `uploadPaymentProof`: the proof lands in the blob store pinned, and the order keeps its id.
fn handle_payment_proof(req: Request) -> Result<Response, ApiError> {
    let order_id = req.param("orderId").unwrap_or_default().to_string();
    // An unknown order is answered before the body is read: nothing is stored for an order this node does not have.
    if OrderRecords::find(&order_id, "buyer").map_err(internal)?.is_none() {
        return Ok(message(404, "dmarket::errors.order_missing", "Order not found."));
    }
    let parts = req.multipart().map_err(|error| ApiError::bad_request("dmarket::errors.upload", error))?;
    let Some(proof) = parts.into_iter().find(|part| part.name == "proof") else {
        return Ok(validation("proof", "The proof field is required."));
    };
    let mime = proof
        .content_type
        .clone()
        .or_else(|| proof.filename.as_deref().and_then(crate::storefront::mime_for_filename).map(str::to_string))
        .unwrap_or_default();
    if !matches!(mime.as_str(), "image/png" | "image/jpeg" | "image/webp") {
        return Ok(validation("proof", "The proof must be a PNG, JPEG or WebP image."));
    }
    if proof.bytes.len() > crate::storefront::MAX_ASSET_BYTES {
        return Ok(validation("proof", "The proof may not be larger than 4 MB."));
    }
    let id = match p2p::blob::put(&proof.bytes, &mime) {
        Ok(id) => id,
        Err(error) => return Ok(message(502, "dmarket::errors.proof_store", error)),
    };
    let _ = p2p::blob::pin(&id, true);
    Ok(Response::status_json(201, &json!({ "proof_blob_id": id })))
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
    let market = MarketStore::new(&HostTrust);
    let orders: Vec<Value> = OrderRecords::buyer_orders()
        .map_err(internal)?
        .iter()
        .map(|order| {
            let mut entry = order.to_json();
            // The UI marks a free order and shows the channels it may pay into, straight from the signed offer.
            let offer = order
                .request_json
                .get("offer_hash")
                .and_then(Value::as_str)
                .filter(|hash| !hash.is_empty())
                .map(|hash| market.verified_offer_by_hash(hash))
                .transpose()
                .map_err(internal)?
                .flatten();
            entry["free"] = json!(offer.as_ref().is_some_and(|o| o.amount_minor == 0));
            entry["offer"] = match offer {
                Some(offer) => json!({
                    "payment_channels": offer.payment_channels,
                    "seller_endpoint_id": offer.seller_endpoint_id,
                }),
                None => Value::Null,
            };
            Ok(entry)
        })
        .collect::<Result<Vec<_>, ApiError>>()?;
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
        // The hash pins the version the buyer saw; an offer republished since then is a different sale.
        let offer_hash = opt_string(&body, "offer_hash")?;
        if let Some(hash) = &offer_hash
            && !crate::storefront::is_sha256(hash)
        {
            return Err(validation("offer_hash", "The offer hash must be a sha256."));
        }
        Ok((offer_id, offer_hash, term, note, passphrase(&body)?))
    })();
    let (offer_id, offer_hash, term, note, pass) = match parsed {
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

    match OrderService::new(&HostTrust).submit(&offer_id, offer_hash.as_deref(), term, reply, note, &key, now()) {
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
        if let Some(proof) = &proof
            && !crate::storefront::is_sha256(proof)
        {
            return Err(validation("proof_blob_id", "The proof blob id must be a sha256."));
        }
        let channel = match body.get("payment_channel") {
            None | Some(Value::Null) => None,
            Some(value) => {
                let kind = value.get("kind").and_then(Value::as_str).unwrap_or_default();
                if !crate::storefront::CHANNEL_KINDS.contains(&kind) {
                    return Err(validation("payment_channel", "The chosen payment channel is not a known kind."));
                }
                let label = value.get("label").and_then(Value::as_str).unwrap_or_default().trim().to_string();
                if label.is_empty() || label.chars().count() > 64 {
                    return Err(validation("payment_channel", "The chosen payment channel needs a label of at most 64 characters."));
                }
                Some(serde_json::json!({ "kind": kind, "label": label }))
            }
        };
        Ok((reference, claimed_at, amount, proof, channel, passphrase(&body)?))
    })();
    let (reference, claimed_at, amount, proof, channel, pass) = match parsed {
        Ok(parsed) => parsed,
        Err(response) => return Ok(response),
    };

    // The channel must be one the seller signed into this order's offer. Checked before the key is
    // unlocked: a wrong channel is a client error, not a reason to spend an Argon2 unlock.
    if let Some(channel) = &channel {
        let offer_hash = OrderRecords::find(&order_id, "buyer")
            .map_err(internal)?
            .and_then(|row| row.request_json.get("offer_hash").and_then(Value::as_str).map(str::to_string));
        let offered = match offer_hash {
            Some(hash) => MarketStore::new(&HostTrust)
                .verified_offer_by_hash(&hash)
                .map_err(internal)?
                .and_then(|offer| offer.payment_channels)
                .is_some_and(|channels| {
                    crate::storefront::find_channel(
                        &channels,
                        channel["kind"].as_str().unwrap_or_default(),
                        channel["label"].as_str(),
                    )
                    .is_some()
                }),
            None => false,
        };
        if !offered {
            return Ok(message(
                422,
                "dmarket::errors.payment_channel",
                "The chosen payment channel is not offered by the seller for this order.",
            ));
        }
    }

    let Some(key) = unlock_buyer_key(&pass)? else { return Ok(buyer_key_rejected()) };
    let now = now();
    match OrderService::new(&HostTrust).report_payment(&order_id, &reference, claimed_at.unwrap_or(now), amount, proof.as_deref(), channel, &key) {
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
