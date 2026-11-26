//! CA and membership cert — community root of trust, separate from the transport identity.

use axum::{
    extract::{Path as AxPath, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::settings::Settings;
use crate::state::Node;
use crate::util::{
    atomic_write, bad_request, decode_hex32, from_hex, load_or_create_identity, now_ms,
    set_permissions_0600, to_hex, verify_ed25519,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct CertPayload {
    pub(crate) member_endpoint_id: String,
    pub(crate) issued_at: i64,
    #[serde(default)]
    pub(crate) expires_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct MembershipCert {
    pub(crate) payload: CertPayload,
    /// Hex ed25519 signature by the CA key over `serde_json::to_vec(&payload)`.
    pub(crate) signature: String,
    pub(crate) ca_pubkey: String,
}

impl MembershipCert {
    /// Valid signature AND `ca_pubkey` in the trust list; expiry is not enforced here.
    #[allow(dead_code)] // reserved for the mesh/relay phase that verifies peer certs
    pub(crate) fn verify(&self, trusted: &[String]) -> bool {
        if !trusted.iter().any(|t| t == &self.ca_pubkey) {
            return false;
        }
        let Ok(payload_bytes) = serde_json::to_vec(&self.payload) else {
            return false;
        };
        verify_ed25519(&self.ca_pubkey, &self.signature, &payload_bytes)
    }
}

fn err500(e: impl std::fmt::Display) -> axum::response::Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({ "error": e.to_string() })),
    )
        .into_response()
}

pub(crate) fn ca_status_internal(node: &Node) -> serde_json::Value {
    let is_founder = node.ca_key_path.exists();
    let ca_pubkey = if is_founder {
        load_or_create_identity(&node.ca_key_path)
            .ok()
            .map(|k| k.public().to_string())
    } else {
        None
    };
    let has_member_cert = node.membership_cert_path.exists();
    let member_endpoint_id = if has_member_cert {
        std::fs::read(&node.membership_cert_path)
            .ok()
            .and_then(|b| serde_json::from_slice::<MembershipCert>(&b).ok())
            .map(|c| c.payload.member_endpoint_id)
    } else {
        None
    };
    let trusted_ca_pubkeys = Settings::load(&node.config_path).trusted_ca_pubkeys;
    json!({
        "is_founder": is_founder, "ca_pubkey": ca_pubkey,
        "has_member_cert": has_member_cert, "member_endpoint_id": member_endpoint_id,
        "trusted_ca_pubkeys": trusted_ca_pubkeys,
    })
}

pub(crate) async fn ca_status(State(node): State<Node>) -> impl IntoResponse {
    Json(ca_status_internal(&node)).into_response()
}

fn check_member_id(member_endpoint_id: &str) -> anyhow::Result<()> {
    if decode_hex32(member_endpoint_id).is_none() {
        anyhow::bail!("member_endpoint_id must be 64 hex chars");
    }
    Ok(())
}

fn check_ca_pubkey(ca_pubkey: &str) -> anyhow::Result<()> {
    if from_hex(ca_pubkey).map(|b| b.len()) != Some(32) {
        anyhow::bail!("ca_pubkey must be 64 hex chars (32 bytes)");
    }
    Ok(())
}

#[derive(Deserialize)]
pub(crate) struct IssueReq {
    member_endpoint_id: String,
}

/// The first call on a machine creates `ca.key` (that machine becomes founder); local admin action, not dialed over P2P.
pub(crate) fn ca_issue_internal(node: &Node, member_endpoint_id: &str) -> anyhow::Result<MembershipCert> {
    check_member_id(member_endpoint_id)?;
    let ca_key = load_or_create_identity(&node.ca_key_path)?;
    let payload = CertPayload {
        member_endpoint_id: member_endpoint_id.to_string(),
        issued_at: now_ms(),
        expires_at: None,
    };
    let sig = ca_key.sign(&serde_json::to_vec(&payload)?);
    Ok(MembershipCert {
        payload,
        signature: to_hex(&sig.to_bytes()),
        ca_pubkey: ca_key.public().to_string(),
    })
}

pub(crate) async fn ca_issue(
    State(node): State<Node>,
    Json(req): Json<IssueReq>,
) -> impl IntoResponse {
    if let Err(e) = check_member_id(&req.member_endpoint_id) {
        return bad_request(&e.to_string());
    }
    match ca_issue_internal(&node, &req.member_endpoint_id) {
        Ok(cert) => Json(json!({ "cert": cert })).into_response(),
        Err(e) => err500(e),
    }
}

#[derive(Deserialize)]
pub(crate) struct ImportCertReq {
    cert: MembershipCert,
}

/// Stores this node's own cert (sent by the founder out of band); not checked against the trust list here.
pub(crate) fn ca_import_cert_internal(node: &Node, cert: &MembershipCert) -> anyhow::Result<()> {
    atomic_write(&node.membership_cert_path, &serde_json::to_vec_pretty(cert)?)?;
    set_permissions_0600(&node.membership_cert_path);
    Ok(())
}

pub(crate) async fn ca_import_cert(
    State(node): State<Node>,
    Json(req): Json<ImportCertReq>,
) -> impl IntoResponse {
    match ca_import_cert_internal(&node, &req.cert) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))).into_response(),
        Err(e) => err500(e),
    }
}

