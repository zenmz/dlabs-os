use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum I18nError {
    #[error("Translation key '{key}' not found for locale '{locale}'")]
    MissingKey { key: String, locale: String },

    #[error("Failed to parse catalog JSON: {0}")]
    InvalidCatalog(String),
}
