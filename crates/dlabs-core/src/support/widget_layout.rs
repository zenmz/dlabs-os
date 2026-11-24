use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WidgetGridEntry {
    pub key: String,
    pub col: i32,
    pub row: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub col_span: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row_span: Option<i32>,
}

#[derive(Debug, Clone, Default)]
pub struct WidgetLayoutManager {
    layout: Arc<RwLock<HashMap<String, WidgetGridEntry>>>,
}

impl WidgetLayoutManager {
    pub const GRID_COLUMNS: i32 = 24;
    pub const GRID_ROWS: i32 = 14;

    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_layout(&self) -> HashMap<String, WidgetGridEntry> {
        self.layout.read().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn set_position(&self, key: &str, col: i32, row: i32) -> Result<WidgetGridEntry, String> {
        if !(0..Self::GRID_COLUMNS).contains(&col) || !(0..Self::GRID_ROWS).contains(&row) {
            return Err("col/row outside grid bounds (col 0-23, row 0-13)".to_string());
        }

        let mut map = self
            .layout
            .write()
            .map_err(|_| "Failed to lock layout".to_string())?;

        let entry = map.entry(key.to_string()).or_insert_with(|| WidgetGridEntry {
            key: key.to_string(),
            col,
            row,
            col_span: None,
            row_span: None,
        });

        entry.col = col;
        entry.row = row;
        Ok(entry.clone())
    }

    pub fn set_size(
        &self,
        key: &str,
        col_span: i32,
        row_span: i32,
    ) -> Result<WidgetGridEntry, String> {
        if !(1..=Self::GRID_COLUMNS).contains(&col_span) || !(1..=Self::GRID_ROWS).contains(&row_span) {
            return Err("col_span/row_span outside grid bounds (colSpan 1-24, rowSpan 1-14)".to_string());
        }

        let mut map = self
            .layout
            .write()
            .map_err(|_| "Failed to lock layout".to_string())?;

        let entry = map.entry(key.to_string()).or_insert_with(|| WidgetGridEntry {
            key: key.to_string(),
            col: 0,
            row: 0,
            col_span: Some(col_span),
            row_span: Some(row_span),
        });

        entry.col_span = Some(col_span);
        entry.row_span = Some(row_span);
        Ok(entry.clone())
    }
}
