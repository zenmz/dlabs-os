//! CA & membership cert — root of trust komunitas (terpisah dari identitas transport).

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

/// `ca_pubkey` dilampirkan agar verifier tahu CA mana yang dicocokkan ke trust list.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct MembershipCert {
    pub(crate) payload: CertPayload,
    /// hex signature ed25519 (64 byte) CA privkey atas `serde_json::to_vec(&payload)`.
    pub(crate) signature: String,
    pub(crate) ca_pubkey: String,
}

impl MembershipCert {
    /// Signature valid DAN `ca_pubkey` ada di trust list. Expiry tak di-enforce di sini.
    #[allow(dead_code)] // dipakai fase mesh/relay yang memverifikasi cert peer lain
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

pub(crate) async fn ca_status(State(node): State<Node>) -> impl IntoResponse {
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
    Json(json!({
        "is_founder": is_founder, "ca_pubkey": ca_pubkey,
        "has_member_cert": has_member_cert, "member_endpoint_id": member_endpoint_id,
        "trusted_ca_pubkeys": trusted_ca_pubkeys,
    }))
    .into_response()
}

#[derive(Deserialize)]
pub(crate) struct IssueReq {
    member_endpoint_id: String,
}

/// Panggilan PERTAMA di suatu mesin bikin `ca.key` (mesin itu jadi founder). Aksi
/// administratif founder (dipanggil lokal), BUKAN endpoint yang di-dial P2P.
pub(crate) async fn ca_issue(
    State(node): State<Node>,
    Json(req): Json<IssueReq>,
) -> impl IntoResponse {
    if decode_hex32(&req.member_endpoint_id).is_none() {
        return bad_request("member_endpoint_id harus 64-char hex");
    }
    let ca_key = match load_or_create_identity(&node.ca_key_path) {
        Ok(k) => k,
        Err(e) => return err500(e),
    };
    let payload = CertPayload {
        member_endpoint_id: req.member_endpoint_id,
        issued_at: now_ms(),
        expires_at: None,
    };
    let payload_bytes = match serde_json::to_vec(&payload) {
        Ok(b) => b,
        Err(e) => return err500(e),
    };
    let sig = ca_key.sign(&payload_bytes);
    let cert = MembershipCert {
        payload,
        signature: to_hex(&sig.to_bytes()),
        ca_pubkey: ca_key.public().to_string(),
    };
    Json(json!({ "cert": cert })).into_response()
}

#[derive(Deserialize)]
pub(crate) struct ImportCertReq {
    cert: MembershipCert,
}

/// Simpan cert milik SENDIRI (dikirim founder lewat kanal lain). Tak diverifikasi ke
/// trust list di sini — struct well-typed sbg jaring pengaman salah tempel.
pub(crate) async fn ca_import_cert(
    State(node): State<Node>,
    Json(req): Json<ImportCertReq>,
) -> impl IntoResponse {
    let bytes = match serde_json::to_vec_pretty(&req.cert) {
        Ok(b) => b,
        Err(e) => return err500(e),
    };
    if let Err(e) = atomic_write(&node.membership_cert_path, &bytes) {
        return err500(e);
    }
    set_permissions_0600(&node.membership_cert_path);
    (StatusCode::OK, Json(json!({ "ok": true }))).into_response()
}

pub(crate) async fn ca_trust_list(State(node): State<Node>) -> impl IntoResponse {
    let cfg = Settings::load(&node.config_path);
    Json(json!({ "trusted_ca_pubkeys": cfg.trusted_ca_pubkeys })).into_response()
}

#[derive(Deserialize)]
pub(crate) struct TrustReq {
    ca_pubkey: String,
}

pub(crate) async fn ca_trust_add(
    State(node): State<Node>,
    Json(req): Json<TrustReq>,
) -> impl IntoResponse {
    if from_hex(&req.ca_pubkey).map(|b| b.len()) != Some(32) {
        return bad_request("ca_pubkey harus 64-char hex (32 byte)");
    }
    let mut cfg = Settings::load(&node.config_path);
    if !cfg.trusted_ca_pubkeys.iter().any(|p| p == &req.ca_pubkey) {
        cfg.trusted_ca_pubkeys.push(req.ca_pubkey);
    }
    if let Err(e) = cfg.save(&node.config_path) {
        return err500(e);
    }
    (StatusCode::OK, Json(json!({ "ok": true }))).into_response()
}

pub(crate) async fn ca_trust_remove(
    State(node): State<Node>,
    AxPath(ca_pubkey): AxPath<String>,
) -> impl IntoResponse {
    let mut cfg = Settings::load(&node.config_path);
    cfg.trusted_ca_pubkeys.retain(|p| p != &ca_pubkey);
    if let Err(e) = cfg.save(&node.config_path) {
        return err500(e);
    }
    (StatusCode::OK, Json(json!({ "ok": true }))).into_response()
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
        assert!(!cert.verify(&["tak-dipercaya".to_string()]));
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
