use std::collections::HashMap;

// UNIMPLEMENTED: import node:assert/strict (app.test.ts:1:3)

// UNIMPLEMENTED: import node:fs (app.test.ts:2:0)

// UNIMPLEMENTED: import node:path (app.test.ts:3:0)

// UNIMPLEMENTED: import node:test (app.test.ts:4:0)

// UNIMPLEMENTED: import get-port (app.test.ts:6:0)

// UNIMPLEMENTED: import lowdb (app.test.ts:7:0)

// UNIMPLEMENTED: import tempy (app.test.ts:8:0)

// UNIMPLEMENTED: import ./app.ts (app.test.ts:10:0)

// UNIMPLEMENTED: import ./service.ts (app.test.ts:11:0)

struct Test {
    method: HTTPMethods,
    url: String,
    statusCode: f64,
}

const file: &str = "file.html";

fn main() {
    // UNIMPLEMENTED: type aliases other than object types are not supported in v3 (app.test.ts:19:0)
    let mut port = /* UNIMPLEMENTED: await outside async fn (app.test.ts:21:13) */;
    let mut tmpDir = temporaryDirectory();
    writeFileSync(join(tmpDir, file), "utf-8");
    let mut db = Low(Memory(), HashMap::new());
    db.data = HashMap::from([("posts", vec![HashMap::from([("id", "1"), ("title", "foo")])]), ("comments", vec![HashMap::from([("id", "1"), ("postId", "1")])]), ("object", HashMap::from([("f1", "foo")]))]);
    let mut app = createApp(db, HashMap::from([("static", vec![tmpDir])]));
    /* UNIMPLEMENTED: await outside async fn (app.test.ts:37:0) */;
    /* UNIMPLEMENTED: await outside async fn (app.test.ts:46:0) */;
}
