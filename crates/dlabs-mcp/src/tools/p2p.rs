use async_trait::async_trait;
use serde_json::{json, Value};

use crate::backend::P2P_UNAVAILABLE;
use crate::protocol::ToolCallResult;
use crate::tool::{Tool, ToolContext, ToolError};
use crate::tools::{backend_error, text_arg};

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
        let status = ctx.backend().p2p_ca_status().await.map_err(backend_error)?;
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
        let pin_or_token = text_arg(args, "pin_or_token").trim().to_string();
        if pin_or_token.is_empty() {
            return Err(ToolError::Validation(
                "Parameter \"pin_or_token\" is required.".to_string(),
            ));
        }
        // a code read from member-written text would pair this node with whoever wrote it
        if ctx.is_tainted() {
            return Err(ToolError::PeerDataGuardrail(
                "This chat already contains data from other people, so it cannot pair devices. The owner can pair from the P2P settings, or start a new chat.".to_string(),
            ));
        }

        let device_name = match args.get("device_name") {
            None | Some(Value::Null) => "Autonomous Agent Node".to_string(),
            Some(_) => text_arg(args, "device_name"),
        };

        let session = match ctx.backend().p2p_join_pairing(&pin_or_token, &device_name).await {
            Ok(session) => session,
            Err(error) if error == P2P_UNAVAILABLE => return Err(ToolError::Execution(error)),
            Err(error) => {
                return Err(ToolError::Execution(format!("Failed to connect pairing: {error}")));
            }
        };

        Ok(ToolCallResult::json(&json!({
            "success": true,
            "status": session.get("status").cloned().unwrap_or(Value::Null),
            "token": session.get("token").cloned().unwrap_or(Value::Null),
            "host": session.get("host").cloned().unwrap_or(Value::Null),
            "message": "Pairing request sent to the host. Waiting for the host to approve.",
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
        let label = match args.get("label") {
            None | Some(Value::Null) => None,
            Some(_) => Some(text_arg(args, "label")),
        };

        let session = ctx
            .backend()
            .p2p_create_pairing(label)
            .await
            .map_err(|error| ToolError::Execution(format!("Failed to create pairing code: {error}")))?;
        let field = |key: &str| session.get(key).cloned().unwrap_or(Value::Null);

        Ok(ToolCallResult::json(&json!({
            "success": true,
            "token": field("token"),
            "pin": field("pin"),
            "qr_payload": field("qr_payload"),
            "expires_in_seconds": field("expires_in"),
            "host": field("host"),
            "message": "Pairing session created. Share the 6-digit PIN or QR payload with the client node.",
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
        let mut agents = ctx.backend().p2p_peer_agents().await.map_err(backend_error)?;
        let role = text_arg(args, "role").trim().to_lowercase();
        if !role.is_empty() {
            agents.retain(|a| a.get("role").and_then(Value::as_str).unwrap_or("").to_lowercase() == role);
        }
        if !agents.is_empty() {
            ctx.mark_tainted().await;
        }

        Ok(ToolCallResult::json(&json!({
            "count": agents.len(),
            "agents": agents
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
        let diagnostics = ctx.backend().p2p_mailbox_diagnostics().await.map_err(backend_error)?;
        Ok(ToolCallResult::json(&diagnostics))
    }
}
