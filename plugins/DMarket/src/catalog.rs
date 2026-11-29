//! DMarket catalog: signed ProductDefinition/VendorOffer, their verifier, ingest pipeline and verified-only store.

use dlabs_licensing::canonical::CanonicalError;
use dlabs_licensing::capability::Capability;
use dlabs_licensing::cert::SignerEndpointBinding;
use dlabs_licensing::domain_separation::{NETWORK_ID, OBJECT_PRODUCT_DEFINITION, OBJECT_VENDOR_OFFER, SCHEMA_VERSION};
use dlabs_licensing::signed_struct::SignedStruct;
use dlabs_licensing::store::{IngestOutcome, IngestResult, StoredCert};
use dlabs_plugin_sdk::capabilities::db;
use serde_json::{Value, json};

use crate::db::{VERIFY_QUARANTINED, VERIFY_VALID, int, json as json_col, now_stamp, opt_int, opt_text, placeholders, text};
use crate::trust::Trust;
use crate::wire::Fields;

pub const STATUS_ACTIVE: &str = "active";
pub const CATALOG_APP: &str = "dmarket-catalog";

/// `CatalogTopic::feedId()`.
pub fn catalog_feed_id(network_id: &str) -> String {
    dlabs_licensing::canonical::Canonical::sha256_hex(format!("dlabsos-dmarket-catalog-v1:{network_id}").as_bytes())
}

// ==========================================
// PRODUCT DEFINITION
// ==========================================

/// Catalog entry published only by an operational admin signer; changes are new objects with a higher `catalog_version`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductDefinition {
    pub network_id: String,
    pub product_id: String,
    pub display_name: String,
    pub description: String,
    pub available_kinds: Vec<String>,
    /// Required when `available_kinds` holds "subscription"; `None` means lifetime only.
    pub allowed_terms_days: Option<Vec<i64>>,
    pub min_kernel: String,
    pub max_kernel: Option<String>,
    pub terms_version: String,
    pub terms_hash: String,
    pub status: String,
    pub catalog_version: i64,
    pub published_at: i64,
    pub publisher_cert_id: String,
    pub signature: String,
    pub schema_version: i64,
    /// Optional storefront metadata, hashed only when present so v1 structs keep identical hashes.
    pub category: Option<String>,
    pub tagline: Option<String>,
    pub icon: Option<String>,
    pub bundle_items: Option<Vec<String>>,
    pub screenshots: Option<Vec<String>>,
    pub assets: Option<Vec<Value>>,
}

impl SignedStruct for ProductDefinition {
    fn object_type(&self) -> &'static str {
        OBJECT_PRODUCT_DEFINITION
    }

    fn payload(&self) -> Result<Value, CanonicalError> {
        let mut base = serde_json::Map::new();
        base.insert("schema_version".into(), json!(self.schema_version));
        base.insert("network_id".into(), json!(self.network_id));
        base.insert("product_id".into(), json!(self.product_id));
        base.insert("display_name".into(), json!(self.display_name));
        base.insert("description".into(), json!(self.description));
        base.insert("available_kinds".into(), json!(self.available_kinds));
        base.insert("allowed_terms_days".into(), json!(self.allowed_terms_days));
        base.insert("compatibility".into(), json!({ "min_kernel": self.min_kernel, "max_kernel": self.max_kernel }));
        base.insert("terms_version".into(), json!(self.terms_version));
        base.insert("terms_hash".into(), json!(self.terms_hash));
        base.insert("status".into(), json!(self.status));
        base.insert("catalog_version".into(), json!(self.catalog_version));
        base.insert("published_at".into(), json!(self.published_at));
        base.insert("publisher_cert_id".into(), json!(self.publisher_cert_id));
        for (key, value) in [
            ("category", &self.category),
            ("tagline", &self.tagline),
            ("icon", &self.icon),
        ] {
            if let Some(value) = value {
                base.insert(key.into(), json!(value));
            }
        }
        for (key, value) in [("bundle_items", &self.bundle_items), ("screenshots", &self.screenshots)] {
            if let Some(value) = value {
                base.insert(key.into(), json!(value));
            }
        }
        if let Some(assets) = &self.assets {
            base.insert("assets".into(), json!(assets));
        }
        Ok(Value::Object(base))
    }
}

impl ProductDefinition {
    pub fn to_array(&self) -> Value {
        let mut value = self.payload().unwrap_or(Value::Null);
        value["signature"] = json!(self.signature);
        value
    }

    pub fn from_array(data: &Value) -> Result<Self, String> {
        let f = Fields(data);
        let compat = data.get("compatibility").cloned().unwrap_or(Value::Null);
        let c = Fields(&compat);
        Ok(Self {
            network_id: f.string("network_id")?,
            product_id: f.string("product_id")?,
            display_name: f.string("display_name")?,
            description: f.string("description")?,
            available_kinds: f.strings("available_kinds")?,
            allowed_terms_days: f.opt_ints("allowed_terms_days")?,
            min_kernel: c.string("min_kernel")?,
            max_kernel: c.opt_string("max_kernel")?,
            terms_version: f.string("terms_version")?,
            terms_hash: f.string("terms_hash")?,
            status: f.string("status")?,
            catalog_version: f.int("catalog_version")?,
            published_at: f.int("published_at")?,
            publisher_cert_id: f.string("publisher_cert_id")?,
            signature: f.string("signature")?,
            schema_version: f.int("schema_version")?,
            category: f.opt_string("category")?,
            tagline: f.opt_string("tagline")?,
            icon: f.opt_string("icon")?,
            bundle_items: f.opt_strings("bundle_items")?,
            screenshots: f.opt_strings("screenshots")?,
            assets: data.get("assets").and_then(Value::as_array).cloned(),
        })
    }

