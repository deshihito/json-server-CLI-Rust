use std::fs;
use std::process::{Command, Stdio};

use serde_json::json;

use crate::service::IdMode;
use crate::store::{parse_data, FileFormat, Store};

fn temp_file(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "json-server-roundtrip-{}-{}",
        name,
        std::process::id()
    ))
}

#[test]
fn json_roundtrip_written_file_is_standard_json_and_rereads() {
    let path = temp_file("db.json");
    let _ = fs::remove_file(&path);
    fs::write(
        &path,
        r#"{
  "posts": [{ "id": 1, "title": "upstream numeric id" }],
  "profile": { "name": "typicode" }
}"#,
    )
    .expect("write fixture");

    let store = Store::load(&path, IdMode::String).expect("read upstream-style json");
    assert_eq!(store.data["posts"][0]["id"], json!("1"));
    store.persist().expect("persist rust json");

    let written = fs::read_to_string(&path).expect("read written file");
    let reparsed: serde_json::Value =
        serde_json::from_str(&written).expect("upstream JSON.parse compatibility");
    assert!(reparsed.is_object());
    assert_eq!(reparsed["posts"][0]["id"], json!("1"));

    // If Node is available (it is part of the upstream runtime), verify with
    // the exact JSON.parse implementation used by upstream rather than only
    // checking with serde_json. The test remains portable by skipping this
    // optional external assertion when node is absent.
    if let Ok(mut child) = Command::new("node")
        .args([
            "-e",
            "const fs=require('fs');JSON.parse(fs.readFileSync(process.argv[1],'utf8'))",
        ])
        .arg(&path)
        .stdin(Stdio::null())
        .spawn()
    {
        assert!(child.wait().map(|status| status.success()).unwrap_or(false));
    }

    let reread = Store::load(&path, IdMode::String).expect("rust reread");
    assert_eq!(reread.data["posts"][0]["id"], json!("1"));
    let _ = fs::remove_file(&path);
}

#[test]
fn json5_upstream_file_roundtrips_through_parser() {
    let contents = r#"{
  // JSON5 comment
  posts: [{ id: 1, title: 'json5', }],
  profile: { name: 'typicode', },
}"#;
    let parsed = parse_data(contents, FileFormat::Json5, IdMode::String).expect("json5 parse");
    assert_eq!(parsed["posts"][0]["id"], json!("1"));
    assert_eq!(parsed["profile"]["name"], json!("typicode"));
}
