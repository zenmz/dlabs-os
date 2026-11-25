use dlabs_i18n::I18n;
use std::collections::BTreeMap;

/// Translate a message key with optional JSON parameters and target locale.
pub fn i18n_translate(
    i18n: &I18n,
    default_locale: &str,
    key: &str,
    params_json: Option<&str>,
    locale: Option<&str>,
) -> String {
    let loc = locale.filter(|l| !l.is_empty()).unwrap_or(default_locale);
    let params: BTreeMap<String, String> = params_json
        .and_then(|json| serde_json::from_str(json).ok())
        .unwrap_or_default();

    match i18n.translate(key, &params, loc) {
        Ok(translated) => translated,
        Err(_) => key.to_string(),
    }
}
