use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn temp_dir(test_name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!(
        "json-server-cli-test-{}-{}",
        test_name,
        std::process::id()
    ));
    fs::create_dir_all(&directory).expect("create temp dir");
    directory
}

#[test]
fn middlewares_fail_fast_instead_of_silently_skipping_javascript() {
    let directory = temp_dir("middlewares");
    let db = directory.join("db.json");
    fs::write(&db, r#"{"posts":[]}"#).expect("write db");

    let output = Command::new(env!("CARGO_BIN_EXE_json-server"))
        .arg("--middlewares")
        .arg("middleware.js")
        .arg(&db)
        .current_dir(&directory)
        .output()
        .expect("run json-server");

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("requires executing JavaScript middleware files"));
    assert!(stderr.contains("refusing to start"));
}

#[test]
fn strict_v0_rejects_json5_like_upstream() {
    let directory = temp_dir("json5-v0");
    let db = directory.join("db.json5");
    fs::write(&db, "{posts:[]}").expect("write db");

    let output = Command::new(env!("CARGO_BIN_EXE_json-server"))
        .arg("--compat")
        .arg("v0")
        .arg(&db)
        .current_dir(&directory)
        .output()
        .expect("run json-server");

    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("Error: Unsupported source"));
}

#[test]
fn strict_v1_api_head_omits_content_length_like_upstream() {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};

    let directory = temp_dir("head-framing");
    let db = directory.join("db.json");
    fs::write(&db, r#"{"posts":[{"id":1}]}"#).expect("write db");
    let port = TcpListener::bind("127.0.0.1:0")
        .expect("reserve port")
        .local_addr()
        .expect("local addr")
        .port();

    let mut child = Command::new(env!("CARGO_BIN_EXE_json-server"))
        .arg("--compat")
        .arg("v1")
        .arg("--host")
        .arg("127.0.0.1")
        .arg("--port")
        .arg(port.to_string())
        .arg(&db)
        .current_dir(&directory)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn json-server");

    let mut response = Vec::new();
    for _ in 0..100 {
        match TcpStream::connect(("127.0.0.1", port)) {
            Ok(mut stream) => {
                stream
                    .write_all(b"HEAD /posts HTTP/1.1\r\nHost: localhost\r\n\r\n")
                    .expect("write HEAD");
                stream
                    .set_read_timeout(Some(std::time::Duration::from_secs(1)))
                    .expect("set timeout");
                let mut buffer = [0_u8; 4096];
                if let Ok(read) = stream.read(&mut buffer) {
                    response.extend_from_slice(&buffer[..read]);
                    break;
                }
            }
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(10)),
        }
    }
    let _ = child.kill();
    let _ = child.wait();

    let response = String::from_utf8_lossy(&response);
    assert!(response.starts_with("HTTP/1.1 200 OK\r\n"));
    assert!(!response.to_ascii_lowercase().contains("content-length:"));
    assert!(response.contains("Content-Type: application/json\r\n"));
}
