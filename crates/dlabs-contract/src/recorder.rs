use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::case::{CaseExpect, CaseRequest, ContractCase};
use crate::error::ContractError;

const SENSITIVE_HEADERS: &[&str] = &[
    "authorization",
    "cookie",
    "set-cookie",
    "x-csrf-token",
    "x-xsrf-token",
];

const SENSITIVE_KEY_SUBSTRINGS: &[&str] = &[
    "password",
    "secret",
    "token",
    "key",
    "credential",
    "private",
];

/// Redacts sensitive values from headers.
pub fn redact_headers(headers: &HashMap<String, String>) -> HashMap<String, String> {
    headers
        .iter()
        .map(|(k, v)| {
            let lower = k.to_lowercase();
            if SENSITIVE_HEADERS.contains(&lower.as_str()) {
                (k.clone(), "<redacted>".to_string())
            } else {
                (k.clone(), v.clone())
            }
        })
        .collect()
}

/// Recursively redacts sensitive fields in JSON values.
pub fn redact_json(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut redacted_map = serde_json::Map::new();
            for (k, v) in map {
                let lower = k.to_lowercase();
                let is_sensitive = SENSITIVE_KEY_SUBSTRINGS
                    .iter()
                    .any(|sub| lower.contains(sub));

                if is_sensitive {
                    redacted_map.insert(k.clone(), Value::String("<redacted>".to_string()));
                } else {
                    redacted_map.insert(k.clone(), redact_json(v));
                }
            }
            Value::Object(redacted_map)
        }
        Value::Array(arr) => {
            let redacted_arr: Vec<Value> = arr.iter().map(redact_json).collect();
            Value::Array(redacted_arr)
        }
        other => other.clone(),
    }
}

/// Parameters representing an HTTP exchange to be recorded.
#[derive(Debug, Clone)]
pub struct RecordedExchange<'a> {
    pub module: &'a str,
    pub name: &'a str,
    pub method: &'a str,
    pub path: &'a str,
    pub headers: &'a HashMap<String, String>,
    pub request_body: Option<&'a Value>,
    pub status: u16,
    pub response_body: Option<&'a Value>,
}

/// Records a proxied exchange into `tests/contract/recorded/{module}/{name}.yaml` with secrets redacted.
pub fn record_exchange(
    base_dir: &Path,
    exchange: &RecordedExchange<'_>,
) -> Result<PathBuf, ContractError> {
    let target_dir = base_dir
        .join("tests/contract/recorded")
        .join(exchange.module);
    std::fs::create_dir_all(&target_dir)?;

    let clean_headers = redact_headers(exchange.headers);
    let clean_req_body = exchange.request_body.map(redact_json);
    let clean_res_body = exchange.response_body.map(redact_json);

    let case = ContractCase {
        name: exchange.name.to_string(),
        description: Some(format!(
            "Recorded from strangler proxy for {} {}",
            exchange.method, exchange.path
        )),
        fixture: None,
        request: CaseRequest {
            method: exchange.method.to_uppercase(),
            path: exchange.path.to_string(),
            headers: clean_headers,
            body: clean_req_body,
            mcp: None,
        },
        expect: CaseExpect {
            status: exchange.status,
            headers: None,
            json: clean_res_body,
            body_contains: None,
            unordered: false,
            db: Vec::new(),
            broadcast: Vec::new(),
        },
    };

    let filename = format!("{}.yaml", sanitize_filename(exchange.name));
    let file_path = target_dir.join(filename);
    let yaml_str = serde_yaml::to_string(&case).map_err(|source| ContractError::Yaml {
        path: file_path.clone(),
        source,
    })?;

    std::fs::write(&file_path, yaml_str)?;
    Ok(file_path)
}

fn sanitize_filename(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}
