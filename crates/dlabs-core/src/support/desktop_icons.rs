use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DesktopIcon {
    pub id: String,
    pub title: String,
    pub icon: String,
    pub row: i32,
    pub col: i32,
    pub action: String,
}

#[derive(Debug, Clone)]
pub struct DesktopIconsManager {
    icons: Arc<RwLock<Vec<DesktopIcon>>>,
}

impl Default for DesktopIconsManager {
    fn default() -> Self {
        Self {
            icons: Arc::new(RwLock::new(vec![
                DesktopIcon {
                    id: "system".to_string(),
                    title: "System".to_string(),
                    icon: "settings".to_string(),
                    row: 0,
                    col: 0,
                    action: "open:dsystem".to_string(),
                },
                DesktopIcon {
                    id: "webenv".to_string(),
                    title: "WebEnv".to_string(),
                    icon: "globe".to_string(),
                    row: 1,
                    col: 0,
                    action: "open:dwebenv".to_string(),
                },
            ])),
        }
    }
}

impl DesktopIconsManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_icons(&self) -> Vec<DesktopIcon> {
        self.icons.read().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn set_icons(&self, new_icons: Vec<DesktopIcon>) {
        if let Ok(mut g) = self.icons.write() {
            *g = new_icons;
        }
    }
}
