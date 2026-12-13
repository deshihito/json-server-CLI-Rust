use serde_json::json;

use crate::paginate::paginate;

#[test]
fn paginate_oracle_cases() {
    let cases = [
        (
            vec![1, 2, 3, 4, 5],
            1,
            2,
            json!({"first":1,"prev":null,"next":2,"last":3,"pages":3,"items":5,"data":[1,2]}),
        ),
        (
            vec![1, 2, 3, 4, 5],
            2,
            2,
            json!({"first":1,"prev":1,"next":3,"last":3,"pages":3,"items":5,"data":[3,4]}),
        ),
        (
            vec![1, 2, 3, 4, 5],
            9,
            2,
            json!({"first":1,"prev":2,"next":null,"last":3,"pages":3,"items":5,"data":[5]}),
        ),
        (
            vec![1, 2, 3],
            0,
            2,
            json!({"first":1,"prev":null,"next":2,"last":2,"pages":2,"items":3,"data":[1,2]}),
        ),
        (
            vec![],
            1,
            2,
            json!({"first":1,"prev":null,"next":null,"last":1,"pages":1,"items":0,"data":[]}),
        ),
        (
            vec![1, 2, 3],
            1,
            0,
            json!({"first":1,"prev":null,"next":2,"last":3,"pages":3,"items":3,"data":[1]}),
        ),
    ];

    for (items, page, per_page, expected) in cases {
        let result = paginate(&items, page, per_page);
        assert_eq!(serde_json::to_value(result).unwrap(), expected);
    }
}
