//! Agent CLI providers (Antigravity `agy`, Codex) behind one interface; Claude stays in `driver::claude_cli`.

pub mod acp;
pub mod agy;
pub mod binaries;
pub mod codex;
pub mod policy;
pub mod pool;
pub mod service;

use crate::types::{ModelInfo, TokenUsage};
use async_trait::async_trait;
use futures_util::future::BoxFuture;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

pub use agy::AgyDriver;
pub use codex::CodexDriver;
pub use pool::{PoolEntry, ProviderConflict, SessionPool};
pub use service::{Providers, TurnRequest, peer_guard};

pub const PROVIDERS: [&str; 3] = ["claude", "agy", "codex"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Cap {
    Resume,
    CallerSessionId,
    Interrupt,
    SystemPrompt,
    WriteGuard,
    ToolAllowlist,
    ScopedMcpOnly,
    NoUserContext,
    NoNetworkTools,
    BudgetCap,
    CostReporting,
    LocalTools,
}

impl Cap {
    pub const ALL: [Cap; 12] = [
        Cap::Resume,
        Cap::CallerSessionId,
        Cap::Interrupt,
        Cap::SystemPrompt,
        Cap::WriteGuard,
        Cap::ToolAllowlist,
        Cap::ScopedMcpOnly,
        Cap::NoUserContext,
        Cap::NoNetworkTools,
        Cap::BudgetCap,
        Cap::CostReporting,
        Cap::LocalTools,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Cap::Resume => "resume",
            Cap::CallerSessionId => "caller_session_id",
            Cap::Interrupt => "interrupt",
            Cap::SystemPrompt => "system_prompt",
            Cap::WriteGuard => "write_guard",
            Cap::ToolAllowlist => "tool_allowlist",
            Cap::ScopedMcpOnly => "scoped_mcp_only",
            Cap::NoUserContext => "no_user_context",
            Cap::NoNetworkTools => "no_network_tools",
            Cap::BudgetCap => "budget_cap",
            Cap::CostReporting => "cost_reporting",
            Cap::LocalTools => "local_tools",
        }
    }
}

/// Answering a peer with the owner's AI needs all of these, or the contact could reach the owner's data or money.
pub const ISOLATED_REQUIRED: [Cap; 7] = [
    Cap::SystemPrompt,
    Cap::ToolAllowlist,
    Cap::ScopedMcpOnly,
    Cap::NoUserContext,
    Cap::NoNetworkTools,
    Cap::BudgetCap,
    Cap::CostReporting,
];

/// Sorted capability names, as `/healthz` reports them.
pub fn cap_names(caps: &BTreeSet<Cap>) -> Vec<&'static str> {
    let mut names: Vec<&'static str> = caps.iter().map(|c| c.as_str()).collect();
    names.sort_unstable();
    names
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct McpHttp {
    pub url: String,
    pub headers: BTreeMap<String, String>,
}

impl McpHttp {
    pub fn new(url: impl Into<String>) -> Self {
        Self { url: url.into(), headers: BTreeMap::new() }
    }

    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.insert(name.into(), value.into());
        self
    }
}

/// Asked before every file change or command the provider asks permission for; `false` blocks it (peer-data taint).
pub type WriteGuard = Arc<dyn Fn() -> BoxFuture<'static, bool> + Send + Sync>;

#[derive(Clone, Default)]
pub struct SessionSpec {
    pub session_key: String,
    pub cwd: PathBuf,
    pub resume_handle: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub system_prompt: Option<String>,
    /// Neutral tool names (Claude's): Read, Write, Edit, Bash, Glob, Grep, WebFetch, WebSearch; None = provider default set.
    pub tools: Option<Vec<String>>,
    pub mcp_servers: BTreeMap<String, McpHttp>,
    pub isolated: bool,
    pub write_guard: Option<WriteGuard>,
    pub env: BTreeMap<String, String>,
}

impl std::fmt::Debug for SessionSpec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionSpec")
            .field("session_key", &self.session_key)
            .field("cwd", &self.cwd)
            .field("resume_handle", &self.resume_handle)
            .field("model", &self.model)
            .field("tools", &self.tools)
            .field("isolated", &self.isolated)
            .field("write_guard", &self.write_guard.is_some())
            .finish_non_exhaustive()
    }
}

impl SessionSpec {
    pub fn new(session_key: impl Into<String>, cwd: impl Into<PathBuf>) -> Self {
        Self { session_key: session_key.into(), cwd: cwd.into(), ..Default::default() }
    }

