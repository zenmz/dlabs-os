//! Native Rust route registration and inventory.

/// Tracks native Rust routes registered in the application.
#[derive(Debug, Default, Clone)]
pub struct RouteRegistry {
    routes: Vec<RegisteredRoute>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisteredRoute {
    pub method: String,
    pub path: String,
    pub module: String,
}

impl RouteRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, method: &str, path: &str, module: &str) {
        self.routes.push(RegisteredRoute {
            method: method.to_ascii_uppercase(),
            path: path.to_string(),
            module: module.to_string(),
        });
    }

    pub fn routes(&self) -> &[RegisteredRoute] {
        &self.routes
    }

    pub fn contains(&self, method: &str, path: &str) -> bool {
        let m = method.to_ascii_uppercase();
        self.routes.iter().any(|r| r.method == m && r.path == path)
    }
}
