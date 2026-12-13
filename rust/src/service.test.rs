use serde_json::{json, Map, Value};

use crate::paginate::PaginationResult;
use crate::service::{Data, FindOptions, FindResult, IdMode, Item, Service};

const POSTS: &str = "posts";
const COMMENTS: &str = "comments";
const OBJECT: &str = "object";
const UNKNOWN_RESOURCE: &str = "xxx";
const UNKNOWN_ID: &str = "xxx";

fn object(value: Value) -> Item {
    value.as_object().expect("object").clone()
}

fn post1() -> Item {
    object(json!({
        "id": "1",
        "title": "a",
        "views": 100,
        "published": true,
        "author": { "name": "foo" },
        "tags": ["foo", "bar"],
    }))
}

fn post2() -> Item {
    object(json!({
        "id": "2",
        "title": "b",
        "views": 200,
        "published": false,
        "author": { "name": "bar" },
        "tags": ["bar"],
    }))
}

fn post3() -> Item {
    object(json!({
        "id": "3",
        "title": "c",
        "views": 300,
        "published": false,
        "author": { "name": "baz" },
        "tags": ["foo"],
    }))
}

fn comment1() -> Item {
    object(json!({ "id": "1", "title": "a", "postId": "1" }))
}

fn default_data() -> Data {
    let mut data = Map::new();
    data.insert(
        POSTS.to_string(),
        Value::Array(vec![
            Value::Object(post1()),
            Value::Object(post2()),
            Value::Object(post3()),
        ]),
    );
    data.insert(
        COMMENTS.to_string(),
        Value::Array(vec![Value::Object(comment1())]),
    );
    data.insert(OBJECT.to_string(), json!({ "f1": "foo" }));
    data
}

fn service() -> Service {
    Service::new(IdMode::String)
}

#[test]
fn find_by_id_oracle_cases() {
    let data = default_data();
    let service = service();

    assert_eq!(service.find_by_id(&data, POSTS, "1", &[]), Some(post1()));
    assert_eq!(service.find_by_id(&data, POSTS, UNKNOWN_ID, &[]), None);

    let mut expected_post = post1();
    expected_post.insert(
        "comments".to_string(),
        Value::Array(vec![Value::Object(comment1())]),
    );
    assert_eq!(
        service.find_by_id(&data, POSTS, "1", &["comments".to_string()]),
        Some(expected_post)
    );

    let mut expected_comment = comment1();
    expected_comment.insert("post".to_string(), Value::Object(post1()));
    assert_eq!(
        service.find_by_id(&data, COMMENTS, "1", &["post".to_string()]),
        Some(expected_comment)
    );
    assert_eq!(service.find_by_id(&data, UNKNOWN_RESOURCE, "1", &[]), None);
}

#[test]
fn find_oracle_cases() {
    let data = default_data();
    let service = service();
    let where_from_payload =
        serde_json::from_str::<Value>("{\"author\":{\"name\":{\"eq\":\"bar\"}}}")
            .unwrap()
            .as_object()
            .unwrap()
            .clone();

    let cases: Vec<(FindOptions, FindResult)> = vec![
        (
            FindOptions {
                where_clause: object(json!({ "title": { "eq": "b" } })),
                ..FindOptions::default()
            },
            FindResult::Items(vec![post2()]),
        ),
        (
            FindOptions {
                where_clause: where_from_payload,
                ..FindOptions::default()
            },
            FindResult::Items(vec![post2()]),
        ),
        (
            FindOptions {
                sort: Some("-views".to_string()),
                ..FindOptions::default()
            },
            FindResult::Items(vec![post3(), post2(), post1()]),
        ),
        (
            FindOptions {
                page: Some(2),
                per_page: Some(2),
                ..FindOptions::default()
            },
            FindResult::Paginated(PaginationResult {
                first: 1,
                prev: Some(1),
                next: None,
                last: 2,
                pages: 2,
                items: 3,
                data: vec![post3()],
            }),
        ),
    ];

    for (options, expected) in cases {
        assert_eq!(service.find(&data, POSTS, &options), Some(expected));
    }
}

