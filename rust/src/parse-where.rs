use serde_json::{Map, Number, Value};

use crate::query::parse_query;
use crate::where_operators::is_where_operator;

pub type JsonObject = Map<String, Value>;

fn split_key(key: &str) -> (String, Option<String>) {
    if let Some(colon_index) = key.rfind(':') {
        let path = &key[..colon_index];
        let op = &key[colon_index + 1..];
        if op.is_empty() {
            return (key.to_string(), Some("eq".to_string()));
        }
        if is_where_operator(op) {
            return (path.to_string(), Some(op.to_string()));
        }
        return (path.to_string(), None);
    }

    // Compatibility with v0.17 operator style (for example views_gte).
    // This mirrors the greedy /^(.*)_([a-z]+)$/ expression used upstream.
    if let Some(underscore_index) = key.rfind('_') {
        let path = &key[..underscore_index];
        let op = &key[underscore_index + 1..];
        if !path.is_empty()
            && !op.is_empty()
            && op.chars().all(|ch| ch.is_ascii_lowercase())
            && is_where_operator(op)
        {
            return (path.to_string(), Some(op.to_string()));
        }
    }

    (key.to_string(), Some("eq".to_string()))
}

fn coerce_number(value: &str) -> Option<Number> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }

    // JavaScript's Number() accepts surrounding whitespace and exponent input.
    let parsed = trimmed.parse::<f64>().ok()?;
    if !parsed.is_finite() {
        return None;
    }
    if parsed.fract() == 0.0 && parsed >= i64::MIN as f64 && parsed <= i64::MAX as f64 {
        return Some(Number::from(parsed as i64));
    }
    Number::from_f64(parsed)
}

pub fn coerce_value(value: &str) -> Value {
    match value {
        "true" => return Value::Bool(true),
        "false" => return Value::Bool(false),
        "null" => return Value::Null,
        _ => {}
    }

    if value.trim().is_empty() {
        return Value::String(value.to_string());
    }

    if let Some(number) = coerce_number(value) {
        return Value::Number(number);
    }

    Value::String(value.to_string())
}

pub fn set_property(root: &mut JsonObject, path: &str, value: Value) {
    let parts: Vec<&str> = path.split('.').filter(|part| !part.is_empty()).collect();
    if parts.is_empty() {
        return;
    }

    let mut current = root;
    for part in &parts[..parts.len() - 1] {
        let entry = current
            .entry((*part).to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        if !entry.is_object() {
            *entry = Value::Object(Map::new());
        }
        current = entry.as_object_mut().expect("object was just inserted");
    }

    current.insert(parts[parts.len() - 1].to_string(), value);
}

fn set_path_op(root: &mut JsonObject, path: &str, op: &str, value: &str) {
    let full_path = format!("{}.{}", path, op);
    if op == "in" {
        let values = value
            .split(',')
            .map(|part| coerce_value(part.trim()))
            .collect::<Vec<_>>();
        set_property(root, &full_path, Value::Array(values));
        return;
    }

    set_property(root, &full_path, coerce_value(value));
}

pub fn parse_where(query: &str) -> JsonObject {
    let mut out = Map::new();
    for (raw_key, raw_value) in parse_query(query) {
        let (path, op) = split_key(&raw_key);
        if let Some(op) = op {
            set_path_op(&mut out, &path, &op, &raw_value);
        }
    }
    out
}
