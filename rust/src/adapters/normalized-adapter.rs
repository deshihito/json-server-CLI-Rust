use serde_json::Value;

use crate::random_id::random_id;
use crate::service::{Data, IdMode};

pub const DEFAULT_SCHEMA_PATH: &str = "./node_modules/json-server/schema.json";

/// Normalize data after it is read from disk. In v1 mode this removes the
/// schema property, stringifies numeric ids and generates string ids where
/// they are absent. In v0 compatibility mode numeric ids are intentionally
/// preserved and existing documents are otherwise left untouched.
pub fn normalize_data(raw: &mut Data, id_mode: IdMode) -> Data {
    raw.shift_remove("$schema");

    if id_mode == IdMode::String {
        for value in raw.values_mut() {
            let Some(items) = value.as_array_mut() else {
                continue;
            };
            for item in items.iter_mut().filter_map(Value::as_object_mut) {
                match item.get("id") {
                    Some(Value::Number(number)) => {
                        let rendered = if let Some(integer) = number.as_i64() {
                            integer.to_string()
                        } else if let Some(unsigned) = number.as_u64() {
                            unsigned.to_string()
                        } else {
                            crate::query::js_number_to_string(number.as_f64().unwrap_or(f64::NAN))
                        };
                        item.insert("id".to_string(), Value::String(rendered));
                    }
                    None => {
                        item.insert("id".to_string(), Value::String(random_id()));
                    }
                    _ => {}
                }
            }
        }
    }

    raw.clone()
}

/// Prepare data for persistence. v1 upstream always writes the conventional
/// `$schema` path; v0 mode writes the database as-is so numeric-id databases
/// remain byte-structurally compatible with json-server 0.17.4.
pub fn data_for_write(data: &Data, id_mode: IdMode) -> Data {
    let mut out = data.clone();
    if id_mode == IdMode::String {
        out.insert(
            "$schema".to_string(),
            Value::String(DEFAULT_SCHEMA_PATH.to_string()),
        );
    }
    out
}
