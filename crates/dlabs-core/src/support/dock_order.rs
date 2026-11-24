use std::sync::{Arc, RwLock};

#[derive(Debug, Clone)]
pub struct DockOrderManager {
    order: Arc<RwLock<Vec<String>>>,
}

impl Default for DockOrderManager {
    fn default() -> Self {
        Self {
            order: Arc::new(RwLock::new(vec![
                "dsystem".to_string(),
                "dwebenv".to_string(),
                "dcode".to_string(),
            ])),
        }
    }
}

impl DockOrderManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_order(&self) -> Vec<String> {
        self.order.read().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn set_order(&self, new_order: Vec<String>) {
        if let Ok(mut g) = self.order.write() {
            *g = new_order;
        }
    }
}
