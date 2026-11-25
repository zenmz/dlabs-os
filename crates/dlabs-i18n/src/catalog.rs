use std::collections::BTreeMap;

use crate::error::I18nError;

/// An in-memory catalog of translation key-value pairs for a single locale.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalog {
    entries: BTreeMap<String, String>,
}

impl Catalog {
    /// Creates an empty catalog.
    #[must_use]
    pub fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }

    /// Loads a catalog from a JSON string containing flat key-value pairs.
    pub fn from_json_str(json: &str) -> Result<Self, I18nError> {
        let entries: BTreeMap<String, String> = serde_json::from_str(json)
            .map_err(|e| I18nError::InvalidCatalog(e.to_string()))?;
        Ok(Self { entries })
    }

    /// Retrieves a translation template by key.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries.get(key).map(String::as_str)
    }

    /// Inserts a key-value pair into the catalog.
    pub fn insert(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.entries.insert(key.into(), value.into());
    }

    /// Returns the number of entries in the catalog.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns true if the catalog has no entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Checks if a key exists in this catalog.
    #[must_use]
    pub fn contains_key(&self, key: &str) -> bool {
        self.entries.contains_key(key)
    }

    /// Returns an iterator over all keys.
    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.entries.keys()
    }
}
