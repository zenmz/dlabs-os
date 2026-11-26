//! PHP (non-strict mode) argument coercion used when rebuilding signed structs from decoded JSON, so hashes match what PHP's constructors would have produced.

use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LicensingError {
    /// PHP `InvalidArgumentException` / `TypeError` raised while building a struct.
    #[error("{0}")]
    InvalidArgument(String),
    #[error(transparent)]
    Canonical(#[from] CanonicalErrorMessage),
}

/// String form of a canonical encoding failure (kept `Clone`/`Eq` for result types).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct CanonicalErrorMessage(pub String);

impl From<crate::canonical::CanonicalError> for LicensingError {
    fn from(e: crate::canonical::CanonicalError) -> Self {
        Self::Canonical(CanonicalErrorMessage(e.to_string()))
    }
}

pub(crate) fn invalid(msg: impl Into<String>) -> LicensingError {
    LicensingError::InvalidArgument(msg.into())
}

fn type_error(name: &str, expected: &str) -> LicensingError {
    invalid(format!("Argument {name} must be of type {expected}"))
}

/// PHP `is_numeric` (leading/trailing whitespace allowed since PHP 8).
fn php_numeric(s: &str) -> Option<f64> {
    let t = s.trim_matches([' ', '\t', '\n', '\r', '\x0B', '\x0C']);
    if t.is_empty() || t.ends_with('.') && t.len() == 1 {
        return None;
    }
    let body = t.strip_prefix(['+', '-']).unwrap_or(t);
    let valid = !body.is_empty()
        && body.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-'))
        && body.chars().next().is_some_and(|c| c.is_ascii_digit() || c == '.');
    if !valid {
        return None;
    }
    t.parse::<f64>().ok()
}

pub(crate) fn coerce_int(v: Option<&Value>, name: &str) -> Result<i64, LicensingError> {
    match v {
        Some(Value::Number(n)) => n
            .as_i64()
            .or_else(|| n.as_f64().filter(|f| f.is_finite() && f.abs() < 9.2e18).map(|f| f.trunc() as i64))
            .ok_or_else(|| type_error(name, "int")),
        Some(Value::Bool(b)) => Ok(i64::from(*b)),
        Some(Value::String(s)) => {
            let t = s.trim_matches([' ', '\t', '\n', '\r', '\x0B', '\x0C']);
            if let Ok(i) = t.parse::<i64>() {
                return Ok(i);
            }
            php_numeric(s)
                .filter(|f| f.is_finite() && f.abs() < 9.2e18)
                .map(|f| f.trunc() as i64)
                .ok_or_else(|| type_error(name, "int"))
        }
        _ => Err(type_error(name, "int")),
    }
}

pub(crate) fn coerce_string(v: Option<&Value>, name: &str) -> Result<String, LicensingError> {
    match v {
        Some(Value::String(s)) => Ok(s.clone()),
        Some(Value::Number(n)) => Ok(n.to_string()),
        Some(Value::Bool(true)) => Ok("1".into()),
        Some(Value::Bool(false)) => Ok(String::new()),
        _ => Err(type_error(name, "string")),
    }
}

pub(crate) fn coerce_opt_string(v: Option<&Value>, name: &str) -> Result<Option<String>, LicensingError> {
    match v {
        None | Some(Value::Null) => Ok(None),
        some => coerce_string(some, name).map(Some),
    }
}

/// An `array` parameter: JSON arrays and objects are PHP arrays; anything else is a TypeError.
pub(crate) fn coerce_array<'a>(v: Option<&'a Value>, name: &str) -> Result<&'a Value, LicensingError> {
    match v {
        Some(value @ (Value::Array(_) | Value::Object(_))) => Ok(value),
        _ => Err(type_error(name, "array")),
    }
}

/// `array_values()` of a PHP array.
pub(crate) fn array_values(v: &Value) -> Vec<Value> {
    match v {
        Value::Array(items) => items.clone(),
        Value::Object(map) => map.values().cloned().collect(),
        _ => Vec::new(),
    }
}

/// A string list (`string[]` docblock); non-string members are rejected (fail-closed).
pub(crate) fn string_list(v: &Value, name: &str) -> Result<Vec<String>, LicensingError> {
    array_values(v)
        .into_iter()
        .map(|item| match item {
            Value::String(s) => Ok(s),
            _ => Err(invalid(format!("{name} must contain only strings."))),
        })
        .collect()
}

/// PHP `$array['key'] ?? null` on a PHP-array-shaped value (objects and lists).
pub(crate) fn get<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Object(map) => map.get(key).filter(|x| !x.is_null()),
        Value::Array(items) => key.parse::<usize>().ok().and_then(|i| items.get(i)).filter(|x| !x.is_null()),
        _ => None,
    }
}

/// Like [`get`] but keeps an explicit `null` (for `$data['key']` passed straight to a nullable parameter).
pub(crate) fn get_raw<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Object(map) => map.get(key),
        _ => get(v, key),
    }
}
