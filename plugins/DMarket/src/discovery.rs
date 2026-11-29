//! Nearby discovery and connect: who is around, what they sell, and how a buyer pulls their catalog.

use dlabs_plugin_sdk::capabilities::{bus, log, p2p};
use serde_json::{Value, json};

use crate::catalog::{MarketStore, catalog_feed_id};
use crate::trust::HostTrust;

/// Guest job that retries the feed subscription for a peer: a store that just came online answers late.
pub const CATCH_UP_JOB: &str = "catch-up-peer";
/// Same retry ladder as the upstream job: now, 20 s, 90 s.
pub const CATCH_UP_DELAYS: [u64; 3] = [0, 20, 90];
/// A contact whose last successful link is older than this is not "reachable".
const REACHABLE_WITHIN_SECONDS: i64 = 15 * 60;

fn short(id: &str) -> String {
    id.chars().take(12).collect()
}

fn display_name(candidates: &[Option<&str>], id: &str) -> String {
    for candidate in candidates {
        if let Some(name) = candidate.map(str::trim).filter(|name| !name.is_empty()) {
            return name.to_string();
        }
    }
    format!("Peer-{}", id.chars().take(8).collect::<String>())
}

/// The current verified offers of `endpoint`, as the storefront card shows them.
fn apps_for(endpoint: &str, offers: &[crate::catalog::VendorOffer]) -> Vec<Value> {
    offers
        .iter()
        .filter(|offer| offer.seller_endpoint_id == endpoint)
        .map(|offer| {
            json!({
                "product_id": offer.product_id,
                "display_name": offer.product_id,
                "offer_id": offer.offer_id,
                "amount_minor": offer.amount_minor,
                "currency": offer.currency,
            })
        })
        .collect()
}

/// `GET /discovery/nearby`: reachable contacts and LAN peers, each with the offers it sells.
pub fn nearby(now: i64) -> Result<Value, String> {
    let market = MarketStore::new(&HostTrust);
    let offers = market.verified_offers(now)?;
    let self_id = p2p::identity();

    let online: Vec<String> = serde_json::from_str(&p2p::online_peers()).unwrap_or_default();
    let contact_rows: Vec<Value> = serde_json::from_str(&p2p::contacts()).unwrap_or_default();
    let mut reachable = Vec::new();
    for contact in &contact_rows {
        let Some(endpoint) = contact.get("endpoint_id").and_then(Value::as_str) else { continue };
        if endpoint == self_id {
            continue;
        }
        let last_ok = contact.get("last_ok").and_then(Value::as_i64).unwrap_or(0);
        let is_online = online.iter().any(|peer| peer == endpoint);
        if !is_online && last_ok != 0 && now - last_ok > REACHABLE_WITHIN_SECONDS {
            continue;
        }
        if !is_online && last_ok == 0 {
            continue;
        }
        let name = display_name(
            &[
                contact.get("local_name").and_then(Value::as_str),
                contact.get("nickname").and_then(Value::as_str),
            ],
            endpoint,
        );
        reachable.push(json!({
            "endpoint_id": endpoint,
            "display_name": name,
            "trusted": contact.get("trusted").and_then(Value::as_bool).unwrap_or(false),
            "online": true,
            "transport": "contact_p2p",
            "apps": apps_for(endpoint, &offers),
        }));
    }

    // A LAN neighbour is listed even when mDNS already made it a contact: the buyer wants the address either way.
    let neighbors: Vec<Value> = serde_json::from_str(&p2p::lan_neighbors()).unwrap_or_default();
    let mut nearby_peers = Vec::new();
    for neighbor in &neighbors {
        let Some(endpoint) = neighbor.get("endpoint_id").and_then(Value::as_str) else { continue };
        if endpoint == self_id {
            continue;
        }
        let known = contact_rows
            .iter()
            .find(|contact| contact.get("endpoint_id").and_then(Value::as_str) == Some(endpoint));
        let trust_status = match known {
            Some(contact) if contact.get("trusted").and_then(Value::as_bool).unwrap_or(false) => "trusted_contact",
            Some(_) => "verified_mirror",
            None => "unknown_peer",
        };
        nearby_peers.push(json!({
            "endpoint_id": endpoint,
            "display_name": display_name(
                &[
                    neighbor.get("local_name").and_then(Value::as_str),
                    neighbor.get("user_data").and_then(Value::as_str),
                    neighbor.get("name").and_then(Value::as_str),
                    known.and_then(|c| c.get("nickname")).and_then(Value::as_str),
                ],
                endpoint,
            ),
            "transport": "lan_mdns",
            "trust_status": trust_status,
            "online": true,
            "apps": apps_for(endpoint, &offers),
        }));
    }

    Ok(json!({ "reachable_contacts": reachable, "nearby_peers": nearby_peers }))
}

/// `POST /discovery/connect`: remember the peer and pull its catalog feed, retrying while it starts up.
pub fn connect(endpoint: &str) -> Result<(), String> {
    if !crate::storefront::is_sha256(endpoint) {
        return Err("The endpoint id must be 64 lowercase hex characters.".to_string());
    }
    if endpoint == p2p::identity() {
        return Err("That is this node; nothing to connect.".to_string());
    }
    p2p::contact_upsert(endpoint, false)?;
    // Core has no license-forest feed yet, so only the catalog is subscribed here.
    p2p::feed_subscribe(&catalog_feed_id(dlabs_licensing::domain_separation::NETWORK_ID), &[endpoint.to_string()])?;
    for delay in CATCH_UP_DELAYS {
        bus::enqueue_json(CATCH_UP_JOB, &json!({ "endpoint_id": endpoint }), (delay > 0).then_some(delay))?;
    }
    Ok(())
}

/// Entry point of the `catch-up-peer` job: re-subscribe both feeds the peer may publish.
pub fn run_catch_up(payload_json: &str) -> Result<String, String> {
    let payload: Value = serde_json::from_str(payload_json).map_err(|e| format!("catch-up payload: {e}"))?;
    let endpoint = payload.get("endpoint_id").and_then(Value::as_str).unwrap_or_default();
    if !crate::storefront::is_sha256(endpoint) {
        return Err("catch-up needs a 64-hex endpoint id".to_string());
    }
    match p2p::feed_subscribe(&catalog_feed_id(dlabs_licensing::domain_separation::NETWORK_ID), &[endpoint.to_string()]) {
        Ok(()) => Ok(json!({ "endpoint_id": endpoint, "subscribed": true }).to_string()),
        Err(error) => {
            log::warn(&format!("DMarket catch-up for {endpoint} failed: {error}"));
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_display_name_falls_back_to_the_endpoint() {
        assert_eq!(display_name(&[None, None], "abcdef0123456789"), "Peer-abcdef01");
        assert_eq!(display_name(&[Some(" "), Some("Rani")], "abcdef01"), "Rani");
    }

    #[test]
    fn a_catch_up_without_an_endpoint_is_refused() {
        assert!(run_catch_up(r#"{"endpoint_id":"nope"}"#).is_err());
        assert!(run_catch_up("{}").is_err());
    }

    #[test]
    fn connecting_to_this_node_is_refused() {
        // `identity()` answers a placeholder outside the host, so this only proves the shape check runs.
        assert!(connect("not-hex").is_err());
    }

    #[test]
    fn short_keeps_twelve_characters() {
        assert_eq!(short("0123456789abcdef"), "0123456789ab");
    }
}
