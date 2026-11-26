use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

#[derive(Debug, thiserror::Error)]
pub enum CanonicalError {
    #[error("Not a valid hex string: {0}")]
    InvalidHex(String),
    #[error("The ed25519 seed must be 32 bytes (64 hex chars).")]
    InvalidSeedLength,
    #[error("Value type not supported by canonical encoding: {0}")]
    UnsupportedType(&'static str),
}

/// Canonical deterministic encoder matching `App\Support\Canonical` byte for byte.
pub struct Canonical;

impl Canonical {
    /// Keys sorted (SORT_STRING), lists in order, `null` kept; a JSON object that PHP would decode into a list encodes as a list.
    pub fn encode(value: &Value) -> Result<String, CanonicalError> {
        let mut out = String::new();
        encode_value(value, &mut out, StringMode::Canonical)?;
        Ok(out)
    }

    pub fn sha256_hex(bytes: &[u8]) -> String {
        hex::encode(Sha256::digest(bytes))
    }

    /// `TAG || object_type || "\0" || sha256hex(canonical(payload))`.
    pub fn signing_bytes(tag: &str, object_type: &str, payload: &Value) -> Result<Vec<u8>, CanonicalError> {
        let content_hash = Self::sha256_hex(Self::encode(payload)?.as_bytes());
        let mut bytes = Vec::with_capacity(tag.len() + object_type.len() + 1 + content_hash.len());
        bytes.extend_from_slice(tag.as_bytes());
        bytes.extend_from_slice(object_type.as_bytes());
        bytes.push(0);
        bytes.extend_from_slice(content_hash.as_bytes());
        Ok(bytes)
    }

    /// Mirrors `Canonical::hexDecode`: non-empty, only hex digits, even length.
    pub fn hex_decode(hex_str: &str) -> Result<Vec<u8>, CanonicalError> {
        if hex_str.is_empty() || hex_str.len() % 2 != 0 || !hex_str.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(CanonicalError::InvalidHex(hex_str.to_string()));
        }
        hex::decode(hex_str).map_err(|_| CanonicalError::InvalidHex(hex_str.to_string()))
    }

    /// Returns `(public_key_hex, signing_key)` for a 32-byte hex seed.
    pub fn keypair_from_seed(secret_seed_hex: &str) -> Result<(String, SigningKey), CanonicalError> {
        let seed = Zeroizing::new(Self::hex_decode(secret_seed_hex)?);
        let seed: &[u8; 32] = seed.as_slice().try_into().map_err(|_| CanonicalError::InvalidSeedLength)?;
        let signing_key = SigningKey::from_bytes(seed);
        Ok((hex::encode(signing_key.verifying_key().to_bytes()), signing_key))
    }

    pub fn sign(bytes: &[u8], secret_seed_hex: &str) -> Result<String, CanonicalError> {
        let (_, signing_key) = Self::keypair_from_seed(secret_seed_hex)?;
        let signature: Signature = signing_key.sign(bytes);
        Ok(hex::encode(signature.to_bytes()))
    }

    pub fn verify(bytes: &[u8], signature_hex: &str, public_key_hex: &str) -> bool {
        let (Ok(sig), Ok(pk)) = (Self::hex_decode(signature_hex), Self::hex_decode(public_key_hex)) else {
            return false;
        };
        let (Ok(sig), Ok(pk)) = (<[u8; 64]>::try_from(sig.as_slice()), <[u8; 32]>::try_from(pk.as_slice())) else {
            return false;
        };
        let Ok(verifying_key) = VerifyingKey::from_bytes(&pk) else {
            return false;
        };
        verifying_key.verify_strict(bytes, &Signature::from_bytes(&sig)).is_ok()
    }
}

/// PHP `json_encode($value)` with default flags (as used by Eloquent `array` casts and `Setting::value`).
pub fn php_json_encode(value: &Value) -> Result<String, CanonicalError> {
    let mut out = String::new();
    encode_php_json(value, &mut out)?;
    Ok(out)
}

#[derive(Clone, Copy)]
enum StringMode {
    /// `JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES`.
    Canonical,
    /// Default flags: `\/` and `\uXXXX` for non-ASCII.
    Default,
}