    pub fn is_active(&self) -> bool {
        self.status == STATUS_ACTIVE
    }

    pub fn allows_kind(&self, kind: &str) -> bool {
        self.available_kinds.iter().any(|k| k == kind)
    }

    /// `None` term means lifetime; `None` allowed_terms_days means the product sells no subscriptions.
    pub fn allows_term_days(&self, term_days: Option<i64>) -> bool {
        match term_days {
            None => true,
            Some(days) => self.allowed_terms_days.as_ref().is_some_and(|allowed| allowed.contains(&days)),
        }
    }
}

// ==========================================
// VENDOR OFFER
// ==========================================

/// Sale offer on a ProductDefinition; payment instructions are private and travel in OrderAccepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VendorOffer {
    pub network_id: String,
    pub offer_id: String,
    pub seller_signer_pubkey: String,
    pub seller_cert_id: String,
    pub signer_endpoint_binding_hash: String,
    pub seller_endpoint_id: String,
    pub seller_encryption_pubkey: String,
    pub product_id: String,
    pub kind: String,
    pub term_days: Option<i64>,
    pub currency: String,
    pub amount_minor: i64,
    pub valid_from: i64,
    pub valid_until: i64,
    pub note: Option<String>,
    pub signature: String,
    pub schema_version: i64,
    /// Signed discount anchor and public payment channels, hashed only when present so v1 offers keep their hash.
    pub original_amount_minor: Option<i64>,
    pub payment_channels: Option<Vec<Value>>,
}

impl SignedStruct for VendorOffer {
    fn object_type(&self) -> &'static str {
        OBJECT_VENDOR_OFFER
    }

    fn payload(&self) -> Result<Value, CanonicalError> {
        let mut base = serde_json::Map::new();
        base.insert("schema_version".into(), json!(self.schema_version));
        base.insert("network_id".into(), json!(self.network_id));
        base.insert("offer_id".into(), json!(self.offer_id));
        base.insert("seller_signer_pubkey".into(), json!(self.seller_signer_pubkey));
        base.insert("seller_cert_id".into(), json!(self.seller_cert_id));
        base.insert("signer_endpoint_binding_hash".into(), json!(self.signer_endpoint_binding_hash));
        base.insert("seller_endpoint_id".into(), json!(self.seller_endpoint_id));
        base.insert("seller_encryption_pubkey".into(), json!(self.seller_encryption_pubkey));
        base.insert("product_id".into(), json!(self.product_id));
        base.insert("kind".into(), json!(self.kind));
        base.insert("term_days".into(), json!(self.term_days));
        base.insert("currency".into(), json!(self.currency));
        base.insert("amount_minor".into(), json!(self.amount_minor));
        base.insert("valid_from".into(), json!(self.valid_from));
        base.insert("valid_until".into(), json!(self.valid_until));
        base.insert("note".into(), json!(self.note));
        if let Some(value) = self.original_amount_minor {
            base.insert("original_amount_minor".into(), json!(value));
        }
        if let Some(value) = &self.payment_channels {
            base.insert("payment_channels".into(), json!(value));
        }
        Ok(Value::Object(base))
    }
}

impl VendorOffer {
    pub fn offer_hash(&self) -> String {
        self.content_hash().unwrap_or_default()
    }

    pub fn is_valid_at(&self, timestamp: i64) -> bool {
        timestamp >= self.valid_from && timestamp <= self.valid_until
    }

    pub fn to_array(&self) -> Value {
        let mut value = self.payload().unwrap_or(Value::Null);
        value["signature"] = json!(self.signature);
        value
    }

    pub fn from_array(data: &Value) -> Result<Self, String> {
        let f = Fields(data);
        Ok(Self {
            network_id: f.string("network_id")?,
            offer_id: f.string("offer_id")?,
            seller_signer_pubkey: f.string("seller_signer_pubkey")?,
            seller_cert_id: f.string("seller_cert_id")?,
            signer_endpoint_binding_hash: f.string("signer_endpoint_binding_hash")?,
            seller_endpoint_id: f.string("seller_endpoint_id")?,
            seller_encryption_pubkey: f.string("seller_encryption_pubkey")?,
            product_id: f.string("product_id")?,
            kind: f.string("kind")?,
            term_days: f.opt_int("term_days")?,
            currency: f.string("currency")?,
            amount_minor: f.int("amount_minor")?,
            valid_from: f.int("valid_from")?,
            valid_until: f.int("valid_until")?,
            note: f.opt_string("note")?,
            signature: f.string("signature")?,
            schema_version: f.int("schema_version")?,
            original_amount_minor: f.opt_int("original_amount_minor")?,
            payment_channels: data.get("payment_channels").and_then(Value::as_array).cloned(),
        })
    }
}

// ==========================================
// VERIFY RESULT + VERIFIER
// ==========================================

/// `missing_refs` set means verification stopped on an object not yet arrived: callers quarantine instead of rejecting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogVerifyResult {
    pub valid: bool,
    pub reason: Option<String>,
    pub missing_refs: Option<Vec<String>>,
}

impl CatalogVerifyResult {
    pub fn ok() -> Self {
        Self { valid: true, reason: None, missing_refs: None }
    }

    pub fn invalid(reason: impl Into<String>) -> Self {
        Self { valid: false, reason: Some(reason.into()), missing_refs: None }
    }

    pub fn missing(refs: Vec<String>, reason: impl Into<String>) -> Self {
        Self { valid: false, reason: Some(reason.into()), missing_refs: Some(refs) }
    }

