use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use serde_json::json;

use crate::app::{create_app, AppOptions, CompatMode, HttpRequest};
use crate::service::{Data, IdMode};
use crate::store::Store;

fn test_data() -> Data {
    json!({
        "posts": [{ "id": "1", "title": "foo" }],
        "comments": [{ "id": "1", "postId": "1" }],
        "object": { "f1": "foo" },
    })
    .as_object()
    .expect("object")
    .clone()
}

fn temp_static_dir(test_name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!(
        "json-server-rust-test-{}-{}",
        test_name,
        std::process::id()
    ));
    fs::create_dir_all(&directory).expect("create temp static dir");
    fs::write(directory.join("file.html"), "utf-8").expect("write temp static file");
    directory
}

fn make_app(compat: CompatMode) -> crate::app::App {
    make_app_with_data(test_data(), IdMode::String, compat)
}

fn make_app_with_data(data: Data, id_mode: IdMode, compat: CompatMode) -> crate::app::App {
    let static_dir = temp_static_dir("static");
    let mut static_dirs = Vec::new();
    let repository_public = PathBuf::from("../public");
    if repository_public.is_dir() {
        static_dirs.push(repository_public);
    }
    static_dirs.push(static_dir);
    create_app(
        Arc::new(RwLock::new(Store::memory(data, id_mode))),
        AppOptions {
            static_dirs,
            compat,
            ..AppOptions::default()
        },
    )
}

fn request(method: &str, url: &str) -> HttpRequest {
    HttpRequest::new(method, url, Vec::new()).header("host", "localhost")
}

#[test]
fn create_app_method_matrix_oracle() {
    let app = make_app(CompatMode::Auto);
    let file = "file.html";

    let cases = [
        // Static
        ("GET", "/", 200),
        ("GET", "/test.html", 200),
        ("GET", &format!("/{}", file), 200),
        // CORS
        ("OPTIONS", "/posts", 204),
        // API
        ("GET", "/posts", 200),
        ("GET", "/posts?_embed=comments", 200),
        ("GET", "/posts/1", 200),
        ("GET", "/posts/-1", 404),
        ("GET", "/posts/1?_embed=comments", 200),
        ("GET", "/comments", 200),
        ("GET", "/comments?postId=1", 200),
        ("GET", "/object", 200),
        ("GET", "/object/1", 404),
        ("GET", "/not-found", 404),
        ("POST", "/posts", 201),
        ("POST", "/posts/1", 404),
        ("POST", "/posts/-1", 404),
        ("POST", "/object", 404),
        ("POST", "/object/1", 404),
        ("POST", "/not-found", 404),
        ("PUT", "/posts", 404),
        ("PUT", "/posts/1", 200),
        ("PUT", "/object", 200),
        ("PUT", "/object/1", 404),
        ("PUT", "/posts/-1", 404),
        ("PUT", "/not-found", 404),
        ("PATCH", "/posts", 404),
        ("PATCH", "/posts/1", 200),
        ("PATCH", "/object", 200),
        ("PATCH", "/object/1", 404),
        ("PATCH", "/posts/-1", 404),
        ("PATCH", "/not-found", 404),
        ("DELETE", "/posts", 404),
        ("DELETE", "/posts/1", 200),
        ("DELETE", "/object", 404),
        ("DELETE", "/object/1", 404),
        ("DELETE", "/posts/-1", 404),
        ("DELETE", "/not-found", 404),
    ];

    for (method, url, expected_status) in cases {
        let response = app.handle(request(method, url));
        assert_eq!(
            response.status,
            expected_status,
            "{} {}: got {} body {}",
            method,
            url,
            response.status,
            response.text()
        );
        if expected_status == 404 {
            assert_eq!(response.json(), json!({ "error": "Not Found" }));
        }
    }
}

#[test]
fn where_json_query_oracle() {
    let app = make_app(CompatMode::Auto);
    let where_clause = urlencoding_like_encode("{\"title\":{\"eq\":\"foo\"}}");
    let response = app.handle(request("GET", &format!("/posts?_where={}", where_clause)));
    assert_eq!(response.status, 200);
    assert_eq!(response.json(), json!([{ "id": "1", "title": "foo" }]));
}

