//! PTY terminal service crate for dlabs (replacement for Go termd).

pub mod config;
pub mod server;
pub mod session;
pub mod types;

pub use config::{load_or_create_token, random_token, PtyConfig};
pub use server::{resolve_binary_in_path, resolve_tmux, start_pty_server, PtyHandle, SessionManager};
pub use session::{sanitize_tmux, Session};
pub use types::{AuthQuery, ClientMsg, SessionInfo, WsQuery};
