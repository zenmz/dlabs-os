//! Signed publishing: build a catalog object, sign it with an unlocked signer, ingest it locally, then broadcast.

use dlabs_licensing::canonical::Canonical;
use dlabs_licensing::cert::SignerEndpointBinding;
use dlabs_licensing::domain_separation::{NETWORK_ID, SCHEMA_VERSION};
use dlabs_licensing::signed_struct::SignedStruct;
use dlabs_licensing::store::IngestOutcome;
use dlabs_plugin_sdk::capabilities::p2p;
use serde_json::Value;

use crate::catalog::{CATALOG_APP, CatalogIngestPipeline, CatalogWireCodec, ProductDefinition, VendorOffer, catalog_feed_id};
use crate::order::SigningKey;
use crate::storefront;
use crate::trust::HostTrust;

/// A product as the seller form sends it.
pub struct ProductDraft<'a> {
    pub product_id: &'a str,
    pub display_name: &'a str,
    pub description: &'a str,
    pub available_kinds: Vec<String>,
    pub allowed_terms_days: Option<Vec<i64>>,
    pub min_kernel: &'a str,
    pub max_kernel: Option<&'a str>,
    pub terms_version: &'a str,
    pub terms_hash: &'a str,
    pub status: &'a str,
    pub catalog_version: i64,
    pub publisher_cert_id: &'a str,
    pub category: Option<&'a str>,
    pub tagline: Option<&'a str>,
    pub icon: Option<&'a str>,
    pub bundle_items: Option<Vec<String>>,
    pub screenshots: Option<Vec<String>>,
    pub assets: Option<Vec<Value>>,
}

/// An offer as the seller form sends it; the binding names how buyers dial this node.
pub struct OfferDraft<'a> {
    pub offer_id: &'a str,
    pub seller_cert_id: &'a str,
    pub product_id: &'a str,
    pub kind: &'a str,
    pub term_days: Option<i64>,
    pub currency: &'a str,
    pub amount_minor: i64,
    pub valid_from: i64,
    pub valid_until: i64,
    pub note: Option<&'a str>,
    pub original_amount_minor: Option<i64>,
    pub payment_channels: Option<Vec<Value>>,
    pub endpoint_id: Option<&'a str>,
    pub encryption_pubkey: Option<&'a str>,
}

/// The feed a seller publishes into; `feed_append` alone does not subscribe, so publishing subscribes first.
fn broadcast(app: &str, payload: Value) -> Result<(), String> {
    let feed_id = catalog_feed_id(NETWORK_ID);
    p2p::feed_subscribe(&feed_id, &[])?;
    p2p::feed_append(app, &feed_id, payload.to_string().as_bytes())?;
    Ok(())
}

fn assert_publishable(result: &dlabs_licensing::store::IngestResult, label: &str, id: &str) -> Result<(), String> {
    match result.outcome {
        IngestOutcome::Invalid => Err(format!(
            "{label} {id} was rejected by the local ingest pipeline: {}",
            result.reason.clone().unwrap_or_default()
        )),
        IngestOutcome::Quarantined => Err(format!(
            "{label} {id} is quarantined locally (missing refs: {}) — its cert or product is not known on this node yet.",
            result.reason.clone().unwrap_or_default()
        )),
        _ => Ok(()),
    }
}

/// Signs, ingests and broadcasts a `ProductDefinition`; the caller's key must match `publisher_cert_id`.
pub fn publish_product(key: &SigningKey, draft: ProductDraft<'_>, now: i64) -> Result<ProductDefinition, String> {
    let assets = match draft.assets {
        Some(assets) => Some(storefront::normalize_assets(&assets)?),
        None => None,
    };
    let unsigned = ProductDefinition {
        network_id: NETWORK_ID.to_string(),
        product_id: draft.product_id.to_string(),
        display_name: draft.display_name.to_string(),
        description: draft.description.to_string(),
        available_kinds: draft.available_kinds,
        allowed_terms_days: draft.allowed_terms_days,
        min_kernel: draft.min_kernel.to_string(),
        max_kernel: draft.max_kernel.map(str::to_string),
        terms_version: draft.terms_version.to_string(),
        terms_hash: draft.terms_hash.to_string(),
        status: draft.status.to_string(),
        catalog_version: draft.catalog_version,
        published_at: now,
        publisher_cert_id: draft.publisher_cert_id.to_string(),
        signature: String::new(),
        schema_version: i64::from(SCHEMA_VERSION),
        category: draft.category.map(str::to_string),
        tagline: draft.tagline.map(str::to_string),
        icon: draft.icon.map(str::to_string),
        bundle_items: draft.bundle_items,
        screenshots: draft.screenshots,
        assets,
    };
    let mut signed = unsigned;
    signed.signature = signed.sign_with(&key.seed_hex).map_err(|e| e.to_string())?;

    let result = CatalogIngestPipeline::new(&HostTrust).ingest_product(&signed, now)?;
    assert_publishable(&result, "ProductDefinition", draft.product_id)?;
    broadcast(CATALOG_APP, CatalogWireCodec::encode_product(&signed))?;
    Ok(signed)
}