    pub fn mcp_names(&self) -> Vec<&str> {
        self.mcp_servers.keys().map(String::as_str).collect()
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProviderTurn {
    pub reply: String,
    pub resume_handle: Option<String>,
    pub usage: TokenUsage,
    pub cost_usd: f64,
    pub cost_known: bool,
}

/// Machine-readable failure class, sent to the core as `code`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnCode {
    Auth,
    CapabilityMissing,
    IsolationUnsupported,
    ProviderUnavailable,
    ProviderConflict,
    Timeout,
    Cancelled,
    Cli,
    Budget,
}

impl TurnCode {
    pub fn as_str(self) -> &'static str {
        match self {
            TurnCode::Auth => "auth",
            TurnCode::CapabilityMissing => "capability_missing",
            TurnCode::IsolationUnsupported => "isolation_unsupported",
            TurnCode::ProviderUnavailable => "provider_unavailable",
            TurnCode::ProviderConflict => "provider_conflict",
            TurnCode::Timeout => "timeout",
            TurnCode::Cancelled => "cancelled",
            TurnCode::Cli => "cli",
            TurnCode::Budget => "budget",
        }
    }

    /// HTTP status aichatd answers with.
    pub fn status(self) -> u16 {
        match self {
            TurnCode::Auth | TurnCode::ProviderUnavailable => 503,
            TurnCode::Timeout => 504,
            TurnCode::Cancelled | TurnCode::ProviderConflict => 409,
            TurnCode::CapabilityMissing | TurnCode::IsolationUnsupported => 422,
            TurnCode::Cli | TurnCode::Budget => 500,
        }
    }
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[error("{message}")]
pub struct TurnError {
    pub message: String,
    pub code: TurnCode,
    pub cost_usd: f64,
}

impl TurnError {
    pub fn new(code: TurnCode, message: impl Into<String>) -> Self {
        Self { message: message.into(), code, cost_usd: 0.0 }
    }
}

#[async_trait]
pub trait ProviderSession: Send + Sync {
    fn resume_handle(&self) -> Option<String>;

    async fn run_turn(&self, text: &str) -> Result<ProviderTurn, TurnError>;

    async fn interrupt(&self);

    async fn close(&self);
}

#[async_trait]
pub trait ProviderDriver: Send + Sync {
    fn name(&self) -> &'static str;

    fn experimental(&self) -> bool;

    fn binary(&self) -> Option<PathBuf>;

    fn capabilities(&self) -> BTreeSet<Cap>;

    /// Why the provider cannot run a turn right now; `None` when it can.
    fn unavailable_reason(&self) -> Option<String> {
        self.binary()
            .is_none()
            .then(|| format!("The {} CLI was not found on this machine.", self.name()))
    }

    async fn models(&self) -> Vec<ModelInfo>;

    async fn open(&self, spec: SessionSpec) -> Result<Arc<dyn ProviderSession>, TurnError>;
}

/// Capabilities `spec` needs that `driver` lacks.
pub fn missing(driver: &dyn ProviderDriver, spec: &SessionSpec) -> BTreeSet<Cap> {
    let mut need = BTreeSet::new();
    if spec.isolated {
        need.extend(ISOLATED_REQUIRED);
    }
    if spec.write_guard.is_some() {
        need.insert(Cap::WriteGuard);
    }
    let have = driver.capabilities();
    need.retain(|c| !have.contains(c));
    need
}

pub fn require(driver: &dyn ProviderDriver, spec: &SessionSpec) -> Result<(), TurnError> {
    let lacking = missing(driver, spec);
    if lacking.is_empty() {
        return Ok(());
    }
    let code = if spec.isolated { TurnCode::IsolationUnsupported } else { TurnCode::CapabilityMissing };
    Err(TurnError::new(code, format!("{} cannot run this session; it lacks: {}.", driver.name(), cap_names(&lacking).join(", "))))
}

pub fn isolated_ok(driver: &dyn ProviderDriver) -> bool {
    let have = driver.capabilities();
    ISOLATED_REQUIRED.iter().all(|c| have.contains(c))
}

/// Non-Claude drivers by provider name; Claude is served by `driver::claude_cli`.
pub fn registry() -> HashMap<&'static str, Arc<dyn ProviderDriver>> {
    let mut map: HashMap<&'static str, Arc<dyn ProviderDriver>> = HashMap::new();
    map.insert("agy", Arc::new(AgyDriver::new()));
    map.insert("codex", Arc::new(CodexDriver::new()));
    map
}
