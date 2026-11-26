use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// Project identity on the mesh; `creator` is part of it, so the same provider uid under another creator is another project.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProjectRef {
    pub provider: String,
    pub uid: String,
    pub creator: String,
}

impl ProjectRef {
    /// A validated reference; `None` for an empty, oversized or non-printable provider/uid or a creator that is no endpoint id.
    #[must_use]
    pub fn new(provider: &str, uid: &str, creator: &str) -> Option<Self> {
        let printable = |s: &str| !s.chars().any(|c| (c as u32) < 0x20 || c == '\u{7f}');
        if provider.is_empty() || uid.is_empty() || provider.len() > 64 || uid.len() > 128 || !printable(provider) || !printable(uid) {
            return None;
        }
        if !Self::is_endpoint_id(creator) {
            return None;
        }
        Some(Self { provider: provider.to_string(), uid: uid.to_string(), creator: creator.to_string() })
    }

    /// `{provider, uid, creator}` with string fields, else `None`.
    #[must_use]
    pub fn try_from_value(value: &Value) -> Option<Self> {
        let obj = value.as_object()?;
        Self::new(obj.get("provider")?.as_str()?, obj.get("uid")?.as_str()?, obj.get("creator")?.as_str()?)
    }

    /// sha256 of the JSON array `[provider, uid, creator]` (unescaped unicode and slashes).
    #[must_use]
    pub fn key(&self) -> String {
        let encoded = serde_json::to_string(&[&self.provider, &self.uid, &self.creator]).unwrap_or_default();
        hex::encode(Sha256::digest(encoded.as_bytes()))
    }

    #[must_use]
    pub fn to_value(&self) -> Value {
        json!({ "provider": self.provider, "uid": self.uid, "creator": self.creator })
    }

    #[must_use]
    pub fn is_endpoint_id(value: &str) -> bool {
        value.len() == 64 && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    }
}