#[test]
fn where_json_overrides_query_params_oracle() {
    let app = make_app(CompatMode::Auto);
    let where_clause = urlencoding_like_encode("{\"title\":{\"eq\":\"foo\"}}");
    let response = app.handle(request(
        "GET",
        &format!("/posts?title:eq=bar&_where={}", where_clause),
    ));
    assert_eq!(response.status, 200);
    assert_eq!(response.json(), json!([{ "id": "1", "title": "foo" }]));
}

#[test]
fn post_with_array_body_returns_400_oracle() {
    let app = make_app(CompatMode::Auto);
    let response = app.handle(
        HttpRequest::new(
            "POST",
            "/posts",
            json!([{ "title": "foo" }]).to_string().into_bytes(),
        )
        .header("content-type", "application/json"),
    );
    assert_eq!(response.status, 400);
    assert_eq!(
        response.json(),
        json!({ "error": "Body must be a JSON object" })
    );
}

#[test]
fn patch_with_string_body_returns_400_oracle() {
    let app = make_app(CompatMode::Auto);
    let response = app.handle(
        HttpRequest::new("PATCH", "/posts/1", json!("hello").to_string().into_bytes())
            .header("content-type", "application/json"),
    );
    assert_eq!(response.status, 400);
    assert_eq!(
        response.json(),
        json!({ "error": "Body must be a JSON object" })
    );
}

#[test]
fn put_with_null_body_returns_400_oracle() {
    let app = make_app(CompatMode::Auto);
    let response = app.handle(
        HttpRequest::new("PUT", "/posts/1", b"null".to_vec())
            .header("content-type", "application/json"),
    );
    assert_eq!(response.status, 400);
    assert_eq!(
        response.json(),
        json!({ "error": "Body must be a JSON object" })
    );
}

fn urlencoding_like_encode(value: &str) -> String {
    value
        .replace('%', "%25")
        .replace('{', "%7B")
        .replace('}', "%7D")
        .replace('"', "%22")
        .replace(':', "%3A")
        .replace(',', "%2C")
        .replace(' ', "%20")
}

fn v0_data() -> Data {
    json!({
        "posts": [
            { "id": 1, "body": "foo" },
            { "id": 2, "body": "bar" }
        ],
        "tags": [
            { "id": 1, "body": "Technology" },
            { "id": 2, "body": "Photography" },
            { "id": 3, "body": "photo" }
        ],
        "comments": [
            { "id": 1, "body": "foo", "published": true, "postId": 1, "userId": 1 },
            { "id": 2, "body": "bar", "published": false, "postId": 1, "userId": 2 },
            { "id": 3, "body": "baz", "published": false, "postId": 2, "userId": 1 },
            { "id": 4, "body": "qux", "published": true, "postId": 2, "userId": 2 },
            { "id": 5, "body": "quux", "published": false, "postId": 2, "userId": 1 }
        ],
        "users": [
            { "id": 1, "username": "Jim", "tel": "0123" },
            { "id": 2, "username": "George", "tel": "123" }
        ],
        "refs": [
            { "id": "abcd-1234", "url": "http://example.com", "postId": 1, "userId": 1 }
        ],
        "stringIds": [{ "id": "1234" }],
        "deep": [{ "a": { "b": 1 } }, { "a": 1 }],
        "nested": [
            { "resource": { "name": "dewey" } },
            { "resource": { "name": "cheatem" } },
            { "resource": { "name": "howe" } }
        ],
        "buyers": [
            { "id": 1, "name": "Aileen", "country": "Colombia", "total": 100 },
            { "id": 2, "name": "Barney", "country": "Colombia", "total": 200 },
            { "id": 3, "name": "Carley", "country": "Colombia", "total": 300 },
            { "id": 4, "name": "Daniel", "country": "Belize", "total": 30 },
            { "id": 5, "name": "Ellen", "country": "Belize", "total": 20 },
            { "id": 6, "name": "Frank", "country": "Belize", "total": 10 },
            { "id": 7, "name": "Grace", "country": "Argentina", "total": 1 },
            { "id": 8, "name": "Henry", "country": "Argentina", "total": 2 },
            { "id": 9, "name": "Isabelle", "country": "Argentina", "total": 3 }
        ],
        "list": [
            {"id":1},{"id":2},{"id":3},{"id":4},{"id":5},{"id":6},{"id":7},{"id":8},{"id":9},{"id":10},{"id":11},{"id":12},{"id":13},{"id":14},{"id":15}
        ],
        "profile": { "name": "typicode" }
    })
    .as_object()
    .expect("object")
    .clone()
}

