//! DMarket Catalog: Signed ProductDefinition, VendorOffer, and MarketStore persistence.

use dlabs_licensing::canonical::Canonical;
use dlabs_licensing::domain_separation::{NETWORK_ID, OBJECT_PRODUCT_DEFINITION, OBJECT_VENDOR_OFFER, SCHEMA_VERSION, TAG};
use dlabs_plugin_sdk::capabilities::db;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

// ==========================================
// PRODUCT DEFINITION
// ==========================================
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProductDefinition {
    pub network_id: String,
    pub product_id: String,
    pub display_name: String,
    pub description: Option<String>,
    pub available_kinds: Vec<String>,
    pub allowed_terms_days: Option<Vec<u32>>,
    pub min_kernel: String,
    pub max_kernel: Option<String>,
    pub terms_version: String,
    pub terms_hash: String,
    pub status: String,
    pub catalog_version: u32,
    pub published_at: i64,
    pub publisher_cert_id: String,
    #[serde(default)]
    pub signature: String,
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
}

fn default_schema_version() -> u32 {
    SCHEMA_VERSION
}

impl ProductDefinition {
    pub fn payload(&self) -> Value {
        json!({
            "schema_version": self.schema_version,
            "network_id": self.network_id,
            "product_id": self.product_id,
            "display_name": self.display_name,
            "description": self.description,
            "available_kinds": self.available_kinds,
            "allowed_terms_days": self.allowed_terms_days,
            "compatibility": {
                "min_kernel": self.min_kernel,
                "max_kernel": self.max_kernel,
            },
            "terms_version": self.terms_version,
            "terms_hash": self.terms_hash,
            "status": self.status,
            "catalog_version": self.catalog_version,
            "published_at": self.published_at,
            "publisher_cert_id": self.publisher_cert_id,
        })
    }

    pub fn content_hash(&self) -> Result<String, String> {
        let canonical_str = Canonical::encode(&self.payload()).map_err(|e| e.to_string())?;
        Ok(Canonical::sha256_hex(canonical_str.as_bytes()))
    }

    pub fn signing_bytes(&self) -> Result<Vec<u8>, String> {
        Canonical::signing_bytes(TAG, OBJECT_PRODUCT_DEFINITION, &self.payload()).map_err(|e| e.to_string())
    }

    pub fn sign(&mut self, seed_hex: &str) -> Result<(), String> {
        let bytes = self.signing_bytes()?;
        self.signature = Canonical::sign(&bytes, seed_hex).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn verify_signature(&self, public_key_hex: &str) -> bool {
        if self.signature.is_empty() {
            return false;
        }
        match self.signing_bytes() {
            Ok(bytes) => Canonical::verify(&bytes, &self.signature, public_key_hex),
            Err(_) => false,
        }
    }
}

// ==========================================
// VENDOR OFFER
// ==========================================
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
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
    pub term_days: Option<u32>,
    pub currency: String,
    pub amount_minor: u64,
    pub valid_from: i64,
    pub valid_until: i64,
    pub note: Option<String>,
    #[serde(default)]
    pub signature: String,
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
}

impl VendorOffer {
    pub fn payload(&self) -> Value {
        json!({
            "schema_version": self.schema_version,
            "network_id": self.network_id,
            "offer_id": self.offer_id,
            "seller_signer_pubkey": self.seller_signer_pubkey,
            "seller_cert_id": self.seller_cert_id,
            "signer_endpoint_binding_hash": self.signerEndpointBindingHash(),
            "seller_endpoint_id": self.seller_endpoint_id,
            "seller_encryption_pubkey": self.seller_encryption_pubkey,
            "product_id": self.product_id,
            "kind": self.kind,
            "term_days": self.term_days,
            "currency": self.currency,
            "amount_minor": self.amount_minor,
            "valid_from": self.valid_from,
            "valid_until": self.valid_until,
            "note": self.note,
        })
    }

    #[allow(non_snake_case)]
    fn signerEndpointBindingHash(&self) -> &str {
        &self.signer_endpoint_binding_hash
    }

    pub fn offer_hash(&self) -> Result<String, String> {
        let canonical_str = Canonical::encode(&self.payload()).map_err(|e| e.to_string())?;
        Ok(Canonical::sha256_hex(canonical_str.as_bytes()))
    }

    pub fn signing_bytes(&self) -> Result<Vec<u8>, String> {
        Canonical::signing_bytes(TAG, OBJECT_VENDOR_OFFER, &self.payload()).map_err(|e| e.to_string())
    }

