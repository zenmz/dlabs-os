//! Episodic search (`recall`) over past chat messages across non-P2P sessions.

use dlabs_plugin_sdk::capabilities::db;
use serde::{Deserialize, Serialize};

pub const MIN_TOKEN_LENGTH: usize = 2;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecallResult {
    pub id: i64,
    pub session_id: String,
    pub role: String,
    pub content: String,
    pub score: f64,
    pub created_at: String,
}

pub struct RecallQuery;

impl RecallQuery {
    pub fn tokens(query: &str) -> Vec<String> {
        let trimmed = query.trim().to_lowercase();
        if trimmed.is_empty() {
            return Vec::new();
        }

        let mut tokens = Vec::new();
        let mut rest = trimmed.as_str();

        // Extract quoted phrases
        while let Some(start) = rest.find('"') {
            if let Some(end) = rest[start + 1..].find('"') {
                let phrase = rest[start + 1..start + 1 + end].trim();
                if !phrase.is_empty() {
                    tokens.push(phrase.to_string());
                }
                let before = &rest[..start];
                let after = &rest[start + 1 + end + 1..];
                for word in before.split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-') {
                    let w = word.trim();
                    if w.len() >= MIN_TOKEN_LENGTH {
                        tokens.push(w.to_string());
                    }
                }
                rest = after;
            } else {
                break;
            }
        }

        for word in rest.split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-') {
            let w = word.trim();
            if w.len() >= MIN_TOKEN_LENGTH {
                tokens.push(w.to_string());
            }
        }

        // Deduplicate while preserving order
        let mut dedup = Vec::new();
        for t in tokens {
            if !dedup.contains(&t) {
                dedup.push(t);
            }
        }
        dedup
    }

    /// Token coverage dominates; repeats add a sqrt bonus; recency is an additive tie-breaker (max +2, gone at day 360).
    pub fn score(content: &str, role: &str, tokens: &[String], age_days: i64) -> f64 {
        if tokens.is_empty() {
            return 0.0;
        }

        let haystack = content.to_lowercase();
        let mut coverage = 0usize;
        let mut repeats = 0usize;
        for token in tokens {
            let hits = haystack.matches(token.as_str()).count();
            if hits > 0 {
                coverage += 1;
                repeats += hits;
            }
        }
        if coverage == 0 {
            return 0.0;
        }

        let mut score = coverage as f64 * 10.0 + (repeats.saturating_sub(coverage) as f64).sqrt();
        if role == "user" {
            score += 0.5;
        }
        score + 2.0 * (1.0 - age_days.max(0) as f64 / 360.0).max(0.0)
    }

    /// Excerpt around the first match rather than the message start, so the hit stays visible.
    pub fn snippet(content: &str, tokens: &[String], radius: usize) -> String {
        let content = content.split_whitespace().collect::<Vec<_>>().join(" ");
        let chars: Vec<char> = content.chars().collect();
        let max = radius * 2;
        if chars.len() <= max {
            return content;
        }

        let lower: Vec<char> = content.to_lowercase().chars().collect();
        let position = tokens
            .iter()
            .filter_map(|token| {
                let needle: Vec<char> = token.chars().collect();
                (!needle.is_empty()).then(|| lower.windows(needle.len()).position(|w| w == needle.as_slice())).flatten()
            })
            .min();
        let Some(position) = position else {
            return chars[..max].iter().collect::<String>() + "…";
        };

        let start = position.saturating_sub(radius);
        let end = (start + max).min(chars.len());
        let excerpt: String = chars[start..end].iter().collect();
        format!(
            "{}{excerpt}{}",
            if start > 0 { "…" } else { "" },
            if start + max < chars.len() { "…" } else { "" }
        )
    }

    pub fn search(query: &str, limit: usize) -> Result<Vec<RecallResult>, String> {
        let tokens = Self::tokens(query);
        if tokens.is_empty() {
            return Ok(Vec::new());
        }

        let rows = db::query(
            "SELECT id, session_id, role, content, created_at \
             FROM ai_chat_messages \
             WHERE session_id NOT LIKE 'p2p-%' \
             ORDER BY id DESC LIMIT 500",
            &[],
        )?;

        let now = chrono::Utc::now();
        let mut scored_results = Vec::new();

        for row in rows {
            let id: i64 = row.get("id").and_then(|s: &str| s.parse().ok()).unwrap_or(0);
            let session_id = row.get("session_id").unwrap_or("").to_string();
            let role = row.get("role").unwrap_or("").to_string();
            let content = row.get("content").unwrap_or("").to_string();
            let created_at_str = row.get("created_at").unwrap_or("").to_string();

            let age_days = if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(&created_at_str) {
                now.signed_duration_since(dt.with_timezone(&chrono::Utc)).num_days().max(0)
            } else {
                0
            };

            let score = Self::score(&content, &role, &tokens, age_days);
            if score > 0.0 {
                scored_results.push(RecallResult {
                    id,
                    session_id,
                    role,
                    content,
                    score,
                    created_at: created_at_str,
                });
            }
        }

        scored_results.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
        if scored_results.len() > limit {
            scored_results.truncate(limit);
        }

        Ok(scored_results)
    }
}