fn v0_app() -> crate::app::App {
    make_app_with_data(v0_data(), IdMode::Preserve, CompatMode::V0)
}

#[test]
fn v0_filter_full_text_sort_slice_operators_oracle() {
    let app = v0_app();

    let response = app.handle(request("GET", "/comments?postId=1&published=true"));
    assert_eq!(response.status, 200);
    assert_eq!(
        response.json(),
        json!([{ "id": 1, "body": "foo", "published": true, "postId": 1, "userId": 1 }])
    );

    // v0 comparisons are string-strict: tel "123" must not match "0123".
    let response = app.handle(request("GET", "/users?tel=123"));
    assert_eq!(
        response.json(),
        json!([{ "id": 2, "username": "George", "tel": "123" }])
    );

    // Repeated equality parameters are OR-ed, deep paths are supported, and
    // unknown direct-equality parameters are ignored in v0 mode.
    let response = app.handle(request("GET", "/comments?id=1&id=2"));
    assert_eq!(response.json().as_array().expect("array").len(), 2);
    let response = app.handle(request("GET", "/deep?a.b=1"));
    assert_eq!(response.json(), json!([{ "a": { "b": 1 } }]));
    let response = app.handle(request("GET", "/comments?foo=1&bar=2"));
    assert_eq!(response.json().as_array().expect("array").len(), 5);

    let response = app.handle(request("GET", "/tags?q=pho"));
    assert_eq!(
        response.json(),
        json!([
            { "id": 2, "body": "Photography" },
            { "id": 3, "body": "photo" }
        ])
    );

    let response = app.handle(request("GET", "/deep?q=1"));
    assert_eq!(response.json(), json!([{ "a": { "b": 1 } }, { "a": 1 }]));

    let response = app.handle(request("GET", "/tags?_sort=body&_order=desc"));
    assert_eq!(
        response.json(),
        json!([
            { "id": 3, "body": "photo" },
            { "id": 1, "body": "Technology" },
            { "id": 2, "body": "Photography" }
        ])
    );

    let response = app.handle(request("GET", "/nested?_sort=resource.name"));
    assert_eq!(
        response.json(),
        json!([
            { "resource": { "name": "cheatem" } },
            { "resource": { "name": "dewey" } },
            { "resource": { "name": "howe" } }
        ])
    );

    let response = app.handle(request(
        "GET",
        "/buyers?_sort=country,total&_order=asc,desc",
    ));
    let names = response
        .json()
        .as_array()
        .expect("buyers")
        .iter()
        .map(|buyer| buyer["name"].as_str().expect("name").to_string())
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        ["Isabelle", "Henry", "Grace", "Daniel", "Ellen", "Frank", "Carley", "Barney", "Aileen"]
    );

    let response = app.handle(request("GET", "/comments?_start=1&_limit=1"));
    assert_eq!(response.header("x-total-count"), Some("5"));
    assert_eq!(
        response.header("access-control-expose-headers"),
        Some("X-Total-Count")
    );
    assert_eq!(
        response.json(),
        json!([{ "id": 2, "body": "bar", "published": false, "postId": 1, "userId": 2 }])
    );

    let response = app.handle(request("GET", "/comments?id_gte=2&id_lte=3"));
    assert_eq!(
        response.json(),
        json!([
            { "id": 2, "body": "bar", "published": false, "postId": 1, "userId": 2 },
            { "id": 3, "body": "baz", "published": false, "postId": 2, "userId": 1 }
        ])
    );

    let response = app.handle(request("GET", "/comments?id_ne=1&id_ne=2"));
    assert_eq!(response.json().as_array().expect("array").len(), 3);

    let response = app.handle(request("GET", "/tags?body_like=photo"));
    assert_eq!(
        response.json(),
        json!([
            { "id": 2, "body": "Photography" },
            { "id": 3, "body": "photo" }
        ])
    );
}

