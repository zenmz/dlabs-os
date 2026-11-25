use crate::capabilities::bindings::dlabsos::plugin::log::Level;

/// Emit a structured log message tagged with the calling package's slug.
pub fn plugin_log(slug: &str, level: Level, message: &str) {
    match level {
        Level::Trace => tracing::trace!(slug = %slug, "[plugin:{slug}] {message}"),
        Level::Debug => tracing::debug!(slug = %slug, "[plugin:{slug}] {message}"),
        Level::Info => tracing::info!(slug = %slug, "[plugin:{slug}] {message}"),
        Level::Warn => tracing::warn!(slug = %slug, "[plugin:{slug}] {message}"),
        Level::Error => tracing::error!(slug = %slug, "[plugin:{slug}] {message}"),
    }
}
