// UNIMPLEMENTED: import node:assert/strict (adapters/normalized-adapter.test.ts:1:0)

// UNIMPLEMENTED: import node:test (adapters/normalized-adapter.test.ts:2:0)

// UNIMPLEMENTED: import lowdb (adapters/normalized-adapter.test.ts:4:0)

// UNIMPLEMENTED: import ./adapters/normalized-adapter.ts (adapters/normalized-adapter.test.ts:6:0)

// UNIMPLEMENTED: import ./adapters/normalized-adapter.ts (adapters/normalized-adapter.test.ts:7:0)

// UNIMPLEMENTED: import ./service.ts (adapters/normalized-adapter.test.ts:8:0)

struct StubAdapter {
    #data: RawData,
}

impl StubAdapter {
    fn new(data: RawData) -> Self {
        Self { #data }
    }

    async fn read(&self) -> RawData {
        if self.#data == () { () } else { structuredClone(self.#data) }
    }

    async fn write(&mut self) {
        self.#data = structuredClone(data);
    }

    // UNIMPLEMENTED: class member GetAccessor is not supported in v3 (adapters/normalized-adapter.test.ts:25:2)
}

fn main() {
    /* UNIMPLEMENTED: await outside async fn (adapters/normalized-adapter.test.ts:30:0) */;
    /* UNIMPLEMENTED: await outside async fn (adapters/normalized-adapter.test.ts:54:0) */;
}