#[test]
fn create_oracle_behavior() {
    let mut data = default_data();
    let service = service();
    let post = object(json!({ "title": "new post" }));

    let result = service.create(&mut data, POSTS, &post).expect("created");
    assert_eq!(result.get("title"), post.get("title"));
    assert!(
        result.get("id").is_some_and(Value::is_string),
        "id should be a string"
    );

    let mut with_id = post.clone();
    with_id.insert("id".to_string(), Value::String("foo".to_string()));
    let result = service.create(&mut data, POSTS, &with_id).expect("created");
    assert_ne!(
        result.get("id"),
        Some(&Value::String("foo".to_string())),
        "user should not be able to set id"
    );

    assert_eq!(service.create(&mut data, UNKNOWN_RESOURCE, &post), None);
}

#[test]
fn update_oracle_behavior() {
    let mut data = default_data();
    let service = service();
    let obj = object(json!({ "f1": "bar" }));
    let result = service.update(&mut data, OBJECT, &obj);
    assert_eq!(result, Some(obj.clone()));

    assert_eq!(
        service.update(&mut data, UNKNOWN_RESOURCE, &obj),
        None,
        "should ignore unknown resources"
    );
    assert_eq!(
        service.update(&mut data, POSTS, &Map::new()),
        None,
        "should ignore arrays"
    );
}

#[test]
fn patch_oracle_behavior() {
    let mut data = default_data();
    let service = service();
    let obj = object(json!({ "f2": "bar" }));
    let result = service.patch(&mut data, OBJECT, &obj);
    assert_eq!(result, Some(object(json!({ "f1": "foo", "f2": "bar" }))));

    assert_eq!(
        service.patch(&mut data, UNKNOWN_RESOURCE, &obj),
        None,
        "should ignore unknown resources"
    );
    assert_eq!(
        service.patch(&mut data, POSTS, &Map::new()),
        None,
        "should ignore arrays"
    );
}

#[test]
fn update_by_id_oracle_behavior() {
    let mut data = default_data();
    let service = service();
    let post = object(json!({ "id": "xxx", "title": "updated post" }));
    let result = service
        .update_by_id(&mut data, POSTS, "1", &post)
        .expect("updated");
    assert_eq!(
        result.get("id"),
        Some(&Value::String("1".to_string())),
        "id should not change"
    );
    assert_eq!(result.get("title"), post.get("title"));

    assert_eq!(
        service.update_by_id(&mut data, UNKNOWN_RESOURCE, "1", &post),
        None
    );
    assert_eq!(
        service.update_by_id(&mut data, POSTS, UNKNOWN_ID, &post),
        None
    );
}

#[test]
fn patch_by_id_oracle_behavior() {
    let mut data = default_data();
    let service = service();
    let post = object(json!({ "id": "xxx", "title": "updated post" }));
    let result = service
        .patch_by_id(&mut data, POSTS, "1", &post)
        .expect("patched");
    assert_eq!(result.get("id"), Some(&Value::String("1".to_string())));
    assert_eq!(result.get("title"), post.get("title"));

    assert_eq!(
        service.patch_by_id(&mut data, UNKNOWN_RESOURCE, "1", &post),
        None
    );
    assert_eq!(
        service.patch_by_id(&mut data, POSTS, UNKNOWN_ID, &post),
        None
    );
}

#[test]
fn destroy_nullifies_foreign_keys_oracle() {
    let mut data = default_data();
    let service = service();
    let prev_length = data[POSTS].as_array().expect("array").len();
    service
        .destroy_by_id(&mut data, POSTS, "1", &[])
        .expect("destroyed");
    assert_eq!(
        data[POSTS].as_array().expect("array").len(),
        prev_length - 1
    );

    let mut expected_comment = comment1();
    expected_comment.insert("postId".to_string(), Value::Null);
    assert_eq!(
        data[COMMENTS].as_array().expect("array"),
        &vec![Value::Object(expected_comment)]
    );
}

#[test]
fn destroy_deletes_dependent_resources_oracle() {
    let mut data = default_data();
    let service = service();
    let prev_length = data[POSTS].as_array().expect("array").len();
    service
        .destroy_by_id(&mut data, POSTS, "1", &[COMMENTS.to_string()])
        .expect("destroyed");
    assert_eq!(
        data[POSTS].as_array().expect("array").len(),
        prev_length - 1
    );
    assert_eq!(data[COMMENTS].as_array().expect("array").len(), 0);
}

#[test]
fn destroy_ignores_unknown_resources_oracle() {
    let mut data = default_data();
    let service = service();
    assert_eq!(
        service.destroy_by_id(&mut data, UNKNOWN_RESOURCE, "1", &[]),
        None
    );
    assert_eq!(
        service.destroy_by_id(&mut data, POSTS, UNKNOWN_ID, &[]),
        None
    );
}
