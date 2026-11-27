//! Public package SDK contract: version matching and the manifest capability vocabulary.

use serde_json::Value;

/// Public package API version matched against manifest `"sdk"`; mirrored by `SDK_VERSION` in `resources/js/kernel/sdk/capabilities.js`.
pub const SDK_VERSION: &str = "1.2.0";

/// Capabilities a manifest may list in `"permissions"`; mirrored by `CAPABILITIES` in `capabilities.js`.
pub const CAPABILITIES: &[&str] = &[
    "p2p.docs",
    "p2p.files",
    "p2p.signal",
    "p2p.events",
    "p2p.contacts",
    "p2p.contacts.write",
    "p2p.admin",
    "windows.observe",
    "cards.read",
    "appearance.write",
    "keyvault.sign",
    "notifications.manage",
    "notifications.send",
    "background",
    "agents.mesh",
];

/// Capabilities that need a `:label` suffix, e.g. `p2p.mailbox:dmarket`.
pub const LABELLED_CAPABILITIES: &[&str] = &["p2p.mailbox", "p2p.feed"];

/// What a package may do; a package without manifest `"sdk"` predates the SDK, so legacy grants everything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grants {
    pub legacy: bool,
    pub capabilities: Vec<String>,
}

impl Grants {
    #[must_use]
    pub fn has(&self, capability: &str) -> bool {
        self.legacy || self.capabilities.iter().any(|c| c == capability)
    }
}

/// Supports `^1.2`, `~1.2`, `>=1.2.3` and an exact version; anything else is unsatisfiable.
#[must_use]
pub fn satisfies(version: &str, range: &str) -> bool {
    let Some(current) = parse_exact(version) else {
        return false;
    };
    let range = range.trim();
    let (operator, rest) = ["^", "~", ">="]
        .into_iter()
        .find_map(|op| range.strip_prefix(op).map(|rest| (op, rest.trim_start())))
        .unwrap_or(("", range));

    let parts: Vec<&str> = rest.split('.').collect();
    if parts.is_empty() || parts.len() > 3 || parts.iter().any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit())) {
        return false;
    }
    let mut floor = [0u64; 3];
    for (slot, part) in floor.iter_mut().zip(&parts) {
        let Ok(n) = part.parse() else {
            return false;
        };
        *slot = n;
    }

    if current < floor {
        return false;
    }
    match operator {
        "^" => current[0] == floor[0],
        "~" => current[0] == floor[0] && current[1] == floor[1],
        ">=" => true,
        _ => current == floor,
    }
}

fn parse_exact(version: &str) -> Option<[u64; 3]> {
    let mut out = [0u64; 3];
    let mut parts = version.split('.');
    for slot in &mut out {
        let part = parts.next()?;
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *slot = part.parse().ok()?;
    }
    parts.next().is_none().then_some(out)
}

#[must_use]
pub fn is_known_str(capability: &str) -> bool {
    if CAPABILITIES.contains(&capability) {
        return true;
    }
    let Some((base, label)) = capability.split_once(':') else {
        return false;
    };
    LABELLED_CAPABILITIES.contains(&base) && is_label(label)
}

fn is_label(label: &str) -> bool {
    let mut bytes = label.bytes();
    matches!(bytes.next(), Some(b) if b.is_ascii_lowercase() || b.is_ascii_digit())
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

#[must_use]
pub fn is_known(capability: &Value) -> bool {
    capability.as_str().is_some_and(is_known_str)
}

/// Unknown entries of an SDK `"permissions"` list; a value that is not a list is reported as `permissions`.
#[must_use]
pub fn unknown(permissions: &Value) -> Vec<String> {
    let Some(list) = permissions.as_array() else {
        return vec!["permissions".to_string()];
    };
    list.iter()
        .filter(|p| !is_known(p))
        .map(|p| p.as_str().map_or_else(|| p.to_string(), ToString::to_string))
        .collect()
}

/// SDK capability list of a manifest: `"permissions"` when it is a list (an object is the native host permission map).
#[must_use]
pub fn declared(manifest: &Value) -> Vec<String> {
    manifest
        .get("permissions")
        .and_then(Value::as_array)
        .map(|list| list.iter().filter_map(Value::as_str).map(ToString::to_string).collect())
        .unwrap_or_default()
}

#[must_use]
pub fn granted(manifest: &Value) -> Grants {
    if !manifest.get("sdk").is_some_and(Value::is_string) {
        return Grants { legacy: true, capabilities: Vec::new() };
    }
    Grants {
        legacy: false,
        capabilities: declared(manifest).into_iter().filter(|c| is_known_str(c)).collect(),
    }
}

/// Catalog key and `:label` parameter of a capability's human label (`p2p.mailbox:dmarket` -> `sdk.capability.p2p_mailbox`, `dmarket`).
#[must_use]
pub fn label_key(capability: &str) -> (String, String) {
    let (base, label) = capability.split_once(':').unwrap_or((capability, ""));
    (format!("sdk.capability.{}", base.replace('.', "_")), label.to_string())
}

/// Human label in `locale`, or the capability itself when no label exists.
#[must_use]
pub fn label(i18n: &dlabs_i18n::I18n, capability: &str, locale: &str) -> String {
    let (key, param) = label_key(capability);
    i18n.translate_params(&key, [("label", param.as_str())], locale)
        .unwrap_or_else(|_| capability.to_string())
}

/// Why a manifest cannot install on this SDK, as `(i18n key, params)`; `None` when it can.
#[must_use]
pub fn incompatibility(manifest: &Value, sdk_version: &str) -> Option<(&'static str, Vec<(&'static str, String)>)> {
    let slug = manifest.get("slug").and_then(Value::as_str).unwrap_or_default().to_string();
    if let Some(range) = manifest.get("sdk") {
        let ok = range.as_str().is_some_and(|r| satisfies(sdk_version, r));
        if !ok {
            return Some((
                "sdk.incompatible",
                vec![
                    ("slug", slug),
                    ("range", range.as_str().unwrap_or("?").to_string()),
                    ("version", sdk_version.to_string()),
                ],
            ));
        }
    }
    if let Some(permissions) = manifest.get("permissions").filter(|p| p.is_array()) {
        let unknown = unknown(permissions);
        if !unknown.is_empty() {
            return Some(("sdk.unknown_permission", vec![("slug", slug), ("permissions", unknown.join(", "))]));
        }
    }
    None
}