    pub fn is_missing(&self) -> bool {
        self.missing_refs.is_some()
    }
}

/// Pure, fail-closed catalog verification: products need an operational cert, offers an operational or reseller cert.
pub struct CatalogVerifier<'a> {
    trust: &'a dyn Trust,
}

impl<'a> CatalogVerifier<'a> {
    pub fn new(trust: &'a dyn Trust) -> Self {
        Self { trust }
    }

    pub fn verify_product(&self, product: &ProductDefinition, now: i64) -> Result<CatalogVerifyResult, String> {
        if product.network_id != NETWORK_ID {
            return Ok(CatalogVerifyResult::invalid("unknown network_id."));
        }
        let Some(cert) = self.trust.resolve(&product.publisher_cert_id)? else {
            return Ok(CatalogVerifyResult::missing(
                vec![format!("cert:{}", product.publisher_cert_id)],
                "Publisher cert has not arrived — waiting for governance forest catch-up.",
            ));
        };
        let StoredCert::Operational(op) = &cert else {
            return Ok(CatalogVerifyResult::invalid(
                "ProductDefinition is only valid when published by an operational admin signer (not a reseller).",
            ));
        };
        if self.trust.is_revoked(&product.publisher_cert_id)? {
            return Ok(CatalogVerifyResult::invalid("Publisher cert is revoked — its ProductDefinition is no longer verified."));
        }
        let Some(policy) = self.trust.root_policy(op.root_epoch)? else {
            return Ok(CatalogVerifyResult::invalid(format!("Unknown RootPolicy epoch {}.", op.root_epoch)));
        };
        if !cert.is_root_signed_by(&policy) {
            return Ok(CatalogVerifyResult::invalid("Publisher cert is not validly root-signed at its claimed epoch."));
        }
        if !op.is_valid_at(now) {
            return Ok(CatalogVerifyResult::invalid("Publisher cert is not valid at this time (expired or not yet active)."));
        }
        if !op.has_capability(Capability::CatalogPublish) {
            return Ok(CatalogVerifyResult::invalid("Publisher cert lacks the catalog.publish capability."));
        }
        if !op.allows_product(&product.product_id) {
            return Ok(CatalogVerifyResult::invalid("Publisher cert product_scope does not cover this product_id."));
        }
        if !product.signature_valid_for(&product.signature, &op.holder_pubkey) {
            return Ok(CatalogVerifyResult::invalid(
                "ProductDefinition signature is invalid for the publisher cert holder_pubkey.",
            ));
        }
        if let Some(assets) = &product.assets
            && !crate::storefront::is_canonical(&Value::Array(assets.clone()), crate::storefront::normalize_assets(assets))
        {
            return Ok(CatalogVerifyResult::invalid("ProductDefinition assets are malformed."));
        }
        Ok(CatalogVerifyResult::ok())
    }

    pub fn verify_offer(
        &self,
        offer: &VendorOffer,
        binding: &SignerEndpointBinding,
        product: &ProductDefinition,
        now: i64,
    ) -> Result<CatalogVerifyResult, String> {
        if offer.network_id != NETWORK_ID {
            return Ok(CatalogVerifyResult::invalid("unknown network_id."));
        }
        let Some(cert) = self.trust.resolve(&offer.seller_cert_id)? else {
            return Ok(CatalogVerifyResult::missing(
                vec![format!("cert:{}", offer.seller_cert_id)],
                "Seller cert has not arrived — waiting for governance forest catch-up.",
            ));
        };
        if self.trust.is_revoked(&offer.seller_cert_id)? {
            return Ok(CatalogVerifyResult::invalid("Seller cert is revoked — its VendorOffer is no longer verified."));
        }
        let Some(policy) = self.trust.root_policy(cert.root_epoch())? else {
            return Ok(CatalogVerifyResult::invalid(format!("Unknown RootPolicy epoch {}.", cert.root_epoch())));
        };
        if !cert.is_root_signed_by(&policy) {
            return Ok(CatalogVerifyResult::invalid("Seller cert is not validly root-signed at its claimed epoch."));
        }
        if !cert.is_valid_at(now) {
            return Ok(CatalogVerifyResult::invalid("Seller cert is not valid at this time (expired or not yet active)."));
        }
        if let StoredCert::Operational(op) = &cert
            && !op.has_capability(Capability::CatalogPublish)
        {
            return Ok(CatalogVerifyResult::invalid("Seller cert (operational admin) lacks the catalog.publish capability."));
        }
        if !cert.allows_product(&offer.product_id) {
            return Ok(CatalogVerifyResult::invalid("Seller cert product_scope does not cover the offer product_id."));
        }
        if let StoredCert::Reseller(reseller) = &cert {
            if !reseller.allows_kind(&offer.kind) {
                return Ok(CatalogVerifyResult::invalid("Offer kind is outside the reseller cert allowed_kinds."));
            }
            if let (Some(term), Some(max)) = (offer.term_days, reseller.max_subscription_days)
                && term > max
            {
                return Ok(CatalogVerifyResult::invalid("Offer term_days exceeds the reseller cert max_subscription_days."));
            }
        }
        if cert.holder_pubkey() != offer.seller_signer_pubkey {
            return Ok(CatalogVerifyResult::invalid(
                "Offer seller_signer_pubkey does not match the seller cert holder_pubkey.",
            ));
        }
        if !offer.signature_valid_for(&offer.signature, &offer.seller_signer_pubkey) {
            return Ok(CatalogVerifyResult::invalid("VendorOffer signature is invalid for seller_signer_pubkey."));
        }
        // Expiry is a sale window, not a forgery: an expired version still verifies and serves as history.
        if now < offer.valid_from {
            return Ok(CatalogVerifyResult::invalid("Offer is not valid now (not yet started)."));
        }
        if !binding.is_fully_valid() {
            return Ok(CatalogVerifyResult::invalid("SignerEndpointBinding is invalid (signature_by_signer_key failed)."));
        }
        if binding.signer_pubkey != offer.seller_signer_pubkey {
            return Ok(CatalogVerifyResult::invalid(
                "SignerEndpointBinding signer_pubkey does not match the offer seller_signer_pubkey.",
            ));
        }
        if binding.endpoint_id != offer.seller_endpoint_id {
            return Ok(CatalogVerifyResult::invalid(
                "SignerEndpointBinding endpoint_id does not match the offer seller_endpoint_id.",
            ));
        }
        if binding.encryption_pubkey != offer.seller_encryption_pubkey {
            return Ok(CatalogVerifyResult::invalid(
                "SignerEndpointBinding encryption_pubkey does not match the offer seller_encryption_pubkey.",
            ));
        }
        if binding.content_hash().ok().as_deref() != Some(offer.signer_endpoint_binding_hash.as_str()) {
            return Ok(CatalogVerifyResult::invalid(
                "Offer signer_endpoint_binding_hash does not match the attached binding.",
            ));
        }
        if !binding.is_valid_at(now) {
            return Ok(CatalogVerifyResult::invalid("SignerEndpointBinding is not valid at this time."));
        }
        if offer.product_id != product.product_id {
            return Ok(CatalogVerifyResult::invalid("Offer product_id does not match the resolved ProductDefinition."));
        }
        if !product.is_active() {
            return Ok(CatalogVerifyResult::invalid("ProductDefinition is retired — no new offers may be verified."));
        }
        if !product.allows_kind(&offer.kind) {
            return Ok(CatalogVerifyResult::invalid("Offer kind is not in the ProductDefinition available_kinds."));
        }
        if !product.allows_term_days(offer.term_days) {
            return Ok(CatalogVerifyResult::invalid("Offer term_days is not in the ProductDefinition allowed_terms_days."));
        }
        if let Some(channels) = &offer.payment_channels
            && !crate::storefront::is_canonical(&Value::Array(channels.clone()), crate::storefront::normalize_channels(channels))
        {
            return Ok(CatalogVerifyResult::invalid("Offer payment_channels are malformed."));
        }
        Ok(CatalogVerifyResult::ok())
    }
}

