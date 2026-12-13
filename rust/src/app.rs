use std::collections::HashMap;

// UNIMPLEMENTED: import node:path (app.ts:1:0)

// UNIMPLEMENTED: import node:url (app.ts:2:0)

// UNIMPLEMENTED: import @tinyhttp/app (app.ts:4:0)

// UNIMPLEMENTED: import @tinyhttp/cors (app.ts:5:0)

// UNIMPLEMENTED: import eta (app.ts:6:0)

// UNIMPLEMENTED: import lowdb (app.ts:7:0)

// UNIMPLEMENTED: import milliparsec (app.ts:8:0)

// UNIMPLEMENTED: import sirv (app.ts:9:0)

// UNIMPLEMENTED: import ./parse-where.ts (app.ts:11:0)

// UNIMPLEMENTED: import ./service.ts (app.ts:12:0)

// UNIMPLEMENTED: import ./service.ts (app.ts:13:0)

struct AppOptions {
    logger: Option<bool>,
    r#static: Option<Vec<String>>,
}

// UNIMPLEMENTED: function parseListParams: parameter `req` has no usable type annotation (type inference is out of scope in v1) (app.ts:30:0)

// UNIMPLEMENTED: function withBody: parameter `action` has no usable type annotation (type inference is out of scope in v1) (app.ts:68:0)

// UNIMPLEMENTED: function withIdAndBody: parameter `action` has no usable type annotation (type inference is out of scope in v1) (app.ts:80:0)

// UNIMPLEMENTED: function createApp: function returns a value but has no return type annotation, and the return type cannot be determined uniquely from the return expressions (deterministic inference failed) (app.ts:94:0)

fn main() {
    let mut __dirname = dirname(fileURLToPath(unimplemented!().url));
    let mut isProduction = process.env["NODE_ENV"] == "production";
    let mut eta = Eta(HashMap::from([("views", join(__dirname, "../views")), ("cache", isProduction)]));
    let mut RESERVED_QUERY_KEYS = Set(vec!["_sort", "_page", "_per_page", "_embed", "_where"]);
}