/// Signs the endpoint binding with the same key, then the offer, ingests and broadcasts both steps.
pub fn publish_offer(key: &SigningKey, draft: OfferDraft<'_>, now: i64) -> Result<VendorOffer, String> {
    let endpoint_id = draft
        .endpoint_id
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .unwrap_or_else(p2p::identity);
    let encryption_pubkey = match draft.encryption_pubkey.filter(|value| !value.is_empty()) {
        Some(value) => value.to_string(),
        // Without a caller-supplied key, this node's own contact entry carries it.
        None => own_encryption_pubkey()?,
    };
    let mut binding = SignerEndpointBinding {
        network_id: NETWORK_ID.to_string(),
        binding_id: format!("binding-{}", draft.offer_id),
        signer_cert_id: draft.seller_cert_id.to_string(),
        signer_pubkey: key.public_key.clone(),
        endpoint_id,
        encryption_pubkey,
        binding_sequence: 1,
        not_before: now - 60,
        not_after: draft.valid_until.max(now + 86400),
        signature_by_signer_key: String::new(),
        signature_by_endpoint_key: None,
        schema_version: SCHEMA_VERSION,
    };
    binding.signature_by_signer_key = binding.sign_with(&key.seed_hex).map_err(|e| e.to_string())?;

    let channels = match draft.payment_channels {
        Some(channels) => Some(storefront::normalize_channels(&channels)?),
        None => None,
    };
    let unsigned = VendorOffer {
        network_id: NETWORK_ID.to_string(),
        offer_id: draft.offer_id.to_string(),
        seller_signer_pubkey: key.public_key.clone(),
        seller_cert_id: draft.seller_cert_id.to_string(),
        signer_endpoint_binding_hash: binding.content_hash().map_err(|e| e.to_string())?,
        seller_endpoint_id: binding.endpoint_id.clone(),
        seller_encryption_pubkey: binding.encryption_pubkey.clone(),
        product_id: draft.product_id.to_string(),
        kind: draft.kind.to_string(),
        term_days: draft.term_days,
        currency: draft.currency.to_string(),
        amount_minor: draft.amount_minor,
        valid_from: draft.valid_from,
        valid_until: draft.valid_until,
        note: draft.note.map(str::to_string),
        signature: String::new(),
        schema_version: i64::from(SCHEMA_VERSION),
        original_amount_minor: draft.original_amount_minor,
        payment_channels: channels,
    };
    let mut signed = unsigned;
    signed.signature = signed.sign_with(&key.seed_hex).map_err(|e| e.to_string())?;

    let result = CatalogIngestPipeline::new(&HostTrust).ingest_offer(&signed, &binding, now)?;
    assert_publishable(&result, "VendorOffer", draft.offer_id)?;
    broadcast(CATALOG_APP, CatalogWireCodec::encode_offer(&signed, &binding))?;
    Ok(signed)
}

/// This node's own encryption pubkey from its contact directory entry.
fn own_encryption_pubkey() -> Result<String, String> {
    let own = p2p::identity();
    let contacts: Vec<Value> = serde_json::from_str(&p2p::contacts()).unwrap_or_default();
    contacts
        .iter()
        .find(|contact| contact.get("endpoint_id").and_then(Value::as_str) == Some(own.as_str()))
        .and_then(|contact| contact.get("enc_pubkey").and_then(Value::as_str))
        .map(str::to_string)
        .ok_or_else(|| "This node has no encryption pubkey in its contact directory; pass encryption_pubkey.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_null_hyphen_free_binding_hash_is_stable_for_the_same_binding() {
        let binding = SignerEndpointBinding {
            network_id: NETWORK_ID.to_string(),
            binding_id: "binding-1".to_string(),
            signer_cert_id: "cert-1".to_string(),
            signer_pubkey: "aa".repeat(32),
            endpoint_id: "bb".repeat(32),
            encryption_pubkey: "cc".repeat(32),
            binding_sequence: 1,
            not_before: 1000,
            not_after: 2000,
            signature_by_signer_key: "dd".to_string(),
            signature_by_endpoint_key: None,
            schema_version: SCHEMA_VERSION,
        };
        assert_eq!(binding.content_hash().unwrap(), binding.clone().content_hash().unwrap());
        assert_eq!(Canonical::sha256_hex(b"abc").len(), 64);
    }
}