// ==========================================
// WIRE CODEC
// ==========================================

pub const KIND_PRODUCT: &str = "product-definition";
pub const KIND_OFFER: &str = "vendor-offer";

/// A decoded catalog feed envelope.
#[derive(Debug, Clone)]
pub enum CatalogEnvelope {
    Product(ProductDefinition),
    Offer { offer: VendorOffer, binding: SignerEndpointBinding },
}

/// Offer envelopes embed the full SignerEndpointBinding; the verifier checks the hash against it.
pub struct CatalogWireCodec;

impl CatalogWireCodec {
    pub fn encode_product(product: &ProductDefinition) -> Value {
        json!({ "kind": KIND_PRODUCT, "data": product.to_array() })
    }

    pub fn encode_offer(offer: &VendorOffer, binding: &SignerEndpointBinding) -> Value {
        json!({ "kind": KIND_OFFER, "data": offer.to_array(), "signer_endpoint_binding": binding })
    }

    /// `None` for unknown kinds or malformed data.
    pub fn decode_envelope(frame: &Value) -> Option<CatalogEnvelope> {
        let data = frame.get("data").filter(|d| d.is_object())?;
        match frame.get("kind").and_then(Value::as_str)? {
            KIND_PRODUCT => ProductDefinition::from_array(data).ok().map(CatalogEnvelope::Product),
            KIND_OFFER => {
                let binding = frame.get("signer_endpoint_binding").filter(|b| b.is_object())?;
                Some(CatalogEnvelope::Offer {
                    offer: VendorOffer::from_array(data).ok()?,
                    binding: serde_json::from_value(binding.clone()).ok()?,
                })
            }
            _ => None,
        }
    }
}

// ==========================================
// INGEST PIPELINE
// ==========================================

const PRODUCT_COLUMNS: &str = "content_hash, schema_version, network_id, product_id, display_name, description, \
    available_kinds, allowed_terms_days, min_kernel, max_kernel, terms_version, terms_hash, status, catalog_version, \
    published_at, publisher_cert_id, signature, verify_status, missing_refs, category, tagline, icon, bundle_items, \
    screenshots, assets";

const OFFER_COLUMNS: &str = "content_hash, schema_version, network_id, offer_id, seller_signer_pubkey, seller_cert_id, \
    signer_endpoint_binding_hash, seller_endpoint_id, seller_encryption_pubkey, product_id, kind, term_days, currency, \
    amount_minor, valid_from, valid_until, note, signature, signer_endpoint_binding_json, verify_status, missing_refs, \
    original_amount_minor, payment_channels";

fn product_from_row(row: &db::DbRow) -> Result<ProductDefinition, String> {
    let allowed = json_col(row, "allowed_terms_days");
    Ok(ProductDefinition {
        network_id: text(row, "network_id"),
        product_id: text(row, "product_id"),
        display_name: text(row, "display_name"),
        description: text(row, "description"),
        available_kinds: serde_json::from_value(json_col(row, "available_kinds")).map_err(|e| e.to_string())?,
        allowed_terms_days: if allowed.is_null() { None } else { Some(serde_json::from_value(allowed).map_err(|e| e.to_string())?) },
        min_kernel: text(row, "min_kernel"),
        max_kernel: opt_text(row, "max_kernel"),
        terms_version: text(row, "terms_version"),
        terms_hash: text(row, "terms_hash"),
        status: text(row, "status"),
        catalog_version: int(row, "catalog_version"),
        published_at: int(row, "published_at"),
        publisher_cert_id: text(row, "publisher_cert_id"),
        signature: text(row, "signature"),
        schema_version: int(row, "schema_version"),
        category: opt_text(row, "category"),
        tagline: opt_text(row, "tagline"),
        icon: opt_text(row, "icon"),
        bundle_items: opt_string_list(row, "bundle_items"),
        screenshots: opt_string_list(row, "screenshots"),
        assets: opt_json_list(row, "assets"),
    })
}

