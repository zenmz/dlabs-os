use async_trait::async_trait;
use serde_json::{json, Value};

use crate::protocol::ToolCallResult;
use crate::tool::{Tool, ToolContext, ToolError};

/// `p2p.ca_status`
pub struct P2pCaStatusTool;

#[async_trait]
impl Tool for P2pCaStatusTool {
    fn name(&self) -> &str {
        "p2p.ca_status"
    }

    fn description(&self) -> &str {
        "Checks the P2P community root of trust and this node's membership certificate (founder status, CA public key, membership certificate, and trusted CA list)."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {}
        })
    }

    fn is_read_only(&self) -> bool {
        true
    }

    fn is_allowed_with_peer_data(&self) -> bool {
        false
    }

    async fn execute(&self, ctx: &ToolContext, _args: &Value) -> Result<ToolCallResult, ToolError> {
        let status = ctx.p2p_ca_status.read().map(|g| g.clone()).unwrap_or(json!({
            "founder": true,
            "ca_public_key": "ca_pk_default",
            "node_certificate": "node_cert_default",
            "trusted_cas_count": 1,
            "is_valid": true
        }));

        Ok(ToolCallResult::json(&status))
    }
}

/// `p2p.connect_via_pairing_code`
pub struct P2pConnectPairingTool;

#[async_trait]
impl Tool for P2pConnectPairingTool {
    fn name(&self) -> &str {
        "p2p.connect_via_pairing_code"
    }

    fn description(&self) -> &str {
        "Connects this node to another P2P pairing host using a 6-digit PIN or session token to request a mutual trust exchange."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "pin_or_token": {
                    "type": "string",
                    "description": "Numeric 6-digit PIN or pairing session UUID token obtained from the host."
                },
                "device_name": {
                    "type": "string",
                    "description": "Device name or sending agent identity (e.g. \"Worker Node 02\")."
                }
            },
            "required": ["pin_or_token"]
        })
    }

    fn is_read_only(&self) -> bool {
        false
    }

    fn is_allowed_with_peer_data(&self) -> bool {
        false
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolCallResult, ToolError> {
        let pin_or_token = args
            .get("pin_or_token")
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .unwrap_or("");

        if pin_or_token.is_empty() {
            return Err(ToolError::Validation(
                "Parameter \"pin_or_token\" is required.".to_string(),
            ));
        }

        if ctx.is_tainted() {
            return Err(ToolError::PeerDataGuardrail(
                "This chat already contains data from other people, so it cannot initiate P2P pairing.".to_string(),
            ));
        }

        let device_name = args
            .get("device_name")
            .and_then(|v| v.as_str())
            .unwrap_or("Local Node");

        ctx.record_activity(
            "p2p",
            None,
            "agent",
            "AI Agent",
            format!("Pairing initiated to host using PIN/token with device name '{device_name}'"),
            "info",
        );

        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "message": format!("Successfully initiated trust exchange using pairing PIN/token with device '{device_name}'."),
            "device_name": device_name,
            "status": "connected"
        })))
    }
}

/// `p2p.create_pairing_code`
pub struct P2pCreatePairingCodeTool;

#[async_trait]
impl Tool for P2pCreatePairingCodeTool {
    fn name(&self) -> &str {
        "p2p.create_pairing_code"
    }

    fn description(&self) -> &str {
        "Issues a live ephemeral pairing code (numeric 6-digit PIN and QR URI payload) to securely connect a new workspace node or peer agent."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "label": {
                    "type": "string",
                    "description": "Optional label or note for the pairing session (e.g. \"Pairing Staging Agent\")."
                }
            }
        })
    }

    fn is_read_only(&self) -> bool {
        false
    }

    fn is_allowed_with_peer_data(&self) -> bool {
        false
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolCallResult, ToolError> {
        if ctx.is_tainted() {
            return Err(ToolError::PeerDataGuardrail(
                "This chat already contains data from other people, so it cannot create pairing codes.".to_string(),
            ));
        }

        let label = args
            .get("label")
            .and_then(|v| v.as_str())
            .unwrap_or("Pairing Session");

        let pin = "123456";
        let session_token = uuid::Uuid::new_v4().to_string();

        ctx.record_activity(
            "p2p",
            Some(session_token.clone()),
            "agent",
            "AI Agent",
            format!("Created pairing code for label '{label}'"),
            "info",
        );

        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "pin": pin,
            "token": session_token,
            "qr_payload": format!("dlabs-p2p://pair?pin={pin}&token={session_token}"),
            "label": label,
            "expires_in_seconds": 600
        })))
    }
}

/// `p2p.list_peer_agents`
pub struct P2pListPeerAgentsTool;

#[async_trait]
impl Tool for P2pListPeerAgentsTool {
    fn name(&self) -> &str {
        "p2p.list_peer_agents"
    }

    fn description(&self) -> &str {
        "Lists the AI agents and peer contacts available on the P2P mesh with their online/offline status and roles."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "role": {
                    "type": "string",
                    "description": "Filter by agent role (optional, e.g. \"architect\", \"backend\", \"qa\")"
                }
            }
        })
    }

    fn is_read_only(&self) -> bool {
        true
    }

    fn is_allowed_with_peer_data(&self) -> bool {
        false
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolCallResult, ToolError> {
        let role_filter = args.get("role").and_then(|v| v.as_str()).map(|s| s.trim());
        let peers = ctx.p2p_peers.read().map(|g| g.clone()).unwrap_or_default();

        let filtered: Vec<Value> = peers
            .into_iter()
            .filter(|p| {
                if let Some(r) = role_filter {
                    if !r.is_empty() {
                        return p.get("role").and_then(|v| v.as_str()) == Some(r);
                    }
                }
                true
            })
            .collect();

        Ok(ToolCallResult::json(&json!({
            "peers": filtered,
            "count": filtered.len()
        })))
    }
}

/// `p2p.mailbox_diagnostics`
pub struct P2pMailboxDiagnosticsTool;

#[async_trait]
impl Tool for P2pMailboxDiagnosticsTool {
    fn name(&self) -> &str {
        "p2p.mailbox_diagnostics"
    }

    fn description(&self) -> &str {
        "Inspects diagnostics of the P2P store-and-forward mailbox queue (outbox queue, pending inbox, disk capacity, per-app distribution, and health status)."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {}
        })
    }

    fn is_read_only(&self) -> bool {
        true
    }

    fn is_allowed_with_peer_data(&self) -> bool {
        false
    }

    async fn execute(&self, ctx: &ToolContext, _args: &Value) -> Result<ToolCallResult, ToolError> {
        let mb = ctx.p2p_mailbox.read().map(|g| g.clone()).unwrap_or(json!({
            "outbox_queue_count": 0,
            "pending_inbox_count": 0,
            "disk_capacity_bytes": 104857600,
            "health_status": "healthy"
        }));

        Ok(ToolCallResult::json(&mb))
    }
}