    pub fn sign(&mut self, seed_hex: &str) -> Result<(), String> {
        let bytes = self.signing_bytes()?;
        self.signature = Canonical::sign(&bytes, seed_hex).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn is_valid_at(&self, timestamp: i64) -> bool {
        timestamp >= self.valid_from && timestamp <= self.valid_until
    }

    pub fn verify_signature(&self) -> bool {
        if self.signature.is_empty() {
            return false;
        }
        match self.signing_bytes() {
            Ok(bytes) => Canonical::verify(&bytes, &self.signature, &self.seller_signer_pubkey),
            Err(_) => false,
        }
    }
}

// ==========================================
// MARKET STORE
// ==========================================
pub struct MarketStore;

impl MarketStore {
    pub fn verified_products() -> Result<Vec<ProductDefinition>, String> {
        let rows = db::query(
            "SELECT content_hash, schema_version, network_id, product_id, display_name, description, \
                    available_kinds, allowed_terms_days, min_kernel, max_kernel, terms_version, terms_hash, \
                    status, catalog_version, published_at, publisher_cert_id, signature \
             FROM dmarket_catalog_products \
             WHERE verify_status = 'valid' AND status = 'active' \
             ORDER BY product_id ASC, catalog_version DESC",
            &[],
        ).map_err(|e| e.to_string())?;

        let mut seen = std::collections::HashSet::new();
        let mut products = Vec::new();

        for r in rows {
            let pid = r.get("product_id").unwrap_or("").to_string();
            if seen.contains(&pid) {
                continue;
            }
            seen.insert(pid.clone());

            let available_kinds: Vec<String> = r.get("available_kinds")
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or_default();
            let allowed_terms_days: Option<Vec<u32>> = r.get("allowed_terms_days")
                .and_then(|s| serde_json::from_str(s).ok());

            products.push(ProductDefinition {
                network_id: r.get("network_id").unwrap_or(NETWORK_ID).to_string(),
                product_id: pid,
                display_name: r.get("display_name").unwrap_or("").to_string(),
                description: r.get("description").map(|s| s.to_string()),
                available_kinds,
                allowed_terms_days,
                min_kernel: r.get("min_kernel").unwrap_or("0.0.0").to_string(),
                max_kernel: r.get("max_kernel").map(|s| s.to_string()),
                terms_version: r.get("terms_version").unwrap_or("").to_string(),
                terms_hash: r.get("terms_hash").unwrap_or("").to_string(),
                status: r.get("status").unwrap_or("active").to_string(),
                catalog_version: r.get("catalog_version").and_then(|v| v.parse().ok()).unwrap_or(1),
                published_at: r.get("published_at").and_then(|v| v.parse().ok()).unwrap_or(0),
                publisher_cert_id: r.get("publisher_cert_id").unwrap_or("").to_string(),
                signature: r.get("signature").unwrap_or("").to_string(),
                schema_version: r.get("schema_version").and_then(|v| v.parse().ok()).unwrap_or(1),
            });
        }

        Ok(products)
    }

    pub fn offers_for_product(product_id: &str, now: i64) -> Result<Vec<VendorOffer>, String> {
        let rows = db::query(
            "SELECT content_hash, schema_version, network_id, offer_id, seller_signer_pubkey, seller_cert_id, \
                    signer_endpoint_binding_hash, seller_endpoint_id, seller_encryption_pubkey, product_id, \
                    kind, term_days, currency, amount_minor, valid_from, valid_until, note, signature \
             FROM dmarket_catalog_offers \
             WHERE product_id = ? AND verify_status = 'valid' AND valid_from <= ? AND valid_until >= ? \
             ORDER BY amount_minor ASC",
            &[product_id, &now.to_string(), &now.to_string()],
        ).map_err(|e| e.to_string())?;

        let mut offers = Vec::new();
        for r in rows {
            offers.push(VendorOffer {
                network_id: r.get("network_id").unwrap_or(NETWORK_ID).to_string(),
                offer_id: r.get("offer_id").unwrap_or("").to_string(),
                seller_signer_pubkey: r.get("seller_signer_pubkey").unwrap_or("").to_string(),
                seller_cert_id: r.get("seller_cert_id").unwrap_or("").to_string(),
                signer_endpoint_binding_hash: r.get("signer_endpoint_binding_hash").unwrap_or("").to_string(),
                seller_endpoint_id: r.get("seller_endpoint_id").unwrap_or("").to_string(),
                seller_encryption_pubkey: r.get("seller_encryption_pubkey").unwrap_or("").to_string(),
                product_id: r.get("product_id").unwrap_or("").to_string(),
                kind: r.get("kind").unwrap_or("lifetime").to_string(),
                term_days: r.get("term_days").and_then(|v| v.parse().ok()),
                currency: r.get("currency").unwrap_or("idr").to_string(),
                amount_minor: r.get("amount_minor").and_then(|v| v.parse().ok()).unwrap_or(0),
                valid_from: r.get("valid_from").and_then(|v| v.parse().ok()).unwrap_or(0),
                valid_until: r.get("valid_until").and_then(|v| v.parse().ok()).unwrap_or(0),
                note: r.get("note").map(|s| s.to_string()),
                signature: r.get("signature").unwrap_or("").to_string(),
                schema_version: r.get("schema_version").and_then(|v| v.parse().ok()).unwrap_or(1),
            });
        }

        Ok(offers)
    }