fn offer_from_row(row: &db::DbRow) -> VendorOffer {
    VendorOffer {
        network_id: text(row, "network_id"),
        offer_id: text(row, "offer_id"),
        seller_signer_pubkey: text(row, "seller_signer_pubkey"),
        seller_cert_id: text(row, "seller_cert_id"),
        signer_endpoint_binding_hash: text(row, "signer_endpoint_binding_hash"),
        seller_endpoint_id: text(row, "seller_endpoint_id"),
        seller_encryption_pubkey: text(row, "seller_encryption_pubkey"),
        product_id: text(row, "product_id"),
        kind: text(row, "kind"),
        term_days: opt_int(row, "term_days"),
        currency: text(row, "currency"),
        amount_minor: int(row, "amount_minor"),
        valid_from: int(row, "valid_from"),
        valid_until: int(row, "valid_until"),
        note: opt_text(row, "note"),
        signature: text(row, "signature"),
        schema_version: int(row, "schema_version"),
        original_amount_minor: opt_int(row, "original_amount_minor"),
        payment_channels: opt_json_list(row, "payment_channels"),
    }
}

fn opt_string_list(row: &db::DbRow, column: &str) -> Option<Vec<String>> {
    let value = json_col(row, column);
    serde_json::from_value::<Vec<String>>(value).ok()
}

fn opt_json_list(row: &db::DbRow, column: &str) -> Option<Vec<Value>> {
    let value = json_col(row, column);
    serde_json::from_value::<Vec<Value>>(value).ok()
}

fn save_product(product: &ProductDefinition, status: &str, missing: Option<&[String]>) -> Result<(), String> {
    let now = now_stamp();
    let kinds = json!(product.available_kinds).to_string();
    let allowed = product.allowed_terms_days.as_ref().map(|d| json!(d).to_string()).unwrap_or_default();
    let missing = missing.map(|m| json!(m).to_string()).unwrap_or_default();
    db::execute(
        &format!(
            "INSERT INTO dmarket_catalog_products ({PRODUCT_COLUMNS}, created_at, updated_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, NULLIF(?, ''), ?, NULLIF(?, ''), ?, ?, ?, ?, ?, ?, ?, ?, NULLIF(?, ''), \
                     NULLIF(?, ''), NULLIF(?, ''), NULLIF(?, ''), NULLIF(?, ''), NULLIF(?, ''), NULLIF(?, ''), ?, ?)"
        ),
        &[
            &product.content_hash().map_err(|e| e.to_string())?,
            &product.schema_version.to_string(),
            &product.network_id,
            &product.product_id,
            &product.display_name,
            &product.description,
            &kinds,
            &allowed,
            &product.min_kernel,
            product.max_kernel.as_deref().unwrap_or(""),
            &product.terms_version,
            &product.terms_hash,
            &product.status,
            &product.catalog_version.to_string(),
            &product.published_at.to_string(),
            &product.publisher_cert_id,
            &product.signature,
            status,
            &missing,
            &json_opt(product.category.as_deref()),
            &json_opt(product.tagline.as_deref()),
            &json_opt(product.icon.as_deref()),
            &list_opt(product.bundle_items.as_ref()),
            &list_opt(product.screenshots.as_ref()),
            &list_opt(product.assets.as_ref()),
            &now,
            &now,
        ],
    )?;
    Ok(())
}

fn save_offer(offer: &VendorOffer, binding: &SignerEndpointBinding, status: &str, missing: Option<&[String]>) -> Result<(), String> {
    let now = now_stamp();
    let binding_json = serde_json::to_string(binding).map_err(|e| e.to_string())?;
    let missing = missing.map(|m| json!(m).to_string()).unwrap_or_default();
    let term = offer.term_days.map(|d| d.to_string()).unwrap_or_default();
    db::execute(
        &format!(
            "INSERT INTO dmarket_catalog_offers ({OFFER_COLUMNS}, created_at, updated_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NULLIF(?, ''), ?, ?, ?, ?, NULLIF(?, ''), ?, ?, ?, NULLIF(?, ''), \
                     NULLIF(?, ''), NULLIF(?, ''), ?, ?)"
        ),
        &[
            &offer.offer_hash(),
            &offer.schema_version.to_string(),
            &offer.network_id,
            &offer.offer_id,
            &offer.seller_signer_pubkey,
            &offer.seller_cert_id,
            &offer.signer_endpoint_binding_hash,
            &offer.seller_endpoint_id,
            &offer.seller_encryption_pubkey,
            &offer.product_id,
            &offer.kind,
            &term,
            &offer.currency,
            &offer.amount_minor.to_string(),
            &offer.valid_from.to_string(),
            &offer.valid_until.to_string(),
            offer.note.as_deref().unwrap_or(""),
            &offer.signature,
            &binding_json,
            status,
            &missing,
            &offer.original_amount_minor.map(|v| v.to_string()).unwrap_or_default(),
            &list_opt(offer.payment_channels.as_ref()),
            &now,
            &now,
        ],
    )?;
    Ok(())
}

