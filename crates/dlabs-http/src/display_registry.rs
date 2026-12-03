//! Per-tab desktop assignment for `extend` display mode (upstream `DisplayRegistry`).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// Longer than the slowest heartbeat a throttled background tab still manages (~1/min).
pub const TTL_SECONDS: i64 = 150;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayClaim {
    pub display: String,
    pub since: i64,
    pub seen: i64,
}

/// Tracks which browser tab holds which numbered desktop in `extend` mode.
#[derive(Debug, Default)]
pub struct DisplayRegistry {
    claims: Mutex<HashMap<String, DisplayClaim>>,
}

impl DisplayRegistry {
    /// Settles the desktop for `tab_id` and refreshes its claim; returns the desktop number string.
    pub fn heartbeat(&self, tab_id: &str, held: Option<&str>, preferred: Option<&str>) -> String {
        let now = unix_now();
        let mut guard = self
            .claims
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let next = assign(std::mem::take(&mut *guard), tab_id, held, preferred, now);
        let display = next
            .get(tab_id)
            .map(|c| c.display.clone())
            .unwrap_or_else(|| "1".to_string());
        *guard = next;
        display
    }

    /// Drops `tab_id`'s claim immediately (on `pagehide` or when display mode leaves `extend`).
    pub fn release(&self, tab_id: &str) {
        let mut guard = self
            .claims
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.remove(tab_id);
    }
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Pure assignment: keeps the held desktop unless an older live tab already holds it (duplicated
/// tab), else takes `preferred` when free, else picks the lowest free integer starting at 1.
pub fn assign(
    mut claims: HashMap<String, DisplayClaim>,
    tab_id: &str,
    held: Option<&str>,
    preferred: Option<&str>,
    now: i64,
) -> HashMap<String, DisplayClaim> {
    claims.retain(|_, c| now - c.seen <= TTL_SECONDS);
    let mine = claims.remove(tab_id);

    let mut since = mine.as_ref().map(|c| c.since).unwrap_or(now);
    let mut taken_by: HashMap<String, i64> = HashMap::new();
    for claim in claims.values() {
        taken_by
            .entry(claim.display.clone())
            .and_modify(|earliest| *earliest = (*earliest).min(claim.since))
            .or_insert(claim.since);
    }

    let candidate: Option<&str> = mine.as_ref().map(|c| c.display.as_str()).or(held).or(preferred);
    let is_free = |d: &str| -> bool {
        match taken_by.get(d) {
            None => true,
            Some(&other_since) => {
                matches!(&mine, Some(m) if m.display == d && since < other_since)
            }
        }
    };

    let wanted = match candidate {
        Some(d) if is_free(d) => d.to_string(),
        _ => {
            let mut n = 1usize;
            while taken_by.contains_key(&n.to_string()) {
                n += 1;
            }
            since = now;
            n.to_string()
        }
    };

    claims.insert(
        tab_id.to_string(),
        DisplayClaim {
            display: wanted,
            since,
            seen: now,
        },
    );
    claims
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claim_for(
        claims: HashMap<String, DisplayClaim>,
        tab: &str,
        held: Option<&str>,
        preferred: Option<&str>,
        now: i64,
    ) -> (HashMap<String, DisplayClaim>, String) {
        let next = assign(claims, tab, held, preferred, now);
        let display = next.get(tab).unwrap().display.clone();
        (next, display)
    }

    #[test]
    fn first_tab_becomes_desktop_1_and_next_tab_desktop_2() {
        let (claims, a) = claim_for(HashMap::new(), "a", None, None, 100);
        let (_, b) = claim_for(claims, "b", None, None, 101);
        assert_eq!(a, "1");
        assert_eq!(b, "2");
    }

    #[test]
    fn tabs_that_cannot_see_each_other_still_get_different_desktops() {
        let (claims, a) = claim_for(HashMap::new(), "private", None, None, 100);
        let (_, b) = claim_for(claims, "normal", None, None, 100);
        assert_ne!(a, b);
    }

    #[test]
    fn tab_keeps_its_desktop_across_heartbeats() {
        let (claims, _) = claim_for(HashMap::new(), "a", None, None, 100);
        let (claims, b) = claim_for(claims, "b", None, None, 101);
        let (_, again) = claim_for(claims, "b", Some(&b), None, 140);
        assert_eq!(again, "2");
    }

    #[test]
    fn duplicated_tab_carrying_same_remembered_desktop_gets_another_one() {
        let (claims, _) = claim_for(HashMap::new(), "a", None, None, 100);
        let (claims, _) = claim_for(claims, "b", None, None, 101);
        let (_, dup) = claim_for(claims, "b-copy", Some("2"), Some("2"), 150);
        assert_eq!(dup, "3");
    }

    #[test]
    fn reload_gets_its_desktop_back_once_old_page_released_it() {
        let (claims, _) = claim_for(HashMap::new(), "a", None, None, 100);
        let (mut claims, _) = claim_for(claims, "b", None, None, 101);
        claims.remove("b");
        let (_, reloaded) = claim_for(claims, "b-reloaded", None, Some("2"), 160);
        assert_eq!(reloaded, "2");
    }

    #[test]
    fn closed_tab_frees_its_desktop_after_ttl() {
        let (claims, _) = claim_for(HashMap::new(), "a", None, None, 100);
        let (_, next) = claim_for(claims, "b", None, None, 100 + TTL_SECONDS + 1);
        assert_eq!(next, "1");
    }

    #[test]
    fn lowest_free_number_is_reused() {
        let (claims, _) = claim_for(HashMap::new(), "a", None, None, 100);
        let (claims, _) = claim_for(claims, "b", None, None, 101);
        let (mut claims, _) = claim_for(claims, "c", None, None, 102);
        claims.remove("b");
        let (_, d) = claim_for(claims, "d", None, None, 103);
        assert_eq!(d, "2");
    }
}