    pub fn status_summary() -> (usize, usize) {
        let p_rows = db::query("SELECT COUNT(*) FROM dmarket_catalog_products WHERE verify_status = 'quarantined'", &[]).unwrap_or_default();
        let pq: usize = p_rows.first().and_then(|r| r.values.first()).and_then(|v| v.parse().ok()).unwrap_or(0);

        let o_rows = db::query("SELECT COUNT(*) FROM dmarket_catalog_offers WHERE verify_status = 'quarantined'", &[]).unwrap_or_default();
        let oq: usize = o_rows.first().and_then(|r| r.values.first()).and_then(|v| v.parse().ok()).unwrap_or(0);

        (pq, oq)
    }

    pub fn save_product(product: &ProductDefinition, verify_status: &str) -> Result<(), String> {
        let hash = product.content_hash()?;
        let kinds_json = serde_json::to_string(&product.available_kinds).unwrap_or_else(|_| "[]".to_string());
        let terms_json = serde_json::to_string(&product.allowed_terms_days).unwrap_or_else(|_| "null".to_string());
        let now = chrono::Utc::now().to_rfc3339();

        db::execute(
            "INSERT OR REPLACE INTO dmarket_catalog_products \
             (content_hash, schema_version, network_id, product_id, display_name, description, \
              available_kinds, allowed_terms_days, min_kernel, max_kernel, terms_version, terms_hash, \
              status, catalog_version, published_at, publisher_cert_id, signature, verify_status, created_at, updated_at) \
             VALUES (?, ?, ?, ?, ?, NULLIF(?, ''), ?, NULLIF(?, 'null'), ?, NULLIF(?, ''), ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            &[
                &hash,
                &product.schema_version.to_string(),
                &product.network_id,
                &product.product_id,
                &product.display_name,
                product.description.as_deref().unwrap_or(""),
                &kinds_json,
                &terms_json,
                &product.min_kernel,
                product.max_kernel.as_deref().unwrap_or(""),
                &product.terms_version,
                &product.terms_hash,
                &product.status,
                &product.catalog_version.to_string(),
                &product.published_at.to_string(),
                &product.publisher_cert_id,
                &product.signature,
                verify_status,
                &now,
                &now,
            ],
        ).map_err(|e| e.to_string())?;

        Ok(())
    }

    pub fn save_offer(offer: &VendorOffer, binding_json: &str, verify_status: &str) -> Result<(), String> {
        let hash = offer.offer_hash()?;
        let term_str = offer.term_days.map(|d| d.to_string()).unwrap_or_default();
        let now = chrono::Utc::now().to_rfc3339();

        db::execute(
            "INSERT OR REPLACE INTO dmarket_catalog_offers \
             (content_hash, schema_version, network_id, offer_id, seller_signer_pubkey, seller_cert_id, \
              signer_endpoint_binding_hash, seller_endpoint_id, seller_encryption_pubkey, product_id, \
              kind, term_days, currency, amount_minor, valid_from, valid_until, note, signature, \
              signer_endpoint_binding_json, verify_status, created_at, updated_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NULLIF(?, ''), ?, ?, ?, ?, NULLIF(?, ''), ?, ?, ?, ?, ?)",
            &[
                &hash,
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
                &term_str,
                &offer.currency,
                &offer.amount_minor.to_string(),
                &offer.valid_from.to_string(),
                &offer.valid_until.to_string(),
                offer.note.as_deref().unwrap_or(""),
                &offer.signature,
                binding_json,
                verify_status,
                &now,
                &now,
            ],
        ).map_err(|e| e.to_string())?;

        Ok(())
    }
}
