//! Storefront data signed into catalog objects: payment channels on an offer, images on a product.

use serde_json::{Value, json};

/// Public payment channels a seller signs into a `VendorOffer`.
pub const CHANNEL_KINDS: [&str; 4] = ["bank_transfer", "qris", "ovo", "gopay"];
pub const MAX_CHANNELS: usize = 8;

/// Canonical channel list: fixed keys in fixed order with nulls kept, so signer and verifier hash the same bytes.
pub fn normalize_channels(channels: &[Value]) -> Result<Vec<Value>, String> {
    if channels.is_empty() {
        return Err("payment_channels must not be empty when present.".to_string());
    }
    if channels.len() > MAX_CHANNELS {
        return Err(format!("payment_channels allows at most {MAX_CHANNELS} entries."));
    }
    let mut seen = Vec::new();
    let mut normalized = Vec::with_capacity(channels.len());
    for (index, channel) in channels.iter().enumerate() {
        let Some(channel) = channel.as_object() else {
            return Err(format!("payment_channels[{index}] must be an object."));
        };
        let kind = channel.get("kind").and_then(Value::as_str).unwrap_or_default();
        if !CHANNEL_KINDS.contains(&kind) {
            return Err(format!(
                "payment_channels[{index}].kind is not one of {}.",
                CHANNEL_KINDS.join(", ")
            ));
        }
        let label = channel_text(channel, "label", 64, index)?.ok_or_else(|| format!("payment_channels[{index}].label is required."))?;
        let account_number = channel_text(channel, "account_number", 64, index)?;
        let qris_blob_id = channel_text(channel, "qris_blob_id", 64, index)?;
        if kind == "qris" {
            if !qris_blob_id.as_deref().is_some_and(is_sha256) {
                return Err(format!("payment_channels[{index}].qris_blob_id must be the sha256 of the QRIS image."));
            }
        } else if account_number.is_none() {
            return Err(format!("payment_channels[{index}].account_number is required for {kind}."));
        }
        let key = format!("{kind}:{}", label.to_lowercase());
        if seen.contains(&key) {
            return Err(format!(
                "payment_channels[{index}] repeats {kind} \"{label}\"; give each channel its own label."
            ));
        }
        seen.push(key);

        normalized.push(json!({
            "kind": kind,
            "label": label,
            "account_name": channel_text(channel, "account_name", 128, index)?,
            "account_number": account_number,
            "qris_blob_id": if kind == "qris" { qris_blob_id } else { None },
            "note": channel_text(channel, "note", 255, index)?,
        }));
    }
    Ok(normalized)
}

/// First channel of `kind`, optionally narrowed to one label.
pub fn find_channel<'a>(channels: &'a [Value], kind: &str, label: Option<&str>) -> Option<&'a Value> {
    channels.iter().find(|channel| {
        channel.get("kind").and_then(Value::as_str) == Some(kind)
            && label.is_none_or(|want| channel.get("label").and_then(Value::as_str) == Some(want))
    })
}

fn channel_text(
    channel: &serde_json::Map<String, Value>,
    key: &str,
    max: usize,
    index: usize,
) -> Result<Option<String>, String> {
    let Some(value) = channel.get(key).filter(|value| !value.is_null()) else {
        return Ok(None);
    };
    let Some(value) = value.as_str() else {
        return Err(format!("payment_channels[{index}].{key} must be a string."));
    };
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    if value.chars().count() > max {
        return Err(format!("payment_channels[{index}].{key} exceeds {max} characters."));
    }
    Ok(Some(value.to_string()))
}

/// Storefront images signed into a `ProductDefinition` by content hash, so a buyer without the package pulls them over P2P.
pub const ASSET_ROLES: [&str; 3] = ["icon", "banner", "screenshot"];
pub const ASSET_MIMES: [&str; 4] = ["image/png", "image/jpeg", "image/webp", "image/svg+xml"];
pub const MAX_ASSETS: usize = 12;
pub const MAX_ASSET_BYTES: usize = 4 * 1024 * 1024;

/// Canonical asset list: `{role, blob_id, mime}` only, same order the signer used.
pub fn normalize_assets(assets: &[Value]) -> Result<Vec<Value>, String> {
    if assets.is_empty() || assets.len() > MAX_ASSETS {
        return Err(format!("assets must hold 1-{MAX_ASSETS} entries when present."));
    }
    let mut normalized = Vec::with_capacity(assets.len());
    for (index, asset) in assets.iter().enumerate() {
        let role = asset.get("role").and_then(Value::as_str).unwrap_or_default();
        let blob_id = asset.get("blob_id").and_then(Value::as_str).unwrap_or_default();
        let mime = asset.get("mime").and_then(Value::as_str).unwrap_or_default();
        if !ASSET_ROLES.contains(&role) {
            return Err(format!("assets[{index}].role is not one of {}.", ASSET_ROLES.join(", ")));
        }
        if !is_sha256(blob_id) {
            return Err(format!("assets[{index}].blob_id must be a lowercase sha256."));
        }
        if !ASSET_MIMES.contains(&mime) {
            return Err(format!("assets[{index}].mime is not an allowed image type."));
        }
        normalized.push(json!({ "role": role, "blob_id": blob_id, "mime": mime }));
    }
    Ok(normalized)
}

/// Mime of a storefront file by extension; `None` means "not an image we serve".
pub fn mime_for_filename(filename: &str) -> Option<&'static str> {
    let extension = filename.rsplit('.').next()?.to_lowercase();
    match extension.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "svg" => Some("image/svg+xml"),
        _ => None,
    }
}

/// A signed list must already be canonical: a signer that skipped normalization is rejected, not repaired.
pub fn is_canonical(raw: &Value, normalized: Result<Vec<Value>, String>) -> bool {
    let Ok(normalized) = normalized else {
        return false;
    };
    match (
        dlabs_licensing::canonical::Canonical::encode(&Value::Array(normalized)),
        dlabs_licensing::canonical::Canonical::encode(raw),
    ) {
        (Ok(expected), Ok(actual)) => expected == actual,
        _ => false,
    }
}

pub fn is_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_null_channel_lists_its_keys_in_order() {
        let channels = normalize_channels(&[json!({ "kind": "bank_transfer", "label": " BCA ", "account_number": "123" })])
            .unwrap();
        assert_eq!(
            channels[0],
            json!({
                "kind": "bank_transfer",
                "label": "BCA",
                "account_name": null,
                "account_number": "123",
                "qris_blob_id": null,
                "note": null
            })
        );
        // Canonical encoding sorts keys, so the fixed order is a property of the JSON object itself.
        let keys: Vec<&str> = channels[0].as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, ["kind", "label", "account_name", "account_number", "qris_blob_id", "note"]);
        let list = serde_json::Value::Array(channels.clone());
        assert!(crate::storefront::is_canonical(&list, normalize_channels(&channels)));
    }
}
