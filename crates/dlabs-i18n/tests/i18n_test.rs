#![allow(clippy::unwrap_used, clippy::expect_used)]

use dlabs_i18n::{Catalog, I18n, I18nError};

#[test]
fn test_embedded_catalogs_loaded() {
    let i18n = I18n::with_embedded().expect("embedded catalogs should parse successfully");

    let mut locales = i18n.available_locales();
    locales.sort();
    assert_eq!(locales, vec!["en", "id"]);

    let en_cat = i18n.catalog("en").expect("en catalog should exist");
    let id_cat = i18n.catalog("id").expect("id catalog should exist");

    assert!(en_cat.len() >= 490, "en catalog should have >= 490 keys, got {}", en_cat.len());
    assert!(id_cat.len() >= 490, "id catalog should have >= 490 keys, got {}", id_cat.len());
}

#[test]
fn test_kernel_keys_resolve_in_en_and_id() {
    let i18n = I18n::with_embedded().expect("embedded catalogs should parse");

    // Keys required by kernel modules
    let kernel_keys = [
        "desktop.locale_unsupported",
        "http.cross_site_rejected",
        "http.request_marker_required",
        "p2p.contact_self_removal",
        "agent_mesh.invalid_endpoint",
        "agent_mesh.not_pending",
    ];

    for key in kernel_keys {
        assert!(
            i18n.catalog("en").unwrap().contains_key(key),
            "key '{key}' missing from en catalog"
        );
        assert!(
            i18n.catalog("id").unwrap().contains_key(key),
            "key '{key}' missing from id catalog"
        );

        let en_val = i18n.t(key, "en").expect("should resolve in en");
        let id_val = i18n.t(key, "id").expect("should resolve in id");

        assert!(!en_val.is_empty(), "en translation for '{key}' is empty");
        assert!(!id_val.is_empty(), "id translation for '{key}' is empty");
    }
}

#[test]
fn test_param_interpolation() {
    let i18n = I18n::with_embedded().expect("embedded catalogs should parse");

    let en_msg = i18n
        .translate_params("desktop.locale_unsupported", [("locale", "fr")], "en")
        .expect("translation should succeed");
    assert_eq!(en_msg, "Locale \"fr\" is not supported yet.");

    let id_msg = i18n
        .translate_params("desktop.locale_unsupported", [("locale", "fr")], "id")
        .expect("translation should succeed");
    assert_eq!(id_msg, "Locale \"fr\" belum didukung.");
}

#[test]
fn test_plugin_namespaces() {
    let i18n = I18n::with_embedded().expect("embedded catalogs should parse");

    let en_msg = i18n
        .translate_params(
            "dsystem::errors.item_not_installed",
            [("type", "plugin"), ("slug", "dchat")],
            "en",
        )
        .expect("translation should succeed");
    assert_eq!(en_msg, "plugin \"dchat\" is not installed.");

    let id_msg = i18n
        .translate_params(
            "dsystem::errors.item_not_installed",
            [("type", "ekstensi"), ("slug", "dchat")],
            "id",
        )
        .expect("translation should succeed");
    assert_eq!(id_msg, "ekstensi \"dchat\" tidak terpasang.");
}

#[test]
fn test_fallback_locale() {
    let mut i18n = I18n::new();
    let mut en_catalog = Catalog::new();
    en_catalog.insert("only.in.en", "English text :value");
    let id_catalog = Catalog::new();

    i18n.add_catalog("en", en_catalog);
    i18n.add_catalog("id", id_catalog);

    // Requesting 'id' for a key that only exists in 'en' falls back to 'en'
    let res = i18n
        .translate_params("only.in.en", [("value", "42")], "id")
        .expect("should fallback to en");
    assert_eq!(res, "English text 42");
}

#[test]
fn test_missing_key_fails_strictly() {
    let i18n = I18n::with_embedded().expect("embedded catalogs should parse");

    let res = i18n.t("non.existent.key.xyz", "en");
    assert!(res.is_err());
    match res {
        Err(I18nError::MissingKey { key, locale }) => {
            assert_eq!(key, "non.existent.key.xyz");
            assert_eq!(locale, "en");
        }
        _ => panic!("Expected MissingKey error"),
    }
}
