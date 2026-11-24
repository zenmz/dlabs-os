use std::collections::HashMap;
use std::sync::{Arc, RwLock};

#[derive(Debug, Clone, Default)]
pub struct SidebarWidthsManager {
    widths: Arc<RwLock<HashMap<String, u32>>>,
}

impl SidebarWidthsManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_widths(&self) -> HashMap<String, u32> {
        self.widths.read().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn set_width(&self, slug: &str, width: u32) {
        if let Ok(mut g) = self.widths.write() {
            g.insert(slug.to_string(), width);
        }
    }
}
