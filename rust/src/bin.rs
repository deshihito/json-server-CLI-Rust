use std::collections::HashMap;

// UNIMPLEMENTED: import node:fs (bin.ts:2:0)

// UNIMPLEMENTED: import node:path (bin.ts:3:0)

// UNIMPLEMENTED: import node:util (bin.ts:4:0)

// UNIMPLEMENTED: import chalk (bin.ts:6:0)

// UNIMPLEMENTED: import chokidar (bin.ts:7:0)

// UNIMPLEMENTED: import json5 (bin.ts:8:0)

// UNIMPLEMENTED: import lowdb (bin.ts:9:0)

// UNIMPLEMENTED: import lowdb (bin.ts:10:0)

// UNIMPLEMENTED: import lowdb/node (bin.ts:11:0)

// UNIMPLEMENTED: import type-fest (bin.ts:12:0)

// UNIMPLEMENTED: import node:url (bin.ts:14:0)

// UNIMPLEMENTED: import ./adapters/normalized-adapter.ts (bin.ts:15:0)

// UNIMPLEMENTED: import ./adapters/normalized-adapter.ts (bin.ts:16:0)

// UNIMPLEMENTED: import ./adapters/observer.ts (bin.ts:17:0)

// UNIMPLEMENTED: import ./app.ts (bin.ts:18:0)

// UNIMPLEMENTED: import ./service.ts (bin.ts:19:0)

fn help() {
    println!("{}", "Usage: json-server [options] <file>\n\nOptions:\n  -p, --port <port>  Port (default: 3000)\n  -h, --host <host>  Host (default: localhost)\n  -s, --static <dir> Static files directory (multiple allowed)\n  --help             Show this message\n  --version          Show version number\n");
}

// UNIMPLEMENTED: function args: return type annotation has no Rust equivalent in v1 (bin.ts:34:0)

fn logRoutes(data: Data) {
    println!("{}", chalk::bold("Endpoints:"));
    if Object.keys(data).length == 0 {
        println!("{}", chalk::gray(format!("No endpoints found, try adding some data to {}", file)));
        return;
    }
    println!("{}", Object.keys(data).iter().map(|key| format!("{}{}", chalk::gray(format!("http://{}:{}/", host, port)), chalk::blue(*key))).collect().join("\n"));
}

const kaomojis: &[&str] = &["♡⸜(˶˃ ᵕ ˂˶)⸝♡", "♡( ◡‿◡ )", "( ˶ˆ ᗜ ˆ˵ )", "(˶ᵔ ᵕ ᵔ˶)"];

fn randomItem(items: Vec<String>) -> String {
    let mut index = Math.floor(Math.random() * (items.len() as i64));
    unimplemented!()
}

fn main() {
    // UNIMPLEMENTED: destructuring declarations are not supported in v3 (bin.ts:115:6)
    if !existsSync(file) {
        println!("{}", chalk::red(format!("File {} not found", file)));
        process.exit(1);
    }
    if readFileSync(file, "utf-8").trim() == "" {
        writeFileSync(file, "{}");
    }
    let mut adapter: Adapter;
    if extname(file) == ".json5" {
        adapter = DataFile(file, HashMap::from([("parse", JSON5.parse), ("stringify", JSON5.stringify)]));
    } else {
        adapter = JSONFile(file);
    }
    let mut observer = Observer(NormalizedAdapter(adapter));
    let mut db = Low(observer, HashMap::new());
    /* UNIMPLEMENTED: await outside async fn (bin.ts:140:0) */;
    let mut app = createApp(db, HashMap::from([("logger", false), ("static", staticArr)]));
    app.listen(port, unimplemented!());
    if process.env["NODE_ENV"] != "production" {
        let mut writing = false;
        let mut hadReadError = false;
        let mut prevEndpoints = "";
        observer.onWriteStart = unimplemented!();
        observer.onWriteEnd = unimplemented!();
        observer.onReadStart = unimplemented!();
        observer.onReadEnd = unimplemented!();
        watch(file).on("change", unimplemented!());
    }
}
