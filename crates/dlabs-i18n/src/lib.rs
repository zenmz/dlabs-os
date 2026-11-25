pub mod catalog;
pub mod error;

use std::collections::{BTreeMap, HashMap};

pub use catalog::Catalog;
pub use error::I18nError;

/// Embedded default catalogs exported from the authoritative backend translations.
pub const EMBEDDED_CATALOG_EN: &str = include_str!("../catalogs/en.json");
pub const EMBEDDED_CATALOG_ID: &str = include_str!("../catalogs/id.json");

/// Translation manager supporting fallback locales, parameter interpolation,
/// and namespaced keys.
#[derive(Debug, Clone)]
pub struct I18n {
    catalogs: HashMap<String, Catalog>,
    fallback_locale: String,
}

impl Default for I18n {
    fn default() -> Self {
        Self::with_embedded().unwrap_or_else(|_| Self {
            catalogs: HashMap::new(),
            fallback_locale: "en".to_string(),
        })
    }
}

impl I18n {
    /// Creates a new empty I18n manager with default fallback "en".
    #[must_use]
    pub fn new() -> Self {
        Self {
            catalogs: HashMap::new(),
            fallback_locale: "en".to_string(),
        }
    }

    /// Creates an I18n manager initialized with the embedded English and Indonesian catalogs.
    pub fn with_embedded() -> Result<Self, I18nError> {
        let mut i18n = Self::new();
        let en_catalog = Catalog::from_json_str(EMBEDDED_CATALOG_EN)?;
        let id_catalog = Catalog::from_json_str(EMBEDDED_CATALOG_ID)?;
        i18n.add_catalog("en", en_catalog);
        i18n.add_catalog("id", id_catalog);
        Ok(i18n)
    }

    /// Sets the fallback locale (defaults to "en").
    pub fn set_fallback_locale(&mut self, locale: impl Into<String>) {
        self.fallback_locale = locale.into();
    }

    /// Returns the current fallback locale.
    #[must_use]
    pub fn fallback_locale(&self) -> &str {
        &self.fallback_locale
    }

    /// Adds a catalog for a specific locale.
    pub fn add_catalog(&mut self, locale: impl Into<String>, catalog: Catalog) {
        self.catalogs.insert(locale.into(), catalog);
    }

    /// Gets a reference to the catalog for a specific locale if loaded.
    #[must_use]
    pub fn catalog(&self, locale: &str) -> Option<&Catalog> {
        self.catalogs.get(locale)
    }

    /// Returns a list of all loaded locale codes.
    #[must_use]
    pub fn available_locales(&self) -> Vec<String> {
        let mut list: Vec<String> = self.catalogs.keys().cloned().collect();
        list.sort();
        list
    }

    /// Translates a key for the given locale with parameter interpolation.
    ///
    /// Resolution order:
    /// 1. Requested locale
    /// 2. Fallback locale ("en")
    /// 3. Returns `Err(I18nError::MissingKey)` if not found.
    ///
    /// Parameters matching `:param` in the translation template are replaced with
    /// the provided values.
    pub fn translate(
        &self,
        key: &str,
        params: &BTreeMap<String, String>,
        locale: &str,
    ) -> Result<String, I18nError> {
        let template = self
            .catalogs
            .get(locale)
            .and_then(|c| c.get(key))
            .or_else(|| {
                if locale != self.fallback_locale {
                    self.catalogs.get(&self.fallback_locale).and_then(|c| c.get(key))
                } else {
                    None
                }
            })
            .ok_or_else(|| I18nError::MissingKey {
                key: key.to_string(),
                locale: locale.to_string(),
            })?;

        Ok(interpolate(template, params))
    }

    /// Translates a key with an iterator of key-value parameter pairs.
    pub fn translate_params<I, K, V>(
        &self,
        key: &str,
        params: I,
        locale: &str,
    ) -> Result<String, I18nError>
    where
        I: IntoIterator<Item = (K, V)>,
        K: AsRef<str>,
        V: AsRef<str>,
    {
        let mut map = BTreeMap::new();
        for (k, v) in params {
            map.insert(k.as_ref().to_string(), v.as_ref().to_string());
        }
        self.translate(key, &map, locale)
    }

    /// Translates a key, returning the key itself if no translation is found.
    #[must_use]
    pub fn translate_or_key(
        &self,
        key: &str,
        params: &BTreeMap<String, String>,
        locale: &str,
    ) -> String {
        self.translate(key, params, locale)
            .unwrap_or_else(|_| interpolate(key, params))
    }

    /// Shortcut for translating without parameters.
    pub fn t(&self, key: &str, locale: &str) -> Result<String, I18nError> {
        static EMPTY_PARAMS: std::sync::LazyLock<BTreeMap<String, String>> =
            std::sync::LazyLock::new(BTreeMap::new);
        self.translate(key, &EMPTY_PARAMS, locale)
    }
}

/// Replaces `:param` placeholders with values from `params`.
fn interpolate(template: &str, params: &BTreeMap<String, String>) -> String {
    if params.is_empty() {
        return template.to_string();
    }

    let mut result = template.to_string();
    for (k, v) in params {
        let placeholder = format!(":{k}");
        result = result.replace(&placeholder, v);
    }
    result
}
