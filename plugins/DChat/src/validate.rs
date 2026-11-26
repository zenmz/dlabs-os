//! Laravel-compatible validation errors (`422 {message, errors}`) for the rules DChat uses.

use dlabs_plugin_sdk::prelude::Response;
use serde_json::{Map, Value, json};

#[derive(Default)]
pub struct Errors {
    fields: Vec<(String, Vec<String>)>,
}

impl Errors {
    pub fn add(&mut self, field: &str, message: String) {
        match self.fields.iter_mut().find(|(f, _)| f == field) {
            Some((_, list)) => list.push(message),
            None => self.fields.push((field.to_string(), vec![message])),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }

    pub fn into_response(self) -> Response {
        let total: usize = self.fields.iter().map(|(_, l)| l.len()).sum();
        let first = self.fields[0].1[0].clone();
        let message = match total - 1 {
            0 => first,
            1 => format!("{first} (and 1 more error)"),
            n => format!("{first} (and {n} more errors)"),
        };
        let mut errors = Map::new();
        for (field, list) in self.fields {
            errors.insert(field, json!(list));
        }
        Response::status_json(422, &json!({ "message": message, "errors": errors }))
    }
}

/// Laravel's `:attribute`: underscores become spaces; nested keys keep their dots.
pub fn attr(field: &str) -> String {
    field.replace('_', " ")
}

pub fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Laravel middleware trims strings and turns "" into null before validation.
pub fn normalize(v: Value) -> Value {
    match v {
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() { Value::Null } else { Value::String(t.to_string()) }
        }
        Value::Array(a) => Value::Array(a.into_iter().map(normalize).collect()),
        Value::Object(o) => Value::Object(o.into_iter().map(|(k, v)| (k, normalize(v))).collect()),
        other => other,
    }
}

/// Body as a JSON object (Laravel treats an unparsable body as empty input).
pub fn input(body: &[u8]) -> Map<String, Value> {
    match serde_json::from_slice::<Value>(body).map(normalize) {
        Ok(Value::Object(o)) => o,
        _ => Map::new(),
    }
}

pub fn required(e: &mut Errors, data: &Map<String, Value>, field: &str) -> bool {
    match data.get(field) {
        None | Some(Value::Null) => {
            e.add(field, format!("The {} field is required.", attr(field)));
            false
        }
        Some(Value::Array(a)) if a.is_empty() => {
            e.add(field, format!("The {} field is required.", attr(field)));
            false
        }
        _ => true,
    }
}

pub fn present(e: &mut Errors, data: &Map<String, Value>, field: &str) -> bool {
    if data.contains_key(field) {
        true
    } else {
        e.add(field, format!("The {} field must be present.", attr(field)));
        false
    }
}

/// `string` rule; returns the string when valid.
pub fn string<'a>(e: &mut Errors, field: &str, v: &'a Value) -> Option<&'a str> {
    match v {
        Value::String(s) => Some(s.as_str()),
        _ => {
            e.add(field, format!("The {} field must be a string.", attr(field)));
            None
        }
    }
}

pub fn max_chars(e: &mut Errors, field: &str, s: &str, max: usize) {
    if s.chars().count() > max {
        e.add(field, format!("The {} field must not be greater than {max} characters.", attr(field)));
    }
}

pub fn size_chars(e: &mut Errors, field: &str, s: &str, size: usize) {
    if s.chars().count() != size {
        e.add(field, format!("The {} field must be {size} characters.", attr(field)));
    }
}

pub fn regex_fail(e: &mut Errors, field: &str) {
    e.add(field, format!("The {} field format is invalid.", attr(field)));
}

/// `integer` + `min:0`; returns the value when valid.
pub fn integer_min(e: &mut Errors, field: &str, v: &Value, min: i64) -> Option<i64> {
    let n = match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as i64)),
        Value::String(s) => s.parse::<i64>().ok(),
        _ => None,
    };
    match n {
        None => {
            e.add(field, format!("The {} field must be an integer.", attr(field)));
            None
        }
        Some(n) if n < min => {
            e.add(field, format!("The {} field must be at least {min}.", attr(field)));
            None
        }
        Some(n) => Some(n),
    }
}

pub fn array<'a>(e: &mut Errors, field: &str, v: &'a Value, max: usize) -> Option<&'a Vec<Value>> {
    match v {
        Value::Array(a) => {
            if a.len() > max {
                e.add(field, format!("The {} field must not have more than {max} items.", attr(field)));
            }
            Some(a)
        }
        // A JSON object is a PHP array too; DChat only accepts lists, so treat as invalid for item access.
        Value::Object(_) => None,
        _ => {
            e.add(field, format!("The {} field must be an array.", attr(field)));
            None
        }
    }
}
