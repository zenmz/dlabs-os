//! Data types and WebSocket message framing for PTY terminal service.

use serde::{Deserialize, Serialize};

/// Client message received over WebSocket from xterm.js frontend.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct ClientMsg {
    /// Message type: "input" or "resize".
    #[serde(rename = "type")]
    pub msg_type: String,
    /// Terminal input characters / keystrokes (for type="input").
    #[serde(default)]
    pub data: String,
    /// Terminal width in columns (for type="resize").
    #[serde(default)]
    pub cols: u16,
    /// Terminal height in rows (for type="resize").
    #[serde(default)]
    pub rows: u16,
}

/// Information about an active terminal session.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct SessionInfo {
    /// Unique session identifier.
    pub id: String,
    /// Working directory of the session.
    pub cwd: String,
    /// ISO 8601 creation timestamp.
    pub created: String,
    /// Whether the underlying PTY/shell process is still alive.
    pub alive: bool,
}

/// Query parameters for WebSocket connection to /ws.
#[derive(Debug, Clone, Deserialize)]
pub struct WsQuery {
    /// Session ID (e.g. uuid).
    pub session: String,
    /// Authentication token.
    pub token: String,
    /// Initial terminal columns.
    pub cols: Option<u16>,
    /// Initial terminal rows.
    pub rows: Option<u16>,
    /// Working directory.
    pub cwd: Option<String>,
}

/// Query parameter for authenticated sessions list / close.
#[derive(Debug, Clone, Deserialize)]
pub struct AuthQuery {
    pub token: Option<String>,
}