fn json_opt(value: Option<&str>) -> String {
    value.unwrap_or_default().to_string()
}

fn list_opt<T: serde::Serialize>(value: Option<&Vec<T>>) -> String {
    value.map(|v| json!(v).to_string()).unwrap_or_default()
}

/// Removes the demo catalog rows (`signature` prefixed `seed-`) of one product; real rows never match.
pub fn purge_seed_rows(product_id: &str) -> Result<(), String> {
    db::execute("DELETE FROM dmarket_catalog_products WHERE product_id = ? AND signature LIKE 'seed-%'", &[product_id])?;
    db::execute("DELETE FROM dmarket_catalog_offers WHERE product_id = ? AND signature LIKE 'seed-%'", &[product_id])?;
    Ok(())
}

/// Verifies before persisting: missing certs quarantine, invalid objects are rejected for good.
pub struct CatalogIngestPipeline<'a> {
    trust: &'a dyn Trust,
}

impl<'a> CatalogIngestPipeline<'a> {
    pub fn new(trust: &'a dyn Trust) -> Self {
        Self { trust }
    }

    pub fn ingest_product(&self, product: &ProductDefinition, now: i64) -> Result<IngestResult, String> {
        if product.network_id != NETWORK_ID {
            return Ok(IngestResult::invalid("unknown network_id"));
        }
        if product.schema_version != i64::from(SCHEMA_VERSION) {
            return Ok(IngestResult::invalid("unknown schema_version"));
        }
        let hash = product.content_hash().map_err(|e| e.to_string())?;
        if crate::db::count("SELECT COUNT(*) FROM dmarket_catalog_products WHERE content_hash = ?", &[&hash])? > 0 {
            return Ok(IngestResult::duplicate(hash));
        }
        let result = CatalogVerifier::new(self.trust).verify_product(product, now)?;
        if let Some(refs) = &result.missing_refs {
            save_product(product, VERIFY_QUARANTINED, Some(refs))?;
            return Ok(IngestResult::quarantined(hash, refs.join(",")));
        }
        if !result.valid {
            return Ok(IngestResult::invalid(result.reason.unwrap_or_else(|| "ProductDefinition rejected by verifier.".into())));
        }
        save_product(product, VERIFY_VALID, None)?;
        // A genuinely signed product takes over from the curated demo rows of its product_id.
        purge_seed_rows(&product.product_id)?;
        Ok(IngestResult::valid(hash))
    }

    pub fn ingest_offer(&self, offer: &VendorOffer, binding: &SignerEndpointBinding, now: i64) -> Result<IngestResult, String> {
        if offer.network_id != NETWORK_ID {
            return Ok(IngestResult::invalid("unknown network_id"));
        }
        if offer.schema_version != i64::from(SCHEMA_VERSION) {
            return Ok(IngestResult::invalid("unknown schema_version"));
        }
        let hash = offer.offer_hash();
        if crate::db::count("SELECT COUNT(*) FROM dmarket_catalog_offers WHERE content_hash = ?", &[&hash])? > 0 {
            return Ok(IngestResult::duplicate(hash));
        }
        let Some(product) = latest_valid_product(&offer.product_id)? else {
            let refs = vec![format!("product:{}", offer.product_id)];
            save_offer(offer, binding, VERIFY_QUARANTINED, Some(&refs))?;
            return Ok(IngestResult::quarantined(hash, refs.join(",")));
        };
        let result = CatalogVerifier::new(self.trust).verify_offer(offer, binding, &product, now)?;
        if let Some(refs) = &result.missing_refs {
            save_offer(offer, binding, VERIFY_QUARANTINED, Some(refs))?;
            return Ok(IngestResult::quarantined(hash, refs.join(",")));
        }
        if !result.valid {
            return Ok(IngestResult::invalid(result.reason.unwrap_or_else(|| "VendorOffer rejected by verifier.".into())));
        }
        save_offer(offer, binding, VERIFY_VALID, None)?;
        // Storefront images travel with the seller: prefetch the QRIS code it promised, and a product's
        // assets only when the offer comes from the publisher itself.
        for channel in offer.payment_channels.iter().flatten() {
            if let Some(id) = channel.get("qris_blob_id").and_then(Value::as_str) {
                crate::blobs::queue_pull(&offer.seller_endpoint_id, id);
            }
        }
        if offer.seller_cert_id == product.publisher_cert_id {
            for asset in product.assets.iter().flatten() {
                if let Some(id) = asset.get("blob_id").and_then(Value::as_str) {
                    crate::blobs::queue_pull(&offer.seller_endpoint_id, id);
                }
            }
        }
        Ok(IngestResult::valid(hash))
    }

    /// Re-ingests quarantined rows until no progress.
    pub fn reprocess_quarantine(&self, now: i64) -> Result<Vec<IngestResult>, String> {
        let mut all = Vec::new();
        loop {
            let mut progressed = false;
            let rows = db::query(
                &format!("SELECT {PRODUCT_COLUMNS} FROM dmarket_catalog_products WHERE verify_status = ?"),
                &[VERIFY_QUARANTINED],
            )?;
            for row in rows {
                let product = product_from_row(&row)?;
                db::execute("DELETE FROM dmarket_catalog_products WHERE content_hash = ?", &[&text(&row, "content_hash")])?;
                let result = self.ingest_product(&product, now)?;
                progressed |= result.outcome == IngestOutcome::Valid;
                all.push(result);
            }
            let rows = db::query(
                &format!("SELECT {OFFER_COLUMNS} FROM dmarket_catalog_offers WHERE verify_status = ?"),
                &[VERIFY_QUARANTINED],
            )?;
            for row in rows {
                let offer = offer_from_row(&row);
                let binding: SignerEndpointBinding =
                    serde_json::from_value(json_col(&row, "signer_endpoint_binding_json")).map_err(|e| e.to_string())?;
                db::execute("DELETE FROM dmarket_catalog_offers WHERE content_hash = ?", &[&text(&row, "content_hash")])?;
                let result = self.ingest_offer(&offer, &binding, now)?;
                progressed |= result.outcome == IngestOutcome::Valid;
                all.push(result);
            }
            if !progressed {
                return Ok(all);
            }
        }
    }
}

