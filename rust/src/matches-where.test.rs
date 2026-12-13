use serde_json::json;

use crate::matches_where::matches_where;

#[test]
fn matches_where_oracle_cases() {
    let obj = json!({ "a": 10, "b": 20, "c": "x", "nested": { "a": 10, "b": 20 } })
        .as_object()
        .expect("object")
        .clone();
    let cases = [
        (json!({ "a": { "eq": 10 } }), true),
        (json!({ "a": { "eq": 11 } }), false),
        (json!({ "c": { "ne": "y" } }), true),
        (json!({ "c": { "ne": "x" } }), false),
        (json!({ "a": { "lt": 11 } }), true),
        (json!({ "a": { "lt": 10 } }), false),
        (json!({ "a": { "lte": 10 } }), true),
        (json!({ "a": { "lte": 9 } }), false),
        (json!({ "b": { "gt": 19 } }), true),
        (json!({ "b": { "gt": 20 } }), false),
        (json!({ "b": { "gte": 20 } }), true),
        (json!({ "b": { "gte": 21 } }), false),
        (json!({ "a": { "gt": 0 }, "b": { "lt": 30 } }), true),
        (json!({ "a": { "gt": 10 }, "b": { "lt": 30 } }), false),
        (
            json!({ "or": [{ "a": { "lt": 0 } }, { "b": { "gt": 19 } }] }),
            true,
        ),
        (
            json!({ "or": [{ "a": { "lt": 0 } }, { "b": { "gt": 20 } }] }),
            false,
        ),
        (json!({ "nested": { "a": { "eq": 10 } } }), true),
        (json!({ "nested": { "b": { "lt": 20 } } }), false),
        (json!({ "a": { "in": [10, 11] } }), true),
        (json!({ "a": { "in": [1, 2] } }), false),
        (json!({ "c": { "in": ["x", "y"] } }), true),
        (json!({ "c": { "in": ["y", "z"] } }), false),
        (json!({ "a": { "in": [10, 11], "gt": 9 } }), true),
        (json!({ "a": { "in": [10, 11], "gt": 10 } }), false),
        (json!({ "a": { "foo": 10 } }), true),
        (json!({ "a": { "foo": 10, "eq": 10 } }), true),
        (json!({ "missing": { "foo": 1 } }), true),
        (json!({ "c": { "contains": "x" } }), true),
        (json!({ "c": { "contains": "X" } }), true),
        (json!({ "c": { "contains": "z" } }), false),
        (json!({ "a": { "contains": "1" } }), false),
        (json!({ "c": { "contains": 1 } }), false),
        (json!({ "c": { "startsWith": "x" } }), true),
        (json!({ "c": { "startsWith": "X" } }), true),
        (json!({ "c": { "startsWith": "z" } }), false),
        (json!({ "a": { "startsWith": "1" } }), false),
        (json!({ "c": { "startsWith": 1 } }), false),
        (json!({ "c": { "endsWith": "x" } }), true),
        (json!({ "c": { "endsWith": "X" } }), true),
        (json!({ "c": { "endsWith": "z" } }), false),
        (json!({ "a": { "endsWith": "1" } }), false),
        (json!({ "c": { "endsWith": 1 } }), false),
    ];

    for (query, expected) in cases {
        let query_object = query.as_object().expect("query object");
        assert_eq!(
            matches_where(&obj, query_object),
            expected,
            "query: {}",
            query
        );
    }
}
