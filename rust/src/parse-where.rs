use std::collections::HashMap;

// UNIMPLEMENTED: import dot-prop (parse-where.ts:1:0)

// UNIMPLEMENTED: import type-fest (parse-where.ts:2:0)

// UNIMPLEMENTED: import ./where-operators.ts (parse-where.ts:4:0)

// UNIMPLEMENTED: function splitKey: return type annotation has no Rust equivalent in v1 (parse-where.ts:6:0)

fn setPathOp(root: JsonObject, path: String, op: WhereOperator, value: String) {
    let mut fullPath = format!("{}.{}", path, op);
    if op == "in" {
        setProperty(root, fullPath, value.split(",").map(|__s| __s.to_string()).collect::<Vec<String>>().iter().map(|part| coerceValue(*part.trim().to_string())).collect());
        return;
    }
    setProperty(root, fullPath, coerceValue(value));
}

// UNIMPLEMENTED: function coerceValue: return type annotation has no Rust equivalent in v1 (parse-where.ts:45:0)

fn parseWhere(query: String) -> JsonObject {
    let mut out: JsonObject = HashMap::new();
    let mut params = URLSearchParams(query);
    // UNIMPLEMENTED: for-of with a non-identifier target is not supported in v3 (parse-where.ts:62:2)
    out
}

fn main() {}