/// Deletes every row of a revoked cert regardless of `verify_status`: quarantined rows of a revoked cert never heal.
pub fn purge_revoked_cert(cert_id: &str) -> Result<u64, String> {
    Ok(db::execute("DELETE FROM dmarket_catalog_products WHERE publisher_cert_id = ?", &[cert_id])?
        + db::execute("DELETE FROM dmarket_catalog_offers WHERE seller_cert_id = ?", &[cert_id])?)
}

/// Latest `valid` ProductDefinition of `product_id` (the ingest-time lookup; revocation is enforced by the purge).
pub fn latest_valid_product(product_id: &str) -> Result<Option<ProductDefinition>, String> {
    db::query(
        &format!(
            "SELECT {PRODUCT_COLUMNS} FROM dmarket_catalog_products WHERE product_id = ? AND verify_status = ? \
             ORDER BY catalog_version DESC LIMIT 1"
        ),
        &[product_id, VERIFY_VALID],
    )?
    .first()
    .map(product_from_row)
    .transpose()
}

// ==========================================
// MARKET STORE
// ==========================================

/// Query facade returning only verified objects from non-revoked certs.
pub struct MarketStore<'a> {
    trust: &'a dyn Trust,
}

impl<'a> MarketStore<'a> {
    pub fn new(trust: &'a dyn Trust) -> Self {
        Self { trust }
    }

    /// Latest verified ProductDefinition of `product_id`.
    pub fn verified_product(&self, product_id: &str) -> Result<Option<ProductDefinition>, String> {
        let revoked = self.trust.revoked_cert_ids()?;
        let sql = format!(
            "SELECT {PRODUCT_COLUMNS} FROM dmarket_catalog_products WHERE product_id = ? AND verify_status = ? \
             AND publisher_cert_id NOT IN ({}) ORDER BY catalog_version DESC LIMIT 1",
            placeholders(revoked.len())
        );
        let mut params: Vec<&str> = vec![product_id, VERIFY_VALID];
        params.extend(revoked.iter().map(String::as_str));
        db::query(&sql, &params)?.first().map(product_from_row).transpose()
    }

    /// Highest verified version of each product_id, ordered by product_id.
    pub fn verified_products(&self) -> Result<Vec<ProductDefinition>, String> {
        let revoked = self.trust.revoked_cert_ids()?;
        let sql = format!(
            "SELECT {PRODUCT_COLUMNS} FROM dmarket_catalog_products WHERE verify_status = ? \
             AND publisher_cert_id NOT IN ({}) ORDER BY product_id, catalog_version DESC",
            placeholders(revoked.len())
        );
        let mut params: Vec<&str> = vec![VERIFY_VALID];
        params.extend(revoked.iter().map(String::as_str));
        let mut products: Vec<ProductDefinition> = Vec::new();
        for row in db::query(&sql, &params)? {
            let product = product_from_row(&row)?;
            if products.last().is_none_or(|p| p.product_id != product.product_id) {
                products.push(product);
            }
        }
        Ok(products)
    }

    /// `offer_id` is the human identifier the buyer picks, distinct from the content-addressed offer hash.
    /// Every verified, already-started version of an `offer_id`, newest first.
    pub fn versions(&self, offer_id: &str, now: i64) -> Result<Vec<VendorOffer>, String> {
        let revoked = self.trust.revoked_cert_ids()?;
        let now = now.to_string();
        let sql = format!(
            "SELECT {OFFER_COLUMNS} FROM dmarket_catalog_offers WHERE offer_id = ? AND verify_status = ? \
             AND seller_cert_id NOT IN ({}) AND valid_from <= ? \
             ORDER BY valid_from DESC, valid_until ASC, content_hash ASC",
            placeholders(revoked.len())
        );
        let mut params: Vec<&str> = vec![offer_id, VERIFY_VALID];
        params.extend(revoked.iter().map(String::as_str));
        params.push(&now);
        Ok(db::query(&sql, &params)?.iter().map(offer_from_row).collect())
    }

    /// The current version of `offer_id`; `None` when two sellers share the id, because the buyer must say which.
    pub fn verified_offer_by_id(&self, offer_id: &str, now: i64) -> Result<Option<VendorOffer>, String> {
        let versions = self.versions(offer_id, now)?;
        let mut sellers: Vec<&str> = versions.iter().map(|o| o.seller_cert_id.as_str()).collect();
        sellers.sort();
        sellers.dedup();
        if sellers.len() > 1 {
            return Ok(None);
        }
        Ok(versions.into_iter().next())
    }

    /// Whether this exact version is the one currently on sale for its seller.
    pub fn is_current_offer(&self, offer: &VendorOffer, now: i64) -> Result<bool, String> {
        if offer.valid_until <= offer.valid_from {
            return Ok(false);
        }
        let head = self
            .versions(&offer.offer_id, now)?
            .into_iter()
            .find(|candidate| candidate.seller_cert_id == offer.seller_cert_id);
        Ok(head.is_some_and(|head| head.offer_hash() == offer.offer_hash()))
    }

