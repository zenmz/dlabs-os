#![allow(clippy::unwrap_used)]

use dlabs_plugin_host::sdk::{
    self, CAPABILITIES, LABELLED_CAPABILITIES, SDK_VERSION, granted, is_known, is_known_str, satisfies, unknown,
};
use serde_json::{Value, json};
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn range_matching() {
    let cases = [
        ("1.0.0", "^1.0", true),
        ("1.4.2", "^1.0", true),
        ("2.0.0", "^1.0", false),
        ("1.0.0", "^1.1", false),
        ("1.2.9", "~1.2", true),
        ("1.3.0", "~1.2", false),
        ("3.0.0", ">=1.2.3", true),
        ("1.2.2", ">=1.2.3", false),
        ("1.0.0", "1.0.0", true),
        ("1.0.1", "1.0", false),
        ("1.0.0", "latest", false),
        ("1.0.0", "", false),
        ("dev", "^1.0", false),
    ];
    for (version, range, expected) in cases {
        assert_eq!(satisfies(version, range), expected, "{version} vs {range}");
    }
}

#[test]
fn known_and_labelled_capabilities() {
    assert!(is_known_str("p2p.docs"));
    assert!(is_known_str("p2p.mailbox:dmarket"));
    assert!(!is_known_str("p2p.mailbox"));
    assert!(!is_known_str("p2p.mailbox:Bad Label"));
    assert!(!is_known_str("license.issue"));
    assert!(!is_known(&json!(["p2p.docs"])));
    assert_eq!(unknown(&json!(["p2p.docs", "made.up"])), vec!["made.up"]);
    assert_eq!(unknown(&json!("p2p.docs")), vec!["permissions"]);
}

#[test]
fn grants_follow_the_manifest() {
    let legacy = granted(&json!({ "slug": "a" }));
    assert!(legacy.legacy);
    assert!(legacy.has("p2p.admin"));

    let scoped = granted(&json!({ "slug": "a", "sdk": "^1.0", "permissions": ["p2p.docs", "made.up"] }));
    assert!(!scoped.legacy);
    assert_eq!(scoped.capabilities, vec!["p2p.docs"]);
    assert!(!scoped.has("p2p.admin"));

    let native = granted(&json!({ "slug": "a", "sdk": "^1.0", "permissions": { "db": true } }));
    assert!(native.capabilities.is_empty());
}

#[test]
fn every_capability_has_a_label_in_every_locale() {
    let i18n = dlabs_i18n::I18n::default();
    let labelled = LABELLED_CAPABILITIES.iter().map(|c| format!("{c}:x"));
    for capability in CAPABILITIES.iter().map(ToString::to_string).chain(labelled) {
        for locale in ["en", "id"] {
            let (key, _) = sdk::label_key(&capability);
            assert!(i18n.catalog(locale).unwrap().contains_key(&key), "{locale}: {capability}");
            assert_ne!(sdk::label(&i18n, &capability, locale), capability, "{locale}: {capability}");
        }
    }
    assert_eq!(sdk::label(&i18n, "p2p.mailbox:dmarket", "en"), "Messages under the \"dmarket\" P2P label");
}

fn js_list(source: &str, name: &str) -> Vec<String> {
    let start = source.find(&format!("export const {name} = [")).unwrap();
    let body = &source[start..];
    let body = &body[body.find('[').unwrap() + 1..body.find("];").unwrap()];
    body.split('\'').skip(1).step_by(2).map(ToString::to_string).collect()
}

#[test]
fn js_and_rust_vocabularies_and_versions_match() {
    let source = std::fs::read_to_string(repo_root().join("resources/js/kernel/sdk/capabilities.js")).unwrap();
    assert_eq!(js_list(&source, "CAPABILITIES"), CAPABILITIES);
    assert_eq!(js_list(&source, "LABELLED_CAPABILITIES"), LABELLED_CAPABILITIES);
    assert!(source.contains(&format!("export const SDK_VERSION = '{SDK_VERSION}';")));
}

/// In-tree packages must install on this core: their "sdk" range is met and every permission is known.
#[test]
fn in_tree_manifests_declare_a_satisfied_sdk_and_known_permissions() {
    let mut problems = Vec::new();
    for dir in ["plugins", "widgets"] {
        let Ok(entries) = std::fs::read_dir(repo_root().join(dir)) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(raw) = std::fs::read_to_string(entry.path().join("manifest.json")) else {
                continue;
            };
            let manifest: Value = serde_json::from_str(&raw).unwrap();
            let at = format!("{dir}/{}", entry.file_name().to_string_lossy());
            if let Some((key, params)) = sdk::incompatibility(&manifest, SDK_VERSION) {
                problems.push(format!("{at}: {key} {params:?}"));
            }
            let min_kernel = manifest.pointer("/compat/min_kernel").and_then(Value::as_str).unwrap_or("0");
            if manifest.get("sdk").is_some()
                && dlabs_plugin_host::compare_version(min_kernel, "1.8.0").is_lt()
            {
                problems.push(format!("{at}: an SDK package needs compat.min_kernel >= 1.8.0"));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
