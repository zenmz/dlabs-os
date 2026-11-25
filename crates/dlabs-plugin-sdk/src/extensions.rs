use std::fmt;
use std::sync::Arc;

pub mod code_workbench;
pub mod project_tracker;

pub use code_workbench::*;
pub use project_tracker::*;

pub type ExtensionHandlerFn = Arc<dyn Fn(&str) -> Result<String, String> + Send + Sync>;

pub struct ExtensionHandler {
    pub point: String,
    pub method: String,
    pub handler: ExtensionHandlerFn,
}

impl fmt::Debug for ExtensionHandler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExtensionHandler")
            .field("point", &self.point)
            .field("method", &self.method)
            .finish_non_exhaustive()
    }
}

#[derive(Default, Clone)]
pub struct ExtensionRegistry {
    handlers: Vec<Arc<ExtensionHandler>>,
}

impl fmt::Debug for ExtensionRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExtensionRegistry")
            .field("handlers_count", &self.handlers.len())
            .finish()
    }
}

impl ExtensionRegistry {
    pub fn new() -> Self {
        Self {
            handlers: Vec::new(),
        }
    }

    pub fn register<F>(
        &mut self,
        point: impl Into<String>,
        method: impl Into<String>,
        handler: F,
    ) -> &mut Self
    where
        F: Fn(&str) -> Result<String, String> + Send + Sync + 'static,
    {
        self.handlers.push(Arc::new(ExtensionHandler {
            point: point.into(),
            method: method.into(),
            handler: Arc::new(handler),
        }));
        self
    }

    pub fn call(&self, point: &str, method: &str, input_json: &str) -> Result<String, String> {
        if let Some(h) = self
            .handlers
            .iter()
            .find(|h| h.point == point && h.method == method)
        {
            (h.handler)(input_json)
        } else {
            Err(format!(
                "Extension handler for point '{point}' method '{method}' not found"
            ))
        }
    }
}