pub(crate) fn ca_trust_list_internal(node: &Node) -> Vec<String> {
    Settings::load(&node.config_path).trusted_ca_pubkeys
}

pub(crate) async fn ca_trust_list(State(node): State<Node>) -> impl IntoResponse {
    Json(json!({ "trusted_ca_pubkeys": ca_trust_list_internal(&node) })).into_response()
}

#[derive(Deserialize)]
pub(crate) struct TrustReq {
    ca_pubkey: String,
}

pub(crate) fn ca_trust_add_internal(node: &Node, ca_pubkey: &str) -> anyhow::Result<()> {
    check_ca_pubkey(ca_pubkey)?;
    let mut cfg = Settings::load(&node.config_path);
    if !cfg.trusted_ca_pubkeys.iter().any(|p| p == ca_pubkey) {
        cfg.trusted_ca_pubkeys.push(ca_pubkey.to_string());
    }
    cfg.save(&node.config_path)
}

pub(crate) async fn ca_trust_add(
    State(node): State<Node>,
    Json(req): Json<TrustReq>,
) -> impl IntoResponse {
    if let Err(e) = check_ca_pubkey(&req.ca_pubkey) {
        return bad_request(&e.to_string());
    }
    match ca_trust_add_internal(&node, &req.ca_pubkey) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))).into_response(),
        Err(e) => err500(e),
    }
}

pub(crate) fn ca_trust_remove_internal(node: &Node, ca_pubkey: &str) -> anyhow::Result<()> {
    let mut cfg = Settings::load(&node.config_path);
    cfg.trusted_ca_pubkeys.retain(|p| p != ca_pubkey);
    cfg.save(&node.config_path)
}

pub(crate) async fn ca_trust_remove(
    State(node): State<Node>,
    AxPath(ca_pubkey): AxPath<String>,
) -> impl IntoResponse {
    match ca_trust_remove_internal(&node, &ca_pubkey) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))).into_response(),
        Err(e) => err500(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iroh::SecretKey;

    #[test]
    fn issued_cert_verifies_against_trust_list() {
        let ca = SecretKey::generate();
        let payload = CertPayload {
            member_endpoint_id: "aa".repeat(32),
            issued_at: 1,
            expires_at: None,
        };
        let sig = ca.sign(&serde_json::to_vec(&payload).unwrap());
        let cert = MembershipCert {
            payload,
            signature: to_hex(&sig.to_bytes()),
            ca_pubkey: ca.public().to_string(),
        };
        assert!(cert.verify(std::slice::from_ref(&cert.ca_pubkey)));
        assert!(!cert.verify(&["untrusted".to_string()]));
    }

    #[test]
    fn tampered_payload_fails_verification() {
        let ca = SecretKey::generate();
        let payload = CertPayload {
            member_endpoint_id: "bb".repeat(32),
            issued_at: 1,
            expires_at: None,
        };
        let sig = ca.sign(&serde_json::to_vec(&payload).unwrap());
        let mut cert = MembershipCert {
            payload,
            signature: to_hex(&sig.to_bytes()),
            ca_pubkey: ca.public().to_string(),
        };
        cert.payload.member_endpoint_id = "cc".repeat(32);
        assert!(!cert.verify(&[cert.ca_pubkey.clone()]));
    }
}
