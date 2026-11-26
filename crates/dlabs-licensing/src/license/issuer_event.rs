use crate::canonical::CanonicalError;
use crate::domain_separation;
use crate::php::{self, LicensingError, invalid};
use crate::signed_struct::SignedStruct;
use serde_json::{Value, json};

pub const ACTION_ISSUE: &str = "issue";
pub const ACTION_RENEW: &str = "renew";
pub const ACTION_MIGRATE: &str = "migrate";
pub const ACTION_REVOKE: &str = "revoke";

/// Public signed node of the per-issuer license forest; only constructible through [`IssuerEvent::new`] validation.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IssuerEvent {
    pub network_id: String,
    pub event_id: String,
    pub issuer_pubkey: String,
    pub issuer_cert_id: String,
    pub sequence: i64,
    pub prev_event_hash: Option<String>,
    pub issue_counter: i64,
    pub action: String,
    pub license_commitment: String,
    pub replaces_commitment: Option<String>,
    pub issued_at: i64,
    pub authorization_refs: Vec<String>,
    pub signature: Option<String>,
    pub schema_version: i64,
}

pub struct IssuerEventFields {
    pub network_id: String,
    pub event_id: String,
    pub issuer_pubkey: String,
    pub issuer_cert_id: String,
    pub sequence: i64,
    pub prev_event_hash: Option<String>,
    pub issue_counter: i64,
    pub action: String,
    pub license_commitment: String,
    pub replaces_commitment: Option<String>,
    pub issued_at: i64,
    pub authorization_refs: Vec<String>,
    pub signature: Option<String>,
    pub schema_version: i64,
}

impl IssuerEvent {
    pub fn new(f: IssuerEventFields) -> Result<Self, LicensingError> {
        if ![ACTION_ISSUE, ACTION_RENEW, ACTION_MIGRATE, ACTION_REVOKE].contains(&f.action.as_str()) {
            return Err(invalid(format!("IssuerEvent action unknown: {}", f.action)));
        }
        if f.sequence == 1 && f.prev_event_hash.is_some() {
            return Err(invalid("Genesis event (sequence=1) must not have prev_event_hash."));
        }
        if f.sequence < 1 {
            return Err(invalid("sequence must be >= 1."));
        }
        Ok(Self {
            network_id: f.network_id,
            event_id: f.event_id,
            issuer_pubkey: f.issuer_pubkey,
            issuer_cert_id: f.issuer_cert_id,
            sequence: f.sequence,
            prev_event_hash: f.prev_event_hash,
            issue_counter: f.issue_counter,
            action: f.action,
            license_commitment: f.license_commitment,
            replaces_commitment: f.replaces_commitment,
            issued_at: f.issued_at,
            authorization_refs: f.authorization_refs,
            signature: f.signature,
            schema_version: f.schema_version,
        })
    }

    /// `WireCodec::decodeIssuerEvent()`: every key read as `$data['key']`, PHP-coerced into the constructor.
    pub fn from_wire(data: &Value) -> Result<Self, LicensingError> {
        let g = |k: &str| php::get_raw(data, k);
        Self::new(IssuerEventFields {
            network_id: php::coerce_string(g("network_id"), "networkId")?,
            event_id: php::coerce_string(g("event_id"), "eventId")?,
            issuer_pubkey: php::coerce_string(g("issuer_pubkey"), "issuerPubkey")?,
            issuer_cert_id: php::coerce_string(g("issuer_cert_id"), "issuerCertId")?,
            sequence: php::coerce_int(g("sequence"), "sequence")?,
            prev_event_hash: php::coerce_opt_string(g("prev_event_hash"), "prevEventHash")?,
            issue_counter: php::coerce_int(g("issue_counter"), "issueCounter")?,
            action: php::coerce_string(g("action"), "action")?,
            license_commitment: php::coerce_string(g("license_commitment"), "licenseCommitment")?,
            replaces_commitment: php::coerce_opt_string(g("replaces_commitment"), "replacesCommitment")?,
            issued_at: php::coerce_int(g("issued_at"), "issuedAt")?,
            authorization_refs: php::string_list(php::coerce_array(g("authorization_refs"), "authorizationRefs")?, "authorization_refs")?,
            signature: php::coerce_opt_string(g("signature"), "signature")?,
            schema_version: php::coerce_int(g("schema_version"), "schemaVersion")?,
        })
    }

    pub fn event_hash(&self) -> Result<String, CanonicalError> {
        self.content_hash()
    }

    pub fn with_signature(mut self, signature: String) -> Self {
        self.signature = Some(signature);
        self
    }

    /// Wire form `[...payload(), 'signature' => ...]`.
    pub fn to_wire(&self) -> Value {
        let mut data = self.payload_value();
        if let Value::Object(map) = &mut data {
            map.insert("signature".into(), json!(self.signature));
        }
        data
    }

    fn payload_value(&self) -> Value {
        json!({
            "schema_version": self.schema_version,
            "network_id": self.network_id,
            "event_id": self.event_id,
            "issuer_pubkey": self.issuer_pubkey,
            "issuer_cert_id": self.issuer_cert_id,
            "sequence": self.sequence,
            "prev_event_hash": self.prev_event_hash,
            "issue_counter": self.issue_counter,
            "action": self.action,
            "license_commitment": self.license_commitment,
            "replaces_commitment": self.replaces_commitment,
            "issued_at": self.issued_at,
            "authorization_refs": self.authorization_refs,
        })
    }
}

impl SignedStruct for IssuerEvent {
    fn object_type(&self) -> &'static str {
        domain_separation::OBJECT_LICENSE_EVENT
    }

    fn payload(&self) -> Result<Value, CanonicalError> {
        Ok(self.payload_value())
    }
}
