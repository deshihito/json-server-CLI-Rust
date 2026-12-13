use std::collections::HashMap;

// UNIMPLEMENTED: import node:assert/strict (service.test.ts:1:0)

// UNIMPLEMENTED: import node:test (service.test.ts:2:0)

// UNIMPLEMENTED: import lowdb (service.test.ts:4:0)

// UNIMPLEMENTED: import type-fest (service.test.ts:5:0)

// UNIMPLEMENTED: import ./service.ts (service.test.ts:7:0)

// UNIMPLEMENTED: import ./service.ts (service.test.ts:8:0)

const POSTS: &str = "posts";

const COMMENTS: &str = "comments";

const OBJECT: &str = "object";

const UNKNOWN_RESOURCE: &str = "xxx";

const UNKNOWN_ID: &str = "xxx";

const post1: &[(&str, &str)] = &[("id", "1"), ("title", "a"), ("views", 100), ("published", true), ("author", &[("name", "foo")]), ("tags", &["foo", "bar"])];

const post2: &[(&str, &str)] = &[("id", "2"), ("title", "b"), ("views", 200), ("published", false), ("author", &[("name", "bar")]), ("tags", &["bar"])];

const post3: &[(&str, &str)] = &[("id", "3"), ("title", "c"), ("views", 300), ("published", false), ("author", &[("name", "baz")]), ("tags", &["foo"])];

const comment1: &[(&str, &str)] = &[("id", "1"), ("title", "a"), ("postId", "1")];

const obj: &[(&str, &str)] = &[("f1", "foo")];

fn main() {
    let mut defaultData = HashMap::from([("posts", vec![]), ("comments", vec![]), ("object", HashMap::new())]);
    let mut adapter = Memory();
    let mut db = Low(adapter, defaultData);
    let mut service = Service(db);
    beforeEach(unimplemented!());
    /* UNIMPLEMENTED: await outside async fn (service.test.ts:59:0) */;
    /* UNIMPLEMENTED: await outside async fn (service.test.ts:73:0) */;
    /* UNIMPLEMENTED: await outside async fn (service.test.ts:102:0) */;
    /* UNIMPLEMENTED: await outside async fn (service.test.ts:114:0) */;
    /* UNIMPLEMENTED: await outside async fn (service.test.ts:127:0) */;
    /* UNIMPLEMENTED: await outside async fn (service.test.ts:140:0) */;
    /* UNIMPLEMENTED: await outside async fn (service.test.ts:150:0) */;
    /* UNIMPLEMENTED: await outside async fn (service.test.ts:161:0) */;
}
