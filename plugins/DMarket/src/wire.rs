//! Strict field readers for `fromArray()` style wire decoding: a missing or mistyped field rejects the object.

use serde_json::Value;

pub struct Fields<'a>(pub &'a Value);

impl Fields<'_> {
    fn field(&self, key: &str) -> Result<&Value, String> {
        self.0.get(key).ok_or_else(|| format!("missing field \"{key}\""))
    }

    pub fn string(&self, key: &str) -> Result<String, String> {
        self.field(key)?.as_str().map(str::to_string).ok_or_else(|| format!("field \"{key}\" must be a string"))
    }

    pub fn opt_string(&self, key: &str) -> Result<Option<String>, String> {
        match self.0.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) => Ok(Some(s.clone())),
            Some(_) => Err(format!("field \"{key}\" must be a string or null")),
        }
    }

    pub fn int(&self, key: &str) -> Result<i64, String> {
        self.field(key)?.as_i64().ok_or_else(|| format!("field \"{key}\" must be an integer"))
    }

    pub fn opt_int(&self, key: &str) -> Result<Option<i64>, String> {
        match self.0.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(v) => v.as_i64().map(Some).ok_or_else(|| format!("field \"{key}\" must be an integer or null")),
        }
    }

    pub fn strings(&self, key: &str) -> Result<Vec<String>, String> {
        self.field(key)?
            .as_array()
            .ok_or_else(|| format!("field \"{key}\" must be a list"))?
            .iter()
            .map(|v| v.as_str().map(str::to_string).ok_or_else(|| format!("field \"{key}\" must list strings")))
            .collect()
    }

    pub fn opt_strings(&self, key: &str) -> Result<Option<Vec<String>>, String> {
        match self.0.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Array(items)) => items
                .iter()
                .map(|v| v.as_str().map(str::to_string).ok_or_else(|| format!("field \"{key}\" must list strings")))
                .collect::<Result<Vec<_>, _>>()
                .map(Some),
            Some(_) => Err(format!("field \"{key}\" must be a list or null")),
        }
    }

    pub fn opt_ints(&self, key: &str) -> Result<Option<Vec<i64>>, String> {
        match self.0.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Array(items)) => items
                .iter()
                .map(|v| v.as_i64().ok_or_else(|| format!("field \"{key}\" must list integers")))
                .collect::<Result<Vec<_>, _>>()
                .map(Some),
            Some(_) => Err(format!("field \"{key}\" must be a list or null")),
        }
    }
}
