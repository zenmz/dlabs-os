use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

static ISO8601_REGEX: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"^\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:Z|[+-]\d{2}:?\d{2})?$").ok()
});

fn is_valid_uuid(s: &str) -> bool {
    if s.len() != 36 {
        return false;
    }
    let b = s.as_bytes();
    if b[8] != b'-' || b[13] != b'-' || b[18] != b'-' || b[23] != b'-' {
        return false;
    }
    s.chars().enumerate().all(|(i, c)| {
        if i == 8 || i == 13 || i == 18 || i == 23 {
            c == '-'
        } else {
            c.is_ascii_hexdigit()
        }
    })
}

/// Matches an expected JSON structure against an actual JSON value.
///
/// Supported placeholder matchers in expected strings:
/// - `<int>`: matches integer values (or integer string)
/// - `<string>`: matches any string
/// - `<uuid>`: matches UUID format
/// - `<iso8601>`: matches ISO 8601 timestamps
/// - `<any>`: matches any present value
/// - `<absent>`: asserts the field must not be present in an object
pub fn match_json(expected: &Value, actual: &Value, unordered: bool) -> Result<(), String> {
    match expected {
        Value::String(s) => match_string_matcher(s, actual),
        Value::Object(expected_map) => {
            let actual_map = actual.as_object().ok_or_else(|| {
                format!(
                    "Expected JSON object, found {}",
                    describe_value_type(actual)
                )
            })?;

            for (key, exp_val) in expected_map {
                if let Value::String(s) = exp_val
                    && s == "<absent>"
                {
                    if actual_map.contains_key(key) && !actual_map[key].is_null() {
                        return Err(format!(
                            "Key '{key}' expected to be <absent>, but was present with value: {}",
                            actual_map[key]
                        ));
                    }
                    continue;
                }

                let act_val = actual_map.get(key).ok_or_else(|| {
                    format!("Missing expected key '{key}' in response object: {actual}")
                })?;

                match_json(exp_val, act_val, unordered)
                    .map_err(|e| format!("Field '{key}': {e}"))?;
            }
            Ok(())
        }
        Value::Array(expected_arr) => {
            let actual_arr = actual.as_array().ok_or_else(|| {
                format!("Expected JSON array, found {}", describe_value_type(actual))
            })?;

            if expected_arr.len() != actual_arr.len() {
                return Err(format!(
                    "Array length mismatch: expected {}, got {}",
                    expected_arr.len(),
                    actual_arr.len()
                ));
            }

            if unordered {
                let mut matched = vec![false; actual_arr.len()];
                for (i, exp_item) in expected_arr.iter().enumerate() {
                    let mut found = false;
                    for (j, act_item) in actual_arr.iter().enumerate() {
                        if !matched[j] && match_json(exp_item, act_item, true).is_ok() {
                            matched[j] = true;
                            found = true;
                            break;
                        }
                    }
                    if !found {
                        return Err(format!(
                            "No matching element found in actual array for expected item [{i}]: {exp_item}"
                        ));
                    }
                }
                Ok(())
            } else {
                for (i, (exp_item, act_item)) in
                    expected_arr.iter().zip(actual_arr.iter()).enumerate()
                {
                    match_json(exp_item, act_item, false)
                        .map_err(|e| format!("Index [{i}]: {e}"))?;
                }
                Ok(())
            }
        }
        Value::Number(n) => {
            if actual != expected {
                Err(format!("Expected number {n}, got {actual}"))
            } else {
                Ok(())
            }
        }
        Value::Bool(b) => {
            if actual != expected {
                Err(format!("Expected boolean {b}, got {actual}"))
            } else {
                Ok(())
            }
        }
        Value::Null => {
            if !actual.is_null() {
                Err(format!("Expected null, got {actual}"))
            } else {
                Ok(())
            }
        }
    }
}

