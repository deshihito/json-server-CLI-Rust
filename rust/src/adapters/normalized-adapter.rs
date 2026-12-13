use std::collections::HashMap;

// UNIMPLEMENTED: import lowdb (adapters/normalized-adapter.ts:1:0)

// UNIMPLEMENTED: import ../random-id.ts (adapters/normalized-adapter.ts:3:0)

// UNIMPLEMENTED: import ../service.ts (adapters/normalized-adapter.ts:4:0)

const DEFAULT_SCHEMA_PATH: &str = "./node_modules/json-server/schema.json";

struct NormalizedAdapter {
    #adapter: Adapter,
}

impl NormalizedAdapter {
    fn new(adapter: Adapter) -> Self {
        Self { #adapter }
    }

    async fn read(&self) -> Data {
        let mut data = (self.#adapter.read()).await;
        if data == () {
            return ();
        }
        // UNIMPLEMENTED: expression DeleteExpression is not supported in v3 (adapters/normalized-adapter.ts:25:4)
        for value in Object.values(data) {
            if Array.isArray(value) {
                for item in value {
                    if unimplemented!() == "number" {
                        item["id"] = item["id"].toString();
                    }
                    if item["id"] == () {
                        item["id"] = randomId();
                    }
                }
            }
        }
        data
    }

    async fn write(&self) {
        (self.#adapter.write(HashMap::from([("$schema", DEFAULT_SCHEMA_PATH)]))).await;
    }
}

fn main() {
    // UNIMPLEMENTED: type aliases other than object types are not supported in v3 (adapters/normalized-adapter.ts:7:0)
}
