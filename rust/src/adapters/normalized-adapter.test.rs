use serde_json::json;

use crate::adapters_normalized_adapter::{data_for_write, normalize_data, DEFAULT_SCHEMA_PATH};
use crate::service::IdMode;

#[test]
fn read_removes_schema_and_normalizes_ids_oracle() {
    let mut raw = json!({
        "$schema": "./custom/schema.json",
        "posts": [{ "id": 1 }, { "title": "missing id" }],
        "profile": { "name": "x" },
    })
    .as_object()
    .expect("object")
    .clone();

    let normalized = normalize_data(&mut raw, IdMode::String);
    assert_eq!(normalized.get("$schema"), None);
    assert_eq!(normalized.get("profile"), Some(&json!({ "name": "x" })));

    let posts = normalized["posts"].as_array().expect("posts array");
    assert_eq!(posts[0]["id"], json!("1"));
    assert!(posts[1]["id"].is_string());
    assert_ne!(posts[1]["id"], json!(""));
}

#[test]
fn write_always_overwrites_schema_oracle() {
    let data = json!({ "posts": [{ "id": "1" }] })
        .as_object()
        .expect("object")
        .clone();
    let written = data_for_write(&data, IdMode::String);
    assert_eq!(written.get("$schema"), Some(&json!(DEFAULT_SCHEMA_PATH)));
}
