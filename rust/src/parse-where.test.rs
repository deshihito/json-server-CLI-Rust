use serde_json::json;

use crate::parse_where::parse_where;

#[test]
fn parse_where_oracle_cases() {
    let cases = [
        (
            "views:gt=100&title:eq=a",
            json!({
                "views": { "gt": 100 },
                "title": { "eq": "a" },
            }),
        ),
        (
            "title=hello",
            json!({
                "title": { "eq": "hello" },
            }),
        ),
        (
            "author.name:lt=c&author.id:ne=2",
            json!({
                "author": {
                    "name": { "lt": "c" },
                    "id": { "ne": 2 },
                },
            }),
        ),
        (
            "views:gt=100&views:lt=300",
            json!({
                "views": { "gt": 100, "lt": 300 },
            }),
        ),
        (
            "name:eq=Alice",
            json!({
                "name": { "eq": "Alice" },
            }),
        ),
        (
            "views:gt=100&published:eq=true&ratio:lt=0.5&deleted:eq=null",
            json!({
                "views": { "gt": 100 },
                "published": { "eq": true },
                "ratio": { "lt": 0.5 },
                "deleted": { "eq": null },
            }),
        ),
        (
            "views:foo=100&title:eq=a",
            json!({
                "title": { "eq": "a" },
            }),
        ),
        ("views:foo=100", json!({})),
        (
            "views_gt=100&title_eq=a",
            json!({
                "views": { "gt": 100 },
                "title": { "eq": "a" },
            }),
        ),
        (
            "first_name_eq=Alice&author.first_name_ne=Bob",
            json!({
                "first_name": { "eq": "Alice" },
                "author": {
                    "first_name": { "ne": "Bob" },
                },
            }),
        ),
        (
            "first_name=Alice",
            json!({
                "first_name": { "eq": "Alice" },
            }),
        ),
        (
            "views_gt=100&views:lt=300",
            json!({
                "views": { "gt": 100, "lt": 300 },
            }),
        ),
        (
            "id:in=1,3",
            json!({
                "id": { "in": [1, 3] },
            }),
        ),
        (
            "title_in=hello,world",
            json!({
                "title": { "in": ["hello", "world"] },
            }),
        ),
        (
            "title:contains=ello",
            json!({
                "title": { "contains": "ello" },
            }),
        ),
        (
            "title:startsWith=hel",
            json!({
                "title": { "startsWith": "hel" },
            }),
        ),
        (
            "title:endsWith=rld",
            json!({
                "title": { "endsWith": "rld" },
            }),
        ),
    ];

    for (query, expected) in cases {
        assert_eq!(
            serde_json::Value::Object(parse_where(query)),
            expected,
            "query: {}",
            query
        );
    }
}
