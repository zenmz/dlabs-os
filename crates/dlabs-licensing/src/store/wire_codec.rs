use crate::governance::AuthorityEvent;
use crate::license::IssuerEvent;
use crate::signed_struct::SignedStruct;
use serde_json::{Value, json};

pub const KIND_ISSUER_EVENT: &str = "issuer-event";
pub const KIND_AUTHORITY_EVENT: &str = "authority-event";

/// Wire envelope encoder/decoder matching `App\Licensing\Store\WireCodec`.
pub struct WireCodec;

impl WireCodec {
    pub fn encode_issuer_event(event: &IssuerEvent) -> Value {
        let mut data: Value = event.payload().unwrap_or(Value::Null);
        if let Value::Object(ref mut map) = data {
            map.insert("signature".to_string(), json!(event.signature));
        }
        json!({
            "kind": KIND_ISSUER_EVENT,
            "data": data,
        })
    }

    pub fn encode_authority_event(event: &AuthorityEvent) -> Value {
        let mut data: Value = event.payload().unwrap_or(Value::Null);
        if let Value::Object(ref mut map) = data {
            map.insert("signature".to_string(), json!(event.signature));
            map.insert("root_signatures".to_string(), json!(event.root_signatures));
        }
        json!({
            "kind": KIND_AUTHORITY_EVENT,
            "data": data,
        })
    }

    pub fn decode_envelope(frame: &Value) -> Option<Result<DecodedEvent, serde_json::Error>> {
        let kind = frame.get("kind")?.as_str()?;
        let data = frame.get("data")?;

        match kind {
            KIND_ISSUER_EVENT => Some(serde_json::from_value::<IssuerEvent>(data.clone()).map(DecodedEvent::Issuer)),
            KIND_AUTHORITY_EVENT => Some(serde_json::from_value::<AuthorityEvent>(data.clone()).map(DecodedEvent::Authority)),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodedEvent {
    Issuer(IssuerEvent),
    Authority(AuthorityEvent),
}
