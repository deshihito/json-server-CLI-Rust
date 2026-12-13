// UNIMPLEMENTED: import node:crypto (random-id.ts:1:0)

fn randomId() -> String {
    randomBytes(8).toString("base64url")
}

fn main() {}
