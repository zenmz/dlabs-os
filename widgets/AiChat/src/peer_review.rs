//! PeerReview guard and approval for assistant persona and memory files.

use std::collections::HashMap;
use chrono::Utc;
use dlabs_plugin_sdk::capabilities::files;
use serde::{Deserialize, Serialize};

pub const FILES: [&str; 2] = ["MEMORY.md", "PERSONA.md"];
const STORAGE_SCOPE: &str = "storage";
const REVIEW_PREFIX: &str = "ai-chat/review";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewItem {
    pub id: String,
    pub file: String,
    pub proposed: String,
    pub current: String,
    pub at: String,
}

pub fn strip_tool_call_leak(content: &str) -> String {
    let mut s = content.trim_end();
    loop {
        let prev_len = s.len();
        for tag in [
            "</content>", "</parameter>", "</invoke>", "</function_calls>",
            "</tool_call>", "</antcall>",
        ] {
            if let Some(stripped) = s.strip_suffix(tag) {
                s = stripped.trim_end();
            }
        }
        if s.len() == prev_len {
            break;
        }
    }
    s.to_string()
}

pub struct PeerReview;

impl PeerReview {
    pub fn read_file(name: &str) -> String {
        let path = format!("ai-chat/{name}");
        files::read_to_string(STORAGE_SCOPE, &path)
            .map(|c| strip_tool_call_leak(&c))
            .unwrap_or_default()
    }

    pub fn write_file(name: &str, content: &str) -> Result<(), String> {
        let path = format!("ai-chat/{name}");
        files::write_str(STORAGE_SCOPE, &path, content)
    }

    pub fn snapshot() -> HashMap<String, Option<String>> {
        let mut map = HashMap::new();
        for f in FILES {
            let path = format!("ai-chat/{f}");
            let content = files::read_to_string(STORAGE_SCOPE, &path).ok();
            map.insert(f.to_string(), content);
        }
        map
    }

    pub fn guard(before: &HashMap<String, Option<String>>) {
        let now_tag = Utc::now().format("%Y%m%d-%H%M%S").to_string();
        for f in FILES {
            let path = format!("ai-chat/{f}");
            let current = files::read_to_string(STORAGE_SCOPE, &path).ok();
            let prev = before.get(f).and_then(|o| o.as_deref());

            if current.as_deref() != prev {
                if let Some(curr) = current {
                    let review_name = format!("{}-{f}", now_tag);
                    let review_path = format!("{REVIEW_PREFIX}/{review_name}");
                    let _ = files::write_str(STORAGE_SCOPE, &review_path, &curr);
                }
                // Revert
                if let Some(old) = prev {
                    let _ = files::write_str(STORAGE_SCOPE, &path, old);
                } else {
                    let _ = files::delete(STORAGE_SCOPE, &path);
                }
            }
        }
    }

    pub fn pending() -> Vec<ReviewItem> {
        let Ok(file_names) = files::list(STORAGE_SCOPE, REVIEW_PREFIX) else {
            return Vec::new();
        };

        let mut items = Vec::new();
        for name in file_names {
            // Pattern: {tag}-{file}.md
            let (at_part, file_part) = match name.rsplit_once('-') {
                Some((a, f)) => (a, f),
                None => continue,
            };
            if !FILES.contains(&file_part) {
                continue;
            }
            let file_str = file_part.to_string();
            let at_str = at_part.to_string();
            let review_path = format!("{REVIEW_PREFIX}/{name}");
            let proposed = files::read_to_string(STORAGE_SCOPE, &review_path).unwrap_or_default();
            let current = Self::read_file(&file_str);

            items.push(ReviewItem {
                id: name,
                file: file_str,
                proposed,
                current,
                at: at_str,
            });
        }
        items
    }

    pub fn accept(id: &str) -> bool {
        let parts: Vec<&str> = id.rsplitn(2, '-').collect();
        if parts.len() < 2 {
            return false;
        }
        let file_part = parts[0];
        if !FILES.contains(&file_part) {
            return false;
        }

        let review_path = format!("{REVIEW_PREFIX}/{id}");
        let Ok(proposed) = files::read_to_string(STORAGE_SCOPE, &review_path) else {
            return false;
        };

        let target_path = format!("ai-chat/{file_part}");
        let _ = files::write_str(STORAGE_SCOPE, &target_path, &proposed);
        let _ = files::delete(STORAGE_SCOPE, &review_path);
        true
    }

    pub fn discard(id: &str) -> bool {
        let review_path = format!("{REVIEW_PREFIX}/{id}");
        files::delete(STORAGE_SCOPE, &review_path).is_ok()
    }
}
