use serde_json::{Map, Value};

use crate::parse_where::JsonObject;
pub fn js_strict_eq(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Number(left), Value::Number(right)) => {
            left.as_f64().unwrap_or(f64::NAN) == right.as_f64().unwrap_or(f64::NAN)
        }
        (Value::Null, Value::Null) => true,
        (Value::Bool(left), Value::Bool(right)) => left == right,
        (Value::String(left), Value::String(right)) => left == right,
        // JavaScript strict equality compares objects and arrays by reference,
        // not structurally. Query JSON and resource JSON are distinct values in
        // the upstream implementation, so structural matches do not satisfy eq.
        (Value::Array(_), Value::Array(_)) | (Value::Object(_), Value::Object(_)) => false,
        _ => false,
    }
}

fn numeric_value(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::Bool(value) => Some(if *value { 1.0 } else { 0.0 }),
        Value::Null => Some(0.0),
        Value::String(value) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                Some(0.0)
            } else {
                trimmed
                    .parse::<f64>()
                    .ok()
                    .filter(|number| number.is_finite())
            }
        }
        _ => None,
    }
}

fn js_compare(left: &Value, right: &Value) -> Option<std::cmp::Ordering> {
    if let (Value::String(left), Value::String(right)) = (left, right) {
        return Some(left.cmp(right));
    }
    let left = numeric_value(left)?;
    let right = numeric_value(right)?;
    left.partial_cmp(&right)
}

fn js_lt(left: &Value, right: &Value) -> bool {
    js_compare(left, right).is_some_and(|ordering| ordering.is_lt())
}

fn js_lte(left: &Value, right: &Value) -> bool {
    js_compare(left, right).is_some_and(|ordering| ordering.is_le())
}

fn js_gt(left: &Value, right: &Value) -> bool {
    js_compare(left, right).is_some_and(|ordering| ordering.is_gt())
}

fn js_gte(left: &Value, right: &Value) -> bool {
    js_compare(left, right).is_some_and(|ordering| ordering.is_ge())
}

pub fn matches_where(obj: &JsonObject, where_clause: &JsonObject) -> bool {
    for (key, value) in where_clause {
        if key == "or" {
            let Some(branches) = value.as_array() else {
                return false;
            };
            if branches.is_empty() {
                return false;
            }

            let mut matched = false;
            for sub_where in branches {
                if let Some(sub_where) = sub_where.as_object() {
                    if matches_where(obj, sub_where) {
                        matched = true;
                        break;
                    }
                }
            }

            if !matched {
                return false;
            }
            continue;
        }

        let field = obj.get(key);

        if let Some(operator_object) = value.as_object() {
            let mut has_known_operator = false;
            for (operator, expected) in operator_object {
                if !crate::where_operators::is_where_operator(operator) {
                    continue;
                }
                has_known_operator = true;

                let Some(field) = field else {
                    return false;
                };
                let matches = match operator.as_str() {
                    "lt" => js_lt(field, expected),
                    "lte" => js_lte(field, expected),
                    "gt" => js_gt(field, expected),
                    "gte" => js_gte(field, expected),
                    "eq" => js_strict_eq(field, expected),
                    "ne" => !js_strict_eq(field, expected),
                    "in" => match expected.as_array() {
                        Some(candidates) => candidates
                            .iter()
                            .any(|candidate| js_strict_eq(field, candidate)),
                        None => js_strict_eq(field, expected),
                    },
                    "contains" => {
                        let Some(field) = field.as_str() else {
                            return false;
                        };
                        let needle = crate::query::js_value_to_string(expected);
                        field.to_lowercase().contains(&needle.to_lowercase())
                    }
                    "startsWith" => {
                        let Some(field) = field.as_str() else {
                            return false;
                        };
                        let needle = crate::query::js_value_to_string(expected);
                        field.to_lowercase().starts_with(&needle.to_lowercase())
                    }
                    "endsWith" => {
                        let Some(field) = field.as_str() else {
                            return false;
                        };
                        let needle = crate::query::js_value_to_string(expected);
                        field.to_lowercase().ends_with(&needle.to_lowercase())
                    }
                    _ => true,
                };
                if !matches {
                    return false;
                }
            }

            if has_known_operator {
                continue;
            }

            if let Some(field) = field {
                if let Some(field_object) = field.as_object() {
                    if !matches_where(field_object, operator_object) {
                        return false;
                    }
                }
            }

            continue;
        }

        if field.is_none() {
            return false;
        }

        return false;
    }

    true
}

#[allow(dead_code)]
fn assert_send_sync() {
    fn inner<T: Send + Sync>() {}
    inner::<Map<String, Value>>();
}