fn match_string_matcher(expected_str: &str, actual: &Value) -> Result<(), String> {
    match expected_str {
        "<any>" => Ok(()),
        "<int>" => {
            if actual.is_i64() || actual.is_u64() {
                Ok(())
            } else if let Some(s) = actual.as_str() {
                if s.parse::<i64>().is_ok() {
                    Ok(())
                } else {
                    Err(format!("Expected integer string for <int>, got '{s}'"))
                }
            } else {
                Err(format!(
                    "Expected <int>, got {} ({actual})",
                    describe_value_type(actual)
                ))
            }
        }
        "<string>" => {
            if actual.is_string() {
                Ok(())
            } else {
                Err(format!(
                    "Expected <string>, got {} ({actual})",
                    describe_value_type(actual)
                ))
            }
        }
        "<uuid>" => {
            if let Some(s) = actual.as_str() {
                if is_valid_uuid(s) {
                    Ok(())
                } else {
                    Err(format!("Value '{s}' does not match UUID format"))
                }
            } else {
                Err(format!(
                    "Expected string for <uuid>, got {}",
                    describe_value_type(actual)
                ))
            }
        }
        "<iso8601>" => {
            if let Some(s) = actual.as_str() {
                let is_match = ISO8601_REGEX
                    .as_ref()
                    .map(|re| re.is_match(s))
                    .unwrap_or(false);
                if is_match {
                    Ok(())
                } else {
                    Err(format!("Value '{s}' does not match ISO8601 format"))
                }
            } else {
                Err(format!(
                    "Expected string for <iso8601>, got {}",
                    describe_value_type(actual)
                ))
            }
        }
        literal => {
            if let Some(s) = actual.as_str() {
                if s == literal {
                    Ok(())
                } else {
                    Err(format!("Expected string \"{literal}\", got \"{s}\""))
                }
            } else {
                Err(format!(
                    "Expected string \"{literal}\", got {} ({actual})",
                    describe_value_type(actual)
                ))
            }
        }
    }
}

fn describe_value_type(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_matchers_basic() {
        assert!(match_json(&json!("<int>"), &json!(42), false).is_ok());
        assert!(match_json(&json!("<int>"), &json!("42"), false).is_ok());
        assert!(match_json(&json!("<int>"), &json!("abc"), false).is_err());
        assert!(match_json(&json!("<string>"), &json!("hello"), false).is_ok());
        assert!(match_json(&json!("<string>"), &json!(123), false).is_err());
        assert!(match_json(&json!("<any>"), &json!({ "foo": 1 }), false).is_ok());
        assert!(
            match_json(
                &json!("<uuid>"),
                &json!("c8b09f42-45a7-47b7-83eb-69e6b4fae758"),
                false
            )
            .is_ok()
        );
        assert!(match_json(&json!("<uuid>"), &json!("invalid-uuid"), false).is_err());
        assert!(match_json(&json!("<iso8601>"), &json!("2026-11-24T05:24:00Z"), false).is_ok());
        assert!(match_json(&json!("<iso8601>"), &json!("2026-11-24 05:24:00"), false).is_ok());
        assert!(match_json(&json!("<iso8601>"), &json!("not-a-date"), false).is_err());
    }

    #[test]
    fn test_matchers_object() {
        let expected = json!({
            "id": "<int>",
            "name": "DLabs",
            "missing": "<absent>"
        });
        let actual = json!({
            "id": 10,
            "name": "DLabs",
            "extra": true
        });
        assert!(match_json(&expected, &actual, false).is_ok());

        let invalid = json!({
            "id": "not_an_int",
            "name": "DLabs"
        });
        assert!(match_json(&expected, &invalid, false).is_err());

        let has_absent = json!({
            "id": 1,
            "name": "DLabs",
            "missing": "present"
        });
        assert!(match_json(&expected, &has_absent, false).is_err());
    }

    #[test]
    fn test_matchers_array_ordered_and_unordered() {
        let expected = json!(["<string>", "<int>"]);
        let actual_ordered = json!(["test", 123]);
        let actual_swapped = json!([123, "test"]);

        assert!(match_json(&expected, &actual_ordered, false).is_ok());
        assert!(match_json(&expected, &actual_swapped, false).is_err());
        assert!(match_json(&expected, &actual_swapped, true).is_ok());
    }
}