#[test]
fn v0_pagination_link_header_oracle() {
    let app = v0_app();
    let response = app.handle(request("GET", "/list?_page=2&_limit=1"));
    assert_eq!(response.status, 200);
    assert_eq!(response.header("x-total-count"), Some("15"));
    let expected_link = [
        "<http://localhost/list?_page=1&_limit=1>; rel=\"first\"",
        "<http://localhost/list?_page=1&_limit=1>; rel=\"prev\"",
        "<http://localhost/list?_page=3&_limit=1>; rel=\"next\"",
        "<http://localhost/list?_page=15&_limit=1>; rel=\"last\"",
    ]
    .join(", ");
    assert_eq!(response.header("link"), Some(expected_link.as_str()));
    assert_eq!(response.json(), json!([{ "id": 2 }]));
}

#[test]
fn v0_relationships_nested_and_crud_oracle() {
    let app = v0_app();

    let response = app.handle(request("GET", "/posts/1"));
    assert_eq!(response.json(), json!({ "id": 1, "body": "foo" }));

    let response = app.handle(request("GET", "/comments/1?_expand=post"));
    assert_eq!(response.json()["post"], json!({ "id": 1, "body": "foo" }));

    let response = app.handle(request("GET", "/refs/abcd-1234"));
    assert_eq!(
        response.json(),
        json!({ "id": "abcd-1234", "url": "http://example.com", "postId": 1, "userId": 1 })
    );
    let response = app.handle(request("GET", "/stringIds/1234"));
    assert_eq!(response.json(), json!({ "id": "1234" }));

    let response = app.handle(request("GET", "/refs?_expand=post&_expand=user"));
    assert_eq!(
        response.json()[0]["post"],
        json!({ "id": 1, "body": "foo" })
    );
    assert_eq!(
        response.json()[0]["user"],
        json!({ "id": 1, "username": "Jim", "tel": "0123" })
    );

    let response = app.handle(request("GET", "/comments/1?_expand=post&_expand=user"));
    assert_eq!(response.json()["post"], json!({ "id": 1, "body": "foo" }));
    assert_eq!(
        response.json()["user"],
        json!({ "id": 1, "username": "Jim", "tel": "0123" })
    );

    let response = app.handle(request("GET", "/posts?_embed=comments"));
    assert_eq!(
        response.json()[0]["comments"]
            .as_array()
            .expect("comments")
            .len(),
        2
    );
    assert_eq!(
        response.json()[1]["comments"]
            .as_array()
            .expect("comments")
            .len(),
        3
    );

    let response = app.handle(request("GET", "/posts?_embed=comments&_embed=refs"));
    assert_eq!(
        response.json()[0]["refs"].as_array().expect("refs").len(),
        1
    );
    assert_eq!(
        response.json()[1]["refs"].as_array().expect("refs").len(),
        0
    );

    let response = app.handle(request("GET", "/posts/1?_embed=comments&_embed=refs"));
    assert_eq!(
        response.json()["comments"]
            .as_array()
            .expect("comments")
            .len(),
        2
    );
    assert_eq!(response.json()["refs"].as_array().expect("refs").len(), 1);

    let response = app.handle(request("GET", "/posts/1/comments"));
    assert_eq!(response.json().as_array().expect("comments").len(), 2);

    let response = app.handle(
        HttpRequest::new("POST", "/posts", br#"{"body":"new"}"#.to_vec())
            .header("content-type", "application/json"),
    );
    assert_eq!(response.status, 201);
    assert_eq!(response.json()["id"], json!(3));

    let response = app.handle(
        HttpRequest::new(
            "POST",
            "/posts/1/comments",
            br#"{"body":"nested"}"#.to_vec(),
        )
        .header("content-type", "application/json"),
    );
    assert_eq!(response.status, 201);
    assert_eq!(response.json()["id"], json!(6));
    assert_eq!(response.json()["postId"], json!("1"));

    let response = app.handle(
        HttpRequest::new(
            "POST",
            "/refs",
            br#"{"url":"http://foo.com","postId":1}"#.to_vec(),
        )
        .header("content-type", "application/json"),
    );
    assert_eq!(response.status, 201);
    assert!(response.json()["id"]
        .as_str()
        .is_some_and(|id| id.len() == 7));

    // v0 accepts urlencoded bodies; all form values remain strings.
    let response = app.handle(
        HttpRequest::new(
            "POST",
            "/posts",
            b"body=form&booleanValue=true&integerValue=1".to_vec(),
        )
        .header("content-type", "application/x-www-form-urlencoded"),
    );
    assert_eq!(response.status, 201);
    assert_eq!(response.json()["booleanValue"], json!("true"));
    assert_eq!(response.json()["integerValue"], json!("1"));

    let response = app.handle(
        HttpRequest::new(
            "PUT",
            "/posts/1",
            br#"{"id":99,"booleanValue":true}"#.to_vec(),
        )
        .header("content-type", "application/json"),
    );
    assert_eq!(response.status, 200);
    assert_eq!(response.json(), json!({ "id": 1, "booleanValue": true }));

    let response = app.handle(
        HttpRequest::new("PATCH", "/posts/2", br#"{"body":"patched"}"#.to_vec())
            .header("content-type", "application/json"),
    );
    assert_eq!(response.status, 200);
    assert_eq!(response.json()["id"], json!(2));
    assert_eq!(response.json()["body"], json!("patched"));

    let response = app.handle(request("DELETE", "/posts/1"));
    assert_eq!(response.status, 200);
    assert_eq!(response.json(), json!({}));

    let response = app.handle(request("GET", "/comments"));
    let remaining = response.json().as_array().expect("comments").clone();
    assert!(remaining
        .iter()
        .all(|comment| comment["postId"] != json!(1)));
}

#[test]
fn v0_singular_post_and_empty_object_404_oracle() {
    let app = v0_app();
    let response = app.handle(
        HttpRequest::new("POST", "/profile", br#"{"name":"bar"}"#.to_vec())
            .header("content-type", "application/json"),
    );
    assert_eq!(response.status, 201);
    assert_eq!(response.json(), json!({ "name": "bar" }));

    let response = app.handle(request("GET", "/posts/9001"));
    assert_eq!(response.status, 404);
    assert_eq!(response.json(), json!({}));
}

#[test]
fn v0_and_v1_cors_headers_oracle() {
    let app = v0_app();
    let response = app.handle(request("GET", "/posts").header("origin", "http://example.com"));
    assert_eq!(
        response.header("access-control-allow-origin"),
        Some("http://example.com")
    );
    assert_eq!(
        response.header("access-control-allow-credentials"),
        Some("true")
    );
    assert_eq!(response.header("access-control-allow-methods"), None);

    let response = app.handle(
        request("OPTIONS", "/posts")
            .header("origin", "http://example.com")
            .header("access-control-request-headers", "x-test, content-type"),
    );
    assert_eq!(response.status, 204);
    assert_eq!(
        response.header("access-control-allow-methods"),
        Some("GET,HEAD,PUT,PATCH,POST,DELETE")
    );
    assert_eq!(
        response.header("access-control-allow-headers"),
        Some("x-test, content-type")
    );

    let app = make_app(CompatMode::V1);
    let response = app.handle(request("GET", "/posts").header("origin", "http://example.com"));
    assert_eq!(response.header("access-control-allow-origin"), Some("*"));
    assert_eq!(
        response.header("access-control-allow-methods"),
        Some("GET, HEAD, PUT, PATCH, POST, DELETE")
    );
    assert_eq!(response.header("access-control-allow-credentials"), None);
}

#[test]
fn v0_jsonp_callback_oracle() {
    let response = v0_app().handle(request("GET", "/comments?callback=cb&_=1"));
    assert_eq!(response.status, 200);
    assert_eq!(
        response.header("content-type"),
        Some("text/javascript; charset=utf-8")
    );
    assert_eq!(response.header("x-content-type-options"), Some("nosniff"));
    let text = response.text();
    assert!(text.starts_with("/**/ typeof cb === 'function' && cb(["));
    assert!(text.ends_with("]);"));
    assert!(text.contains("foo"));
}

#[test]
fn v0_cache_headers_oracle() {
    let response = v0_app().handle(request("GET", "/db"));
    assert_eq!(response.header("cache-control"), Some("no-cache"));
    assert_eq!(response.header("pragma"), Some("no-cache"));
    assert_eq!(response.header("expires"), Some("-1"));
}

#[test]
fn auto_detects_unambiguous_v0_query_shape() {
    let data = v0_data();
    // Auto still uses v1 id normalization, but v0-shaped query responses are plain arrays.
    let normalized = json!({
        "posts": [{ "id": "1", "body": "foo" }],
        "tags": [{ "id": "1", "body": "Photography" }]
    })
    .as_object()
    .unwrap()
    .clone();
    let _ = data;
    let app = make_app_with_data(normalized, IdMode::String, CompatMode::Auto);
    let response = app.handle(request("GET", "/posts?_limit=1"));
    assert_eq!(response.status, 200);
    assert!(response.json().is_array());
    assert_eq!(response.header("x-total-count"), Some("1"));
}

#[test]
fn read_only_reports_forbidden_for_writes() {
    let static_dir = temp_static_dir("read-only");
    let app = create_app(
        Arc::new(RwLock::new(Store::memory(test_data(), IdMode::String))),
        AppOptions {
            static_dirs: vec![static_dir],
            read_only: true,
            ..AppOptions::default()
        },
    );
    assert_eq!(app.handle(request("GET", "/posts")).status, 200);
    assert_eq!(app.handle(request("HEAD", "/posts")).status, 403);
    assert_eq!(app.handle(request("POST", "/posts")).status, 403);
}

#[test]
fn custom_route_rewrites_are_applied() {
    let app = create_app(
        Arc::new(RwLock::new(Store::memory(test_data(), IdMode::String))),
        AppOptions {
            routes: vec![
                ("/api/*".to_string(), "/$1".to_string()),
                (
                    "/firstpostwithcomments".to_string(),
                    "/posts/1?_embed=comments".to_string(),
                ),
            ],
            ..AppOptions::default()
        },
    );
    assert_eq!(app.handle(request("GET", "/api/posts/1")).status, 200);
    let response = app.handle(request("GET", "/firstpostwithcomments"));
    assert_eq!(response.status, 200);
    assert!(response
        .json()
        .as_object()
        .expect("post")
        .contains_key("comments"));
    assert_eq!(app.handle(request("GET", "/__rules")).status, 200);
}

#[test]
fn strict_v1_route_boundaries_oracle() {
    let app = make_app(CompatMode::V1);
    for url in ["/db", "/posts/1/comments"] {
        let response = app.handle(request("GET", url));
        assert_eq!(response.status, 404);
        assert_eq!(response.header("content-type"), Some("application/json"));
        assert_eq!(response.json(), json!({ "error": "Not Found" }));
    }

    let response = app.handle(
        HttpRequest::new(
            "POST",
            "/posts/1/comments",
            br#"{"body":"nested"}"#.to_vec(),
        )
        .header("content-type", "application/json"),
    );
    assert_eq!(response.status, 404);
}

#[test]
fn generation_specific_static_and_error_headers_oracle() {
    let v1 = make_app(CompatMode::V1).handle(request("GET", "/file.html"));
    assert_eq!(v1.header("content-type"), Some("text/html"));
    assert_eq!(v1.header("cache-control"), Some("no-store"));

    let v0 = v0_app().handle(request("GET", "/file.html"));
    assert_eq!(v0.header("content-type"), Some("text/html; charset=UTF-8"));
    assert_eq!(v0.header("cache-control"), Some("public, max-age=0"));

    let v0_rules_app = create_app(
        Arc::new(RwLock::new(Store::memory(v0_data(), IdMode::Preserve))),
        AppOptions {
            compat: CompatMode::V0,
            routes: vec![("/api/*".to_string(), "/$1".to_string())],
            ..AppOptions::default()
        },
    );
    let v0_rules = v0_rules_app.handle(request("GET", "/__rules"));
    assert_eq!(v0_rules.status, 200);
    assert_eq!(v0_rules.header("x-content-type-options"), None);
}

#[test]
fn v0_write_error_shapes_and_empty_page_link_oracle() {
    let app = v0_app();
    let duplicate = app.handle(
        HttpRequest::new("POST", "/posts", br#"{"id":1,"body":"duplicate"}"#.to_vec())
            .header("content-type", "application/json"),
    );
    assert_eq!(duplicate.status, 500);
    assert_eq!(
        duplicate.header("content-type"),
        Some("text/html; charset=utf-8")
    );
    assert!(duplicate
        .text()
        .starts_with("Error: Insert failed, duplicate id"));

    let invalid_regex = app.handle(request("GET", "/tags?body_like=["));
    assert_eq!(invalid_regex.status, 500);
    assert!(invalid_regex
        .text()
        .starts_with("SyntaxError: Invalid regular expression: /[/i:"));

    let empty_page = app.handle(request("GET", "/list?_page=99&_limit=2"));
    assert_eq!(empty_page.status, 200);
    assert_eq!(empty_page.header("link"), Some(""));
    assert_eq!(empty_page.json(), json!([]));
}

#[test]
fn malformed_json_error_shape_differs_by_generation_oracle() {
    let v1 = make_app(CompatMode::V1).handle(
        HttpRequest::new("POST", "/posts", b"title=form+post&views=123".to_vec())
            .header("content-type", "application/x-www-form-urlencoded"),
    );
    assert_eq!(v1.status, 500);
    assert_eq!(v1.header("content-type"), Some("text/plain; charset=utf-8"));
    assert_eq!(v1.header("x-content-type-options"), Some("nosniff"));
    assert!(v1
        .text()
        .starts_with("Unexpected token &#39;i&#39;, &quot;title=form+&quot;... is not valid JSON"));

    let v0 = v0_app().handle(
        HttpRequest::new("POST", "/posts", b"{bad json".to_vec())
            .header("content-type", "application/json"),
    );
    assert_eq!(v0.status, 400);
    assert_eq!(v0.header("content-type"), Some("text/html; charset=utf-8"));
    assert_eq!(
        v0.header("content-security-policy"),
        Some("default-src 'none'")
    );
    assert_eq!(v0.header("cache-control"), Some("no-cache"));
}

#[test]
fn v0_array_post_and_hidden_numeric_id_allocation_oracle() {
    let app = v0_app();
    let array = app.handle(
        HttpRequest::new("POST", "/posts", br#"[{"body":"array"}]"#.to_vec())
            .header("content-type", "application/json"),
    );
    assert_eq!(array.status, 201);
    assert_eq!(array.json(), json!([{ "body": "array" }]));
    assert!(array
        .header("location")
        .is_some_and(|location| location.ends_with("/posts/3")));

    let list = app.handle(request("GET", "/posts"));
    assert_eq!(list.json()[2], json!([{ "body": "array" }]));

    let object = app.handle(
        HttpRequest::new("POST", "/posts", br#"{"body":"after array"}"#.to_vec())
            .header("content-type", "application/json"),
    );
    assert_eq!(object.status, 201);
    assert_eq!(object.json()["id"], json!(4));
}

#[test]
fn v0_read_only_error_headers_oracle() {
    let app = create_app(
        Arc::new(RwLock::new(Store::memory(v0_data(), IdMode::Preserve))),
        AppOptions {
            read_only: true,
            compat: CompatMode::V0,
            ..AppOptions::default()
        },
    );
    let response = app.handle(request("POST", "/posts"));
    assert_eq!(response.status, 403);
    assert_eq!(response.text(), "Forbidden");
    assert_eq!(response.header("cache-control"), Some("no-cache"));
    assert_eq!(response.header("pragma"), Some("no-cache"));
    assert_eq!(response.header("expires"), Some("-1"));
    assert_eq!(response.header("vary"), Some("Origin, Accept-Encoding"));
}
