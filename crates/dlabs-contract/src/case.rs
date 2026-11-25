use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::error::ContractError;

/// A parity contract test case loaded from YAML.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractCase {
    pub name: String,
    pub description: Option<String>,
    pub fixture: Option<String>,
    pub request: CaseRequest,
    pub expect: CaseExpect,
}

/// Request parameters for the contract test.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaseRequest {
    pub method: String,
    pub path: String,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    pub body: Option<serde_json::Value>,
    pub mcp: Option<CaseMcpRequest>,
}

/// MCP call request definition.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaseMcpRequest {
    pub tool: String,
    #[serde(default)]
    pub arguments: serde_json::Value,
}

/// Expected test response and assertions.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaseExpect {
    pub status: u16,
    pub headers: Option<HashMap<String, String>>,
    pub json: Option<serde_json::Value>,
    pub body_contains: Option<Vec<String>>,
    #[serde(default)]
    pub unordered: bool,
    #[serde(default)]
    pub db: Vec<DbAssertion>,
    #[serde(default)]
    pub broadcast: Vec<BroadcastAssertion>,
}

/// SQLite database assertion query and expected rows.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DbAssertion {
    pub sql: String,
    pub rows: Vec<HashMap<String, serde_json::Value>>,
}

/// Broadcast event assertion.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BroadcastAssertion {
    pub channel: String,
    pub event: String,
    #[serde(default)]
    pub data: serde_json::Value,
}

/// Loads all YAML contract cases from a file or directory recursively.
pub fn load_cases_from_path(path: &Path) -> Result<Vec<(PathBuf, ContractCase)>, ContractError> {
    let mut cases = Vec::new();
    collect_cases(path, &mut cases)?;
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(cases)
}

fn collect_cases(path: &Path, acc: &mut Vec<(PathBuf, ContractCase)>) -> Result<(), ContractError> {
    if path.is_file() {
        if let Some(ext) = path.extension() {
            let ext_str = ext.to_string_lossy();
            if ext_str == "yaml" || ext_str == "yml" {
                let content = std::fs::read_to_string(path)?;
                let case: ContractCase =
                    serde_yaml::from_str(&content).map_err(|source| ContractError::Yaml {
                        path: path.to_path_buf(),
                        source,
                    })?;
                acc.push((path.to_path_buf(), case));
            }
        }
    } else if path.is_dir() {
        for entry in std::fs::read_dir(path)? {
            let entry = entry?;
            collect_cases(&entry.path(), acc)?;
        }
    }
    Ok(())
}
