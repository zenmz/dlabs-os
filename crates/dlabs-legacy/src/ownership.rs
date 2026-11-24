//! Ownership table parser and route resolution for the strangler proxy.

use crate::error::LegacyError;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Migration state of an application module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModuleState {
    /// Always forward request to the legacy backend.
    Legacy,
    /// Forward to legacy backend, and replay safe GET requests to Rust in background for diffing.
    Shadow,
    /// Handled entirely by the native Rust core.
    Rust,
}

impl std::fmt::Display for ModuleState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Legacy => write!(f, "legacy"),
            Self::Shadow => write!(f, "shadow"),
            Self::Rust => write!(f, "rust"),
        }
    }
}

/// Definition of a single module inside ownership.toml.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleDefinition {
    /// List of route patterns owned by this module.
    pub routes: Vec<String>,
    /// Active migration state.
    pub state: ModuleState,
}

/// Compiled route rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteRule {
    /// Optional HTTP method (None matches any method).
    pub method: Option<String>,
    /// Path matching pattern.
    pub pattern: String,
}

impl RouteRule {
    /// Parses a route rule string such as "GET /", "* /api/lock/**", or "/api/window-layout".
    pub fn parse(raw: &str) -> Result<Self, LegacyError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(LegacyError::OwnershipParse(
                "Empty route pattern".to_string(),
            ));
        }

        let (method_opt, path_part) = if let Some((m, p)) = trimmed.split_once(' ') {
            let m_clean = m.trim();
            if m_clean == "*" || m_clean.is_empty() {
                (None, p.trim())
            } else {
                (Some(m_clean.to_ascii_uppercase()), p.trim())
            }
        } else {
            (None, trimmed)
        };

        let pattern = if path_part.starts_with('/') {
            path_part.to_string()
        } else {
            format!("/{path_part}")
        };

        Ok(Self {
            method: method_opt,
            pattern,
        })
    }

    /// Checks if this rule matches a given HTTP method and requested URL path.
    pub fn matches(&self, method: &str, path: &str) -> bool {
        if let Some(expected_method) = &self.method
            && !expected_method.eq_ignore_ascii_case(method)
        {
            return false;
        }

        let clean_path = path.split('?').next().unwrap_or(path);
        let req_path = if clean_path.starts_with('/') {
            clean_path
        } else {
            "/"
        };

        if self.pattern == "/**" {
            return true;
        }

        if let Some(prefix) = self.pattern.strip_suffix("/**") {
            let p = prefix.trim_end_matches('/');
            return req_path == p || req_path.starts_with(&format!("{p}/"));
        }

        if let Some(prefix) = self.pattern.strip_suffix("/*") {
            let p = prefix.trim_end_matches('/');
            if let Some(remainder) = req_path.strip_prefix(&format!("{p}/")) {
                return !remainder.contains('/') && !remainder.is_empty();
            }
            return false;
        }

        let norm_pat = self.pattern.trim_end_matches('/');
        let norm_path = req_path.trim_end_matches('/');
        norm_pat == norm_path
    }
}

/// Result of resolving a request against the ownership map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleResolution {
    /// Name of matching module, if any.
    pub module_name: Option<String>,
    /// Effective module state (accounting for force_legacy overrides).
    pub state: ModuleState,
}

/// Definition of a mailbox routing rule inside ownership.toml.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MailboxRule {
    /// Simple state string, e.g. `dchat = "legacy"`
    State(ModuleState),
    /// Detailed table, e.g. `[mailbox.dchat] state = "legacy"`
    Detailed { state: ModuleState },
}

impl MailboxRule {
    pub fn state(&self) -> ModuleState {
        match self {
            Self::State(s) => *s,
            Self::Detailed { state } => *state,
        }
    }
}

#[derive(Debug, Deserialize)]
struct TomlOwnership {
    #[serde(default)]
    module: BTreeMap<String, ModuleDefinition>,
    #[serde(default)]
    mailbox: BTreeMap<String, MailboxRule>,
}

/// Compiled route ownership map.
#[derive(Debug, Clone, Default)]
pub struct OwnershipMap {
    modules: BTreeMap<String, (ModuleDefinition, Vec<RouteRule>)>,
    mailbox: BTreeMap<String, MailboxRule>,
}

impl OwnershipMap {
    /// Loads ownership configuration from a file.
    pub fn from_file(path: &Path) -> Result<Self, LegacyError> {
        let content = std::fs::read_to_string(path)?;
        Self::from_toml_str(&content)
    }

    /// Loads ownership configuration from a TOML string.
    pub fn from_toml_str(content: &str) -> Result<Self, LegacyError> {
        let parsed: TomlOwnership =
            toml::from_str(content).map_err(|e| LegacyError::OwnershipParse(e.to_string()))?;

        let mut modules = BTreeMap::new();
        for (name, def) in parsed.module {
            let mut rules = Vec::with_capacity(def.routes.len());
            for r_str in &def.routes {
                rules.push(RouteRule::parse(r_str)?);
            }
            modules.insert(name, (def, rules));
        }

        Ok(Self {
            modules,
            mailbox: parsed.mailbox,
        })
    }

    /// Returns the default embedded ownership map built into the binary.
    pub fn default_embedded() -> Self {
        const DEFAULT_TOML: &str = include_str!("../ownership.toml");
        match Self::from_toml_str(DEFAULT_TOML) {
            Ok(map) => map,
            Err(e) => panic!("Embedded ownership.toml is invalid: {e}"),
        }
    }

    /// Resolves an incoming request to its effective module state.
    pub fn resolve(&self, method: &str, path: &str, force_legacy: &[String]) -> ModuleResolution {
        for (name, (def, rules)) in &self.modules {
            for rule in rules {
                if rule.matches(method, path) {
                    let state = if force_legacy.iter().any(|forced| forced == name) {
                        ModuleState::Legacy
                    } else {
                        def.state
                    };

                    return ModuleResolution {
                        module_name: Some(name.clone()),
                        state,
                    };
                }
            }
        }

        ModuleResolution {
            module_name: None,
            state: ModuleState::Legacy,
        }
    }

    /// Resolves an incoming mailbox message (app + msg_type) to its target migration state.
    pub fn resolve_mailbox(
        &self,
        app: &str,
        msg_type: &str,
        force_legacy: &[String],
    ) -> ModuleState {
        let specific_kind = format!("{app}:{msg_type}");
        if force_legacy
            .iter()
            .any(|forced| forced == app || forced == &specific_kind)
        {
            return ModuleState::Legacy;
        }

        let specific_rule = if !msg_type.is_empty() {
            self.mailbox.get(&specific_kind)
        } else {
            None
        };
        if let Some(rule) = specific_rule {
            return rule.state();
        }

        if let Some(rule) = self.mailbox.get(app) {
            return rule.state();
        }

        ModuleState::Legacy
    }

    /// Returns all registered mailbox rules.
    pub fn mailbox_rules(&self) -> &BTreeMap<String, MailboxRule> {
        &self.mailbox
    }

    /// Sets or overrides a mailbox rule (useful for testing or dynamic configuration).
    pub fn with_mailbox_rule(mut self, kind: impl Into<String>, state: ModuleState) -> Self {
        self.mailbox.insert(kind.into(), MailboxRule::State(state));
        self
    }

    /// Returns all registered module definitions.
    pub fn modules(&self) -> &BTreeMap<String, (ModuleDefinition, Vec<RouteRule>)> {
        &self.modules
    }
}
