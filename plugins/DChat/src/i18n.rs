//! `dchat::errors.*` catalogs, ported verbatim from the PHP `lang/{en,id}/errors.php`.

use serde_json::{Map, Value};
use std::sync::LazyLock;

static EN: LazyLock<Map<String, Value>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../lang/en.json")).unwrap_or_default());
static ID: LazyLock<Map<String, Value>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../lang/id.json")).unwrap_or_default());

fn catalog(locale: &str) -> &'static Map<String, Value> {
    if locale.starts_with("id") { &ID } else { &EN }
}
/// Laravel `__($key, $params)`: unknown keys return the key; `:name` placeholders are replaced longest-first.
pub fn trans(locale: &str, key: &str, params: &Map<String, Value>) -> String {
    let mut text = catalog(locale)
        .get(key)
        .or_else(|| catalog("en").get(key))
        .and_then(Value::as_str)
        .unwrap_or(key)
        .to_string();
    let mut names: Vec<&String> = params.keys().collect();
    names.sort_by_key(|k| std::cmp::Reverse(k.len()));
    for name in names {
        let value = match &params[name.as_str()] {
            Value::String(s) => s.clone(),
            Value::Null => String::new(),
            other => other.to_string(),
        };
        text = text.replace(&format!(":{name}"), &value);
    }
    text
}

pub fn t(locale: &str, key: &str) -> String {
    trans(locale, key, &Map::new())
}
