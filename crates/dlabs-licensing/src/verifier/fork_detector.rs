use crate::governance::AuthorityEvent;
use crate::license::IssuerEvent;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForkEvidence {
    pub fork_type: String, // "same_sequence" or "same_prev"
    pub key: String,
    pub event_hashes: Vec<String>,
}

/// Pure fork detector matching `App\Licensing\Verifier\ForkDetector`.
pub struct ForkDetector;

impl ForkDetector {
    pub fn detect_issuer_forks(events: &[IssuerEvent]) -> Vec<ForkEvidence> {
        let mut forks = Vec::new();

        // 1. Same sequence with different event hashes
        let mut by_seq: HashMap<i64, HashSet<String>> = HashMap::new();
        for e in events {
            if let Ok(h) = e.event_hash() {
                by_seq.entry(e.sequence).or_default().insert(h);
            }
        }
        for (seq, hashes) in by_seq {
            if hashes.len() > 1 {
                forks.push(ForkEvidence {
                    fork_type: "same_sequence".to_string(),
                    key: seq.to_string(),
                    event_hashes: hashes.into_iter().collect(),
                });
            }
        }

        // 2. Same prev_event_hash with different event hashes
        let mut by_prev: HashMap<String, HashSet<String>> = HashMap::new();
        for e in events {
            if let (Some(prev), Ok(h)) = (&e.prev_event_hash, e.event_hash()) {
                by_prev.entry(prev.clone()).or_default().insert(h);
            }
        }
        for (prev, hashes) in by_prev {
            if hashes.len() > 1 {
                forks.push(ForkEvidence {
                    fork_type: "same_prev".to_string(),
                    key: prev,
                    event_hashes: hashes.into_iter().collect(),
                });
            }
        }

        forks
    }

    pub fn detect_authority_forks(events: &[AuthorityEvent]) -> Vec<ForkEvidence> {
        let mut forks = Vec::new();

        let mut by_seq: HashMap<u64, HashSet<String>> = HashMap::new();
        for e in events {
            if let Ok(h) = e.event_hash() {
                by_seq.entry(e.authority_sequence).or_default().insert(h);
            }
        }
        for (seq, hashes) in by_seq {
            if hashes.len() > 1 {
                forks.push(ForkEvidence {
                    fork_type: "same_sequence".to_string(),
                    key: seq.to_string(),
                    event_hashes: hashes.into_iter().collect(),
                });
            }
        }

        let mut by_prev: HashMap<String, HashSet<String>> = HashMap::new();
        for e in events {
            if let (Some(prev), Ok(h)) = (&e.prev_authority_hash, e.event_hash()) {
                by_prev.entry(prev.clone()).or_default().insert(h);
            }
        }
        for (prev, hashes) in by_prev {
            if hashes.len() > 1 {
                forks.push(ForkEvidence {
                    fork_type: "same_prev".to_string(),
                    key: prev,
                    event_hashes: hashes.into_iter().collect(),
                });
            }
        }

        forks
    }

    pub fn has_fork(forks: &[ForkEvidence]) -> bool {
        !forks.is_empty()
    }
}
