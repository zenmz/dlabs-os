use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WindowState {
    pub id: String,
    pub title: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub is_minimized: bool,
    pub is_maximized: bool,
    pub z_index: u32,
}

#[derive(Debug, Clone, Default)]
pub struct WindowLayoutManager {
    windows: Arc<RwLock<HashMap<String, WindowState>>>,
}

impl WindowLayoutManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_layout(&self) -> Vec<WindowState> {
        self.windows
            .read()
            .map(|g| g.values().cloned().collect())
            .unwrap_or_default()
    }

    pub fn get_window(&self, id: &str) -> Option<WindowState> {
        self.windows.read().ok().and_then(|g| g.get(id).cloned())
    }

    pub fn update_window(&self, window: WindowState) {
        if let Ok(mut g) = self.windows.write() {
            g.insert(window.id.clone(), window);
        }
    }

    pub fn close_window(&self, id: &str) -> bool {
        self.windows.write().map(|mut g| g.remove(id).is_some()).unwrap_or(false)
    }
}
