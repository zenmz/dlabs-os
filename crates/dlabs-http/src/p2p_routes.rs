use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct ListContactsQuery {
    #[serde(default)]
    pub include_stale: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AddContactPayload {
    pub endpoint_id: String,
    #[serde(default)]
    pub trusted: bool,
    pub name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SetLocalNamePayload {
    pub local_name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SetPinPayload {
    pub pin: String,
}

#[derive(Debug, Deserialize)]
pub struct IssueCertPayload {
    pub label: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ImportCertPayload {
    pub cert_data: String,
}

#[derive(Debug, Deserialize)]
pub struct TrustAddPayload {
    pub ca_pubkey: String,
}

#[derive(Debug, Deserialize)]
pub struct CreatePairingPayload {
    pub label: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct JoinPairingPayload {
    pub pin_or_token: String,
    pub client_endpoint_id: String,
    pub client_device_name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ConfirmPairingPayload {
    pub token: String,
    #[serde(default)]
    pub confirmed: bool,
}

#[derive(Debug, Deserialize)]
pub struct CancelPairingPayload {
    pub token: String,
}

pub async fn get_info(State(state): State<AppState>) -> Response {
    let p2p = state.p2p_service();
    (
        StatusCode::OK,
        Json(json!({
            "daemon_base": p2p.daemon_base,
            "public_daemon_base": p2p.public_daemon_base,
            "self_endpoint_id": p2p.endpoint_id(),
            "status": "online"
        })),
    )
        .into_response()
}

pub async fn list_contacts(
    State(state): State<AppState>,
    Query(query): Query<ListContactsQuery>,
) -> Response {
    let p2p = state.p2p_service();
    let include_stale = query
        .include_stale
        .map(|s| s == "1" || s.eq_ignore_ascii_case("true"))
        .unwrap_or(true);

    let contacts = p2p.list_contacts(include_stale);
    (StatusCode::OK, Json(json!({ "contacts": contacts }))).into_response()
}

pub async fn add_contact(
    State(state): State<AppState>,
    Json(payload): Json<AddContactPayload>,
) -> Response {
    let p2p = state.p2p_service();
    p2p.add_contact(payload.endpoint_id, payload.trusted, payload.name);
    (StatusCode::OK, Json(json!({ "ok": true }))).into_response()
}

pub async fn remove_contact(
    State(state): State<AppState>,
    Path(endpoint_id): Path<String>,
) -> Response {
    let p2p = state.p2p_service();
    let removed = p2p.remove_contact(&endpoint_id);
    (StatusCode::OK, Json(json!({ "ok": removed }))).into_response()
}

pub async fn set_local_name(
    State(state): State<AppState>,
    Path(endpoint_id): Path<String>,
    Json(payload): Json<SetLocalNamePayload>,
) -> Response {
    let p2p = state.p2p_service();
    let updated = p2p.set_local_name(&endpoint_id, payload.local_name);
    (StatusCode::OK, Json(json!({ "ok": updated }))).into_response()
}

pub async fn get_pins(State(state): State<AppState>) -> Response {
    let p2p = state.p2p_service();
    (StatusCode::OK, Json(json!({ "pins": p2p.pins() }))).into_response()
}

pub async fn set_pin(
    State(state): State<AppState>,
    Path(endpoint_id): Path<String>,
    Json(payload): Json<SetPinPayload>,
) -> Response {
    let p2p = state.p2p_service();
    p2p.set_pin(endpoint_id, payload.pin);
    (StatusCode::OK, Json(json!({ "ok": true }))).into_response()
}

pub async fn issue_trust_qr_nonce(State(state): State<AppState>) -> Response {
    let p2p = state.p2p_service();
    (StatusCode::OK, Json(p2p.issue_trust_qr_nonce())).into_response()
}

pub async fn get_config(State(state): State<AppState>) -> Response {
    let p2p = state.p2p_service();
    (StatusCode::OK, Json(p2p.config())).into_response()
}

pub async fn update_config(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Response {
    let p2p = state.p2p_service();
    (StatusCode::OK, Json(p2p.update_config(payload))).into_response()
}

pub async fn get_delegate_config(State(state): State<AppState>) -> Response {
    let p2p = state.p2p_service();
    (StatusCode::OK, Json(p2p.delegate_config())).into_response()
}

pub async fn update_delegate_config(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Response {
    let p2p = state.p2p_service();
    (StatusCode::OK, Json(p2p.update_delegate_config(payload))).into_response()
}

pub async fn get_ca_status(State(state): State<AppState>) -> Response {
    let p2p = state.p2p_service();
    (StatusCode::OK, Json(p2p.ca_status())).into_response()
}

pub async fn ca_issue(
    State(state): State<AppState>,
    Json(payload): Json<IssueCertPayload>,
) -> Response {
    let p2p = state.p2p_service();
    let label = payload.label.as_deref().unwrap_or("Node Certificate");
    (StatusCode::OK, Json(p2p.ca_issue(label))).into_response()
}

pub async fn ca_import_cert(
    State(state): State<AppState>,
    Json(payload): Json<ImportCertPayload>,
) -> Response {
    let p2p = state.p2p_service();
    (StatusCode::OK, Json(p2p.ca_import_cert(&payload.cert_data))).into_response()
}

pub async fn get_ca_trust_list(State(state): State<AppState>) -> Response {
    let p2p = state.p2p_service();
    (
        StatusCode::OK,
        Json(json!({ "trusted_cas": p2p.ca_trust_list() })),
    )
        .into_response()
}

pub async fn ca_trust_add(
    State(state): State<AppState>,
    Json(payload): Json<TrustAddPayload>,
) -> Response {
    let p2p = state.p2p_service();
    p2p.ca_trust_add(payload.ca_pubkey);
    (StatusCode::OK, Json(json!({ "ok": true }))).into_response()
}

pub async fn ca_trust_remove(
    State(state): State<AppState>,
    Path(ca_pubkey): Path<String>,
) -> Response {
    let p2p = state.p2p_service();
    let removed = p2p.ca_trust_remove(&ca_pubkey);
    (StatusCode::OK, Json(json!({ "ok": removed }))).into_response()
}

pub async fn get_agent_profile(State(state): State<AppState>) -> Response {
    let p2p = state.p2p_service();
    (StatusCode::OK, Json(p2p.agent_profile())).into_response()
}

pub async fn update_agent_profile(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Response {
    let p2p = state.p2p_service();
    (StatusCode::OK, Json(p2p.update_agent_profile(payload))).into_response()
}

pub async fn get_peer_agents(State(state): State<AppState>) -> Response {
    let p2p = state.p2p_service();
    let contacts = p2p.list_contacts(false);
    let peer_agents: Vec<_> = contacts.into_iter().filter(|c| c.role.is_some()).collect();
    (StatusCode::OK, Json(json!({ "peer_agents": peer_agents }))).into_response()
}

pub async fn get_mailbox_diagnostics(State(state): State<AppState>) -> Response {
    let p2p = state.p2p_service();
    (StatusCode::OK, Json(p2p.mailbox_diagnostics())).into_response()
}

pub async fn mailbox_compact(State(state): State<AppState>) -> Response {
    let p2p = state.p2p_service();
    (StatusCode::OK, Json(p2p.mailbox_compact())).into_response()
}

// --- P2P Pairing Subroutes ---

pub async fn pairing_create(
    State(state): State<AppState>,
    Json(payload): Json<CreatePairingPayload>,
) -> Response {
    let pairing = state.pairing_service();
    let session = pairing.create_session(payload.label);
    (StatusCode::OK, Json(session)).into_response()
}

pub async fn pairing_show(
    State(state): State<AppState>,
    Path(token): Path<String>,
) -> Response {
    let pairing = state.pairing_service();
    match pairing.get_session(&token) {
        Some(session) => (StatusCode::OK, Json(session)).into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Session not found or expired" })),
        )
            .into_response(),
    }
}

pub async fn pairing_join(
    State(state): State<AppState>,
    Json(payload): Json<JoinPairingPayload>,
) -> Response {
    let pairing = state.pairing_service();
    match pairing.join_session(
        &payload.pin_or_token,
        payload.client_endpoint_id,
        payload.client_device_name,
    ) {
        Ok(session) => (StatusCode::OK, Json(session)).into_response(),
        Err(err) => (StatusCode::BAD_REQUEST, Json(json!({ "error": err }))).into_response(),
    }
}

pub async fn pairing_confirm(
    State(state): State<AppState>,
    Json(payload): Json<ConfirmPairingPayload>,
) -> Response {
    let pairing = state.pairing_service();
    match pairing.confirm_session(&payload.token, payload.confirmed) {
        Ok(session) => (StatusCode::OK, Json(session)).into_response(),
        Err(err) => (StatusCode::BAD_REQUEST, Json(json!({ "error": err }))).into_response(),
    }
}

pub async fn pairing_cancel(
    State(state): State<AppState>,
    Json(payload): Json<CancelPairingPayload>,
) -> Response {
    let pairing = state.pairing_service();
    match pairing.cancel_session(&payload.token) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))).into_response(),
        Err(err) => (StatusCode::NOT_FOUND, Json(json!({ "error": err }))).into_response(),
    }
}

pub async fn pairing_lan_neighbors(State(state): State<AppState>) -> Response {
    let pairing = state.pairing_service();
    (
        StatusCode::OK,
        Json(json!({ "neighbors": pairing.lan_neighbors() })),
    )
        .into_response()
}