    /// Whether the offer behind `offer_hash` costs nothing (a free grant), when it is still verified.
    pub fn is_free_offer(&self, offer_hash: &str, now: Option<i64>) -> Result<bool, String> {
        let Some(offer) = self.verified_offer_by_hash(offer_hash)? else { return Ok(false) };
        if let Some(now) = now
            && !offer.is_valid_at(now)
        {
            return Ok(false);
        }
        Ok(offer.amount_minor == 0)
    }

    /// Whether any verified version of the product sells `days`-day subscriptions.
    pub fn product_allowed_term_days(&self, product_id: &str, days: i64) -> Result<bool, String> {
        Ok(self.verified_product(product_id)?.is_some_and(|p| p.allows_term_days(Some(days))))
    }

    pub fn verified_offer_by_hash(&self, offer_hash: &str) -> Result<Option<VendorOffer>, String> {
        self.first_offer("content_hash = ?", offer_hash)
    }

    fn first_offer(&self, condition: &str, value: &str) -> Result<Option<VendorOffer>, String> {
        let revoked = self.trust.revoked_cert_ids()?;
        let sql = format!(
            "SELECT {OFFER_COLUMNS} FROM dmarket_catalog_offers WHERE {condition} AND verify_status = ? \
             AND seller_cert_id NOT IN ({}) LIMIT 1",
            placeholders(revoked.len())
        );
        let mut params: Vec<&str> = vec![value, VERIFY_VALID];
        params.extend(revoked.iter().map(String::as_str));
        Ok(db::query(&sql, &params)?.first().map(offer_from_row))
    }

    /// Every offer on sale now, one current version per `(seller, offer_id)`; used by discovery.
    pub fn verified_offers(&self, now: i64) -> Result<Vec<VendorOffer>, String> {
        let revoked = self.trust.revoked_cert_ids()?;
        let now_text = now.to_string();
        let sql = format!(
            "SELECT {OFFER_COLUMNS} FROM dmarket_catalog_offers WHERE verify_status = ? \
             AND seller_cert_id NOT IN ({}) AND valid_from <= ? \
             ORDER BY valid_from DESC, valid_until ASC, content_hash ASC",
            placeholders(revoked.len())
        );
        let mut params: Vec<&str> = vec![VERIFY_VALID];
        params.extend(revoked.iter().map(String::as_str));
        params.push(&now_text);
        let mut seen: Vec<(String, String)> = Vec::new();
        let mut offers = Vec::new();
        for offer in db::query(&sql, &params)?.iter().map(offer_from_row) {
            let key = (offer.seller_cert_id.clone(), offer.offer_id.clone());
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            if offer.valid_until >= now && offer.valid_until > offer.valid_from {
                offers.push(offer);
            }
        }
        Ok(offers)
    }

    /// The version on sale now for each `(seller, offer_id)` of `product_id`, newest first.
    pub fn offers_for_product(&self, product_id: &str, now: i64) -> Result<Vec<VendorOffer>, String> {
        let revoked = self.trust.revoked_cert_ids()?;
        let now_text = now.to_string();
        let sql = format!(
            "SELECT {OFFER_COLUMNS} FROM dmarket_catalog_offers WHERE product_id = ? AND verify_status = ? \
             AND seller_cert_id NOT IN ({}) AND valid_from <= ? \
             ORDER BY valid_from DESC, valid_until ASC, content_hash ASC",
            placeholders(revoked.len())
        );
        let mut params: Vec<&str> = vec![product_id, VERIFY_VALID];
        params.extend(revoked.iter().map(String::as_str));
        params.push(&now_text);
        let mut seen: Vec<(String, String)> = Vec::new();
        let mut offers = Vec::new();
        for offer in db::query(&sql, &params)?.iter().map(offer_from_row) {
            let key = (offer.seller_cert_id.clone(), offer.offer_id.clone());
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            if offer.valid_until >= now && offer.valid_until > offer.valid_from {
                offers.push(offer);
            }
        }
        Ok(offers)
    }

    /// Same gate as `verified_*` so the summary never overstates what is buyable.
    pub fn status_summary(&self) -> Result<Value, String> {
        let revoked = self.trust.revoked_cert_ids()?;
        let list = placeholders(revoked.len());
        let mut params: Vec<&str> = vec![VERIFY_VALID];
        params.extend(revoked.iter().map(String::as_str));
        Ok(json!({
            "products_valid": crate::db::count(
                &format!("SELECT COUNT(*) FROM dmarket_catalog_products WHERE verify_status = ? AND publisher_cert_id NOT IN ({list})"),
                &params,
            )?,
            "products_quarantined": crate::db::count(
                "SELECT COUNT(*) FROM dmarket_catalog_products WHERE verify_status = ?",
                &[VERIFY_QUARANTINED],
            )?,
            "offers_valid": crate::db::count(
                &format!("SELECT COUNT(*) FROM dmarket_catalog_offers WHERE verify_status = ? AND seller_cert_id NOT IN ({list})"),
                &params,
            )?,
            "offers_quarantined": crate::db::count(
                "SELECT COUNT(*) FROM dmarket_catalog_offers WHERE verify_status = ?",
                &[VERIFY_QUARANTINED],
            )?,
        }))
    }

    /// Seller cert of a verified offer, read locally (never from a counterparty-sent field).
    pub fn seller_cert_for_offer_hash(offer_hash: &str) -> Result<Option<String>, String> {
        Ok(db::query("SELECT seller_cert_id FROM dmarket_catalog_offers WHERE content_hash = ?", &[offer_hash])?
            .first()
            .and_then(|row| opt_text(row, "seller_cert_id")))
    }
}
