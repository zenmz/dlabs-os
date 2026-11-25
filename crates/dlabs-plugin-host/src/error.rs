use thiserror::Error;

#[derive(Debug, Error)]
pub enum PluginHostError {
    #[error("Engine initialization error: {0}")]
    Engine(String),

    #[error("Compile error: {0}")]
    Compile(String),

    #[error("Instantiation error for plugin '{0}': {1}")]
    Instantiation(String, String),

    #[error("Package not found: '{0}'")]
    PackageNotFound(String),

    #[error("Guest trap during execution of plugin '{0}': {1}")]
    Trap(String, String),

    #[error("Guest timeout during execution of plugin '{0}' after {1}s")]
    Timeout(String, u64),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Wasmtime runtime error: {0}")]
    Wasmtime(#[from] wasmtime::Error),

    #[error("HTTP dispatch error: {0}")]
    Http(String),
}