/// `array_is_list()` on the PHP array `json_decode(..., true)` would produce from this object.
pub fn object_is_php_list(map: &Map<String, Value>) -> bool {
    map.keys().enumerate().all(|(i, key)| php_int_key(key) == Some(i as i64))
}

/// PHP casts decimal-integer string keys to int keys (no leading zeros/plus, within i64).
fn php_int_key(key: &str) -> Option<i64> {
    let digits = key.strip_prefix('-').unwrap_or(key);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if digits.len() > 1 && digits.starts_with('0') {
        return None;
    }
    if key == "-0" {
        return None;
    }
    key.parse::<i64>().ok()
}

fn encode_value(value: &Value, out: &mut String, mode: StringMode) -> Result<(), CanonicalError> {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => match n.as_i64() {
            Some(i) => out.push_str(&i.to_string()),
            // PHP decodes larger integers and decimals as float, which canonical encoding rejects.
            None => return Err(CanonicalError::UnsupportedType("float")),
        },
        Value::String(s) => encode_string(s, out, mode),
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                encode_value(item, out, mode)?;
            }
            out.push(']');
        }
        Value::Object(map) => {
            if object_is_php_list(map) {
                out.push('[');
                for (i, item) in map.values().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    encode_value(item, out, mode)?;
                }
                out.push(']');
                return Ok(());
            }
            let mut entries: Vec<(&String, &Value)> = map.iter().collect();
            entries.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
            out.push('{');
            for (i, (key, item)) in entries.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                encode_string(key, out, mode);
                out.push(':');
                encode_value(item, out, mode)?;
            }
            out.push('}');
        }
    }
    Ok(())
}

fn encode_php_json(value: &Value, out: &mut String) -> Result<(), CanonicalError> {
    match value {
        Value::Object(map) if !object_is_php_list(map) => {
            out.push('{');
            for (i, (key, item)) in map.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                encode_string(key, out, StringMode::Default);
                out.push(':');
                encode_php_json(item, out)?;
            }
            out.push('}');
            Ok(())
        }
        Value::Object(map) => {
            out.push('[');
            for (i, item) in map.values().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                encode_php_json(item, out)?;
            }
            out.push(']');
            Ok(())
        }
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                encode_php_json(item, out)?;
            }
            out.push(']');
            Ok(())
        }
        Value::Number(n) if n.as_i64().is_none() => {
            // json_encode of a float: serde's shortest round-trip form matches PHP serialize_precision=-1 for finite values.
            out.push_str(&n.to_string());
            Ok(())
        }
        other => encode_value(other, out, StringMode::Default),
    }
}

const HEX: &[u8; 16] = b"0123456789abcdef";

fn push_u_escape(out: &mut String, unit: u16) {
    out.push_str("\\u");
    for shift in [12, 8, 4, 0] {
        out.push(HEX[((unit >> shift) & 0xf) as usize] as char);
    }
}

fn encode_string(s: &str, out: &mut String, mode: StringMode) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '/' if matches!(mode, StringMode::Default) => out.push_str("\\/"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => push_u_escape(out, c as u16),
            // PHP >= 7.1 escapes line terminators unless JSON_UNESCAPED_LINE_TERMINATORS is set.
            '\u{2028}' | '\u{2029}' => push_u_escape(out, ch as u16),
            c if (c as u32) >= 0x80 && matches!(mode, StringMode::Default) => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    push_u_escape(out, *unit);
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn empty_object_encodes_as_list() {
        assert_eq!(Canonical::encode(&json!({"a": {}})).unwrap(), r#"{"a":[]}"#);
        assert_eq!(Canonical::encode(&json!({"1": "b", "0": "a"})).unwrap(), r#"{"0":"a","1":"b"}"#);
        assert_eq!(Canonical::encode(&json!({"0": "a", "1": "b"})).unwrap(), r#"["a","b"]"#);
    }

    #[test]
    fn line_terminators_and_floats() {
        assert_eq!(Canonical::encode(&json!("a\u{2028}b/é")).unwrap(), "\"a\\u2028b/é\"");
        assert!(Canonical::encode(&json!({"x": 1.5})).is_err());
        assert!(Canonical::encode(&json!(u64::MAX)).is_err());
        assert_eq!(php_json_encode(&json!({"p": "a/é😀"})).unwrap(), r#"{"p":"a\/\u00e9\ud83d\ude00"}"#);
    }
}
