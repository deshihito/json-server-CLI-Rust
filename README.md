# JSON Server CLI - Rust Port

A Rust implementation of [typicode/json-server](https://github.com/typicode/json-server), based on the v1.0.0-beta.15 TypeScript sources and including a compatibility mode for json-server v0.17.4.

This repository is a port/fork experiment. The original TypeScript sources in `src/` are unchanged, and the original MIT `LICENSE` is retained.

## Provenance and status

The Rust implementation in `rust/` began as a mechanical `code-xlate convert-project` conversion of the TypeScript v1 beta sources. That conversion covered **643/876 nodes (73.4%)**, left **233 unsupported nodes** and **121 `UNIMPLEMENTED` markers**, and did not compile. The remaining implementation, corrections, generation-compatibility behavior, tests, CLI, and benchmarking were completed by hand/agent.

The port is functional and tested, but it should still be treated as a compatibility implementation rather than an upstream release.

## Install

Rust and Cargo are required. Build and install the CLI directly from this repository:

```bash
cargo install --path rust --locked
json-server --version
```

Alternatively, build without installing:

```bash
cargo build --release --manifest-path rust/Cargo.toml
./rust/target/release/json-server --version
```

## Usage

Create a `db.json` or `db.json5` file:

```json
{
  "posts": [
    { "id": "1", "title": "a title", "views": 100 },
    { "id": "2", "title": "another title", "views": 200 }
  ],
  "comments": [
    { "id": "1", "text": "a comment about post 1", "postId": "1" }
  ],
  "profile": { "name": "typicode" }
}
```

Start the server:

```bash
json-server db.json
# or explicitly
json-server --host 127.0.0.1 --port 3000 db.json
```

Useful commands:

```bash
json-server --compat v1 db.json       # strict v1 behavior
json-server --compat v0 db.json       # v0.17.4 behavior
json-server --watch db.json           # accepted for compatibility; watching is always on
json-server -s ./static db.json       # additional static directory
json-server --read-only db.json       # GET and CORS preflight only; other methods return 403
json-server --delay 100 db.json       # delay responses by 100 ms
json-server --compat v0 --routes routes.json db.json
```

CLI options:

```text
-p, --port <port>                Port (default: 3000; env PORT)
-h, --host <host>                Host (default: localhost; env HOST)
-s, --static <dir>               Static files directory (multiple allowed)
    --compat <v0|v1>             Force compatibility generation
-w, --watch                      Accepted; file watching is always enabled
-r, --routes <file>              v0-style route rewrite JSON
-m, --middlewares <files>        Fails fast: JavaScript middleware cannot be executed
-d, --delay <ms>                 Add a response delay
    --read-only, --ro            Allow only GET requests
```

## Compatibility behavior

Without `--compat`, the binary is a hybrid: storage, ids, errors, and writes default to v1 behavior, while unambiguous v0-style list queries receive v0-shaped responses. Use `--compat v1` or `--compat v0` to force one generation.

| Behavior | default / auto | `--compat v1` | `--compat v0` |
| --- | --- | --- | --- |
| Existing numeric ids | normalized to strings | normalized to strings | preserved as numbers |
| Missing id on collection POST | random 11-character base64url string | random 11-character base64url string | incremented numeric id when possible, otherwise nanoid-style 7-character string |
| Client-supplied id on POST | ignored | ignored | preserved when available |
| Client-supplied id on PUT/PATCH by id | ignored in favor of path id | ignored in favor of path id | ignored in favor of existing numeric/string id |
| Normal collection GET | v1 array | v1 array | v0 array |
| `_page` + `_per_page` | v1 envelope | v1 envelope | v0 page slice plus `X-Total-Count`/`Link` |
| v1 envelope | `{first,prev,next,last,pages,items,data}` | same | not used |
| `_limit`, `_start`, `_end` | v0 plain array and count headers | treated as unknown v1 filters | v0 slice and count headers |
| `_where` JSON | supported | supported | not part of v0 mode |
| `field:operator` filters | supported | supported | not part of v0 mode |
| direct equality and `_gte/_lte/_ne/_like` | v0-shaped response | treated according to strict v1 parsing | v0 semantics |
| `q` full text | v0-shaped response | treated as a strict v1 filter | v0 full-text search |
| `_sort=-views` | v1 descending sort | v1 descending sort | v0 sort (use `_order=desc` for descending) |
| `_sort=views&_order=desc` | v0-shaped response | strict v1 parsing | v0 descending sort |
| `_embed` | supported | supported | supported after slicing |
| `_expand` | v0-shaped response | strict v1 behavior | supported |
| Nested routes such as `/posts/1/comments` | v0-compatible | 404, matching upstream v1 | v0-compatible |
| DELETE dependents | `_dependent` cascade | `_dependent` cascade | automatic broken-reference cleanup |
| Singular object POST | 404 | 404 | replace object and return 201 |
| Not-found body | `{ "error": "Not Found" }` | `{ "error": "Not Found" }` | `{}` |
| JSONP `callback` | v0-shaped responses support it | not used | supported |
| `GET /db` | full database (hybrid compatibility feature) | 404, matching upstream v1 | full database |

### Auto-mode ambiguity rule

`_page` and `_sort` are valid in both generations. In auto mode they therefore remain v1 unless accompanied by an unambiguous v0 parameter. For example:

- `/posts?_page=1&_per_page=10` -> v1 envelope
- `/posts?_page=1&_limit=10` -> v0 slice plus `X-Total-Count` and `Link`
- `/posts?_sort=-views` -> v1 descending sort
- `/posts?_sort=views&_order=desc` -> v0-shaped response

Forced modes are intentionally stricter: `--compat v1` uses v1 parsing and response shapes even if v0-only parameters are present, and `--compat v0` uses v0 parsing and response shapes even if v1-only parameters are present.

## v1 query examples

```http
GET /posts?views:gt=100
GET /posts?title:contains=hello
GET /posts?id:in=1,2,3
GET /posts?author.name:eq=typicode
GET /posts?_sort=-views
GET /posts?_sort=author.name,-views
GET /posts?_page=1&_per_page=25
GET /posts?_embed=comments
GET /posts?_where={"or":[{"views":{"gt":100}},{"author":{"name":{"lt":"m"}}}]}
DELETE /posts/1?_dependent=comments
```

Supported v1 operators are `lt`, `lte`, `gt`, `gte`, `eq`, `ne`, `in`, `contains`, `startsWith`, and `endsWith`. The underscore spellings accepted by upstream v1's parser (for example `views_gt`) are also supported.

## v0.17.4 examples

```http
GET /posts?q=hello
GET /posts?title_like=hello
GET /posts?views_gte=100&views_lte=200
GET /posts?id_ne=1&id_ne=2
GET /posts?_sort=views&_order=desc
GET /posts?_start=10&_limit=10
GET /posts?_page=2&_limit=10
GET /posts?_embed=comments
GET /comments?_expand=post
GET /posts/1/comments
POST /posts/1/comments
```

v0 list-slicing responses are plain arrays. `X-Total-Count` and `Access-Control-Expose-Headers` are included when slicing is requested; `Link` is included for page navigation when applicable. v0 JSONP, reflected CORS origins, no-cache API headers, form-url-encoded bodies, nested routes, custom route rewrites, automatic dependent cleanup, and singular-resource POST behavior are implemented.

## v0-only CLI flags

| Flag | Status |
| --- | --- |
| `--routes` | Implemented for startup route rewrite files; `/__rules` is exposed when rules are loaded |
| `--middlewares` | **Unsupported**; the CLI exits with status 1 and an explicit error instead of silently skipping JavaScript execution |
| `--delay` | Implemented for the CLI flag and `_delay` query parameter |
| `--read-only` / `--ro` | Implemented; GET and CORS preflight are allowed, writes return 403 |

## Static files and watching

- `./public` is served automatically when it exists.
- Additional directories can be supplied with repeated `--static` flags.
- In `--compat v0` mode, the small upstream v0 index/assets are embedded as a fallback when no user `public` directory provides them.
- The database file is always watched for external changes, matching json-server v1's default. `--watch` is accepted for CLI compatibility and prints the same informational note as upstream v1.
- Writes are persisted back to the original `.json` or `.json5` path atomically. JSON5 input is written as ordinary indented JSON, so JSON5 comments and formatting are not preserved.
- Strict `--compat v0` rejects `.json5` at startup, matching upstream v0.17.4.

## Not yet implemented / known differences

The implementation refuses `--middlewares` rather than silently ignoring it. JavaScript middleware execution is outside the scope of a single self-contained Rust binary: middleware files are arbitrary JavaScript and can import npm packages, so continuing without them would produce a server whose behavior only appears compatible. `--routes` is implemented because it is declarative JSON. Other currently missing or approximate upstream behaviors are:

- Executing JavaScript middleware files (`--middlewares` exits with status 1).
- JavaScript database modules, remote database URLs, snapshot mode, config files, custom id property / foreign-key suffix options, method override, quiet mode, `--no-cors`, and `--no-gzip`.
- gzip compression and Express/serve-static conditional/range/cache metadata. Static files are served with correct basic content types, but without full `ETag`/`Last-Modified`/range semantics.
- JavaScript's complete `inflection`/`pluralize` dictionary. A small local implementation covers regular plural forms and common irregular nouns used in typical json-server resources.
- JavaScript regular-expression constructs unsupported by Rust's `regex` crate in v0 `_like` filters (for example look-around and backreferences).
- v0 array JSON bodies reproduce upstream's normal runtime insertion and follow-up numeric id allocation, but JavaScript arrays' hidden `id` properties cannot be represented exactly in persisted JSON; id allocation after reload/restart is therefore approximate.
- JavaScript `localeCompare` ordering details for some mixed-case/non-ASCII strings in v1 multi-key sorts. Common ASCII and numeric sorting match the oracle cases.
- JSON5 comments and lexical formatting are not preserved when writing.
- Cosmetic startup/log output is close but not byte-identical to either upstream generation. Transport metadata not in the compatibility surface (server-powered-by/date/connection/etag details) is not fully byte-identical.

Unknown/unsupported CLI options are rejected by the argument parser rather than silently ignored.

## Verification

Current local verification on this branch:

```text
cargo fmt -- --check: passed
cargo clippy --all-targets -- -D warnings: passed
cargo test: 42 passed, 0 failed
```

The test suite includes ported upstream v1 oracle cases for parsing, matching, pagination, service behavior, normalized adapters, app route/status behavior, and error bodies, plus v0.17.4 oracle cases for filtering, sorting, slicing, pagination headers, relationships, nested routes, CRUD, CORS/cache headers, JSONP, rewrites, duplicate-id errors, malformed JSON errors, array-body behavior, read-only errors, and round-trip persistence.

Differential validation is implemented in `scripts/differential_audit.py`. It launches upstream npm `json-server@1.0.0-beta.15`, upstream npm `json-server@0.17.4`, and this Rust binary against equivalent fixture directories, sends the same ordered request sequences, and compares status, selected compatibility headers, exact or canonicalized bodies, and final database files. Random ids and non-portable Node.js stack frames are canonicalized.

Current coverage: **150 cases in 14 groups**, including CRUD, missing and duplicate ids, malformed JSON/form bodies, array bodies, filters/operators/full-text search/nested fields/array values, sorting and slicing/pagination edge cases, `_embed`/`_expand`/nested routes, dependent deletion and foreign-key nulling, error shapes, headers, static files, JSON5 input, external-write watch reloads, custom routes/`/__rules`, read-only mode, and response delay. **150/150 cases match exactly** under the harness's compatibility surface. v1 API HEAD responses are written without `Content-Length`, matching upstream framing; static-file HEAD responses retain explicit lengths.

## Benchmark

Benchmark setup:

- Same Linux machine, 4 visible CPU cores, shared/noisy environment.
- Rust binary: release build with thin LTO.
- Upstream comparison: npm package `json-server` v1.0.0-beta.15 running on Node.js v24.22.1.
- Database: generated JSON file with 10,000 post records (1,189,356 bytes).
- Query: `/posts?views:gt=5000&_sort=-views&_page=3&_per_page=25`.
- GET measurement: sequential requests with Python `http.client` keep-alive connections, 8 alternating chunks of 50 requests per implementation after warmup (400 measured requests per implementation).
- Startup measurement: 9 alternating cold starts per implementation, timing until the TCP listener accepted connections.

| Metric | Rust port | upstream Node v1 | comparative result |
| --- | ---: | ---: | --- |
| Cold startup median | 17.86 ms | 105.00 ms | Rust about 5.9x faster |
| Cold startup mean | 18.22 ms | 108.48 ms | Rust about 6.0x faster |
| Filtered+sorted+paginated GET median | 3.78 ms/request | 19.06 ms/request | Rust about 5.0x faster |
| Filtered+sorted+paginated GET mean | 4.13 ms/request | 19.89 ms/request | Rust about 4.8x faster |
| GET 95th percentile | 5.93 ms | 23.44 ms | Rust lower, with some shared-host noise |

Size comparison:

| Artifact | Size |
| --- | ---: |
| Rust `target/release/json-server` | 2,880,784 bytes (about 2.75 MiB) |
| upstream `json-server` npm package files | 38,986 bytes |
| upstream npm dependency tree (`node_modules`, apparent file bytes) | 2,636,935 bytes (about 2.51 MiB) |
| Node.js runtime used by upstream on this machine | 126,879,696 bytes (about 121.0 MiB) |

The size comparison is inherently imperfect because upstream json-server is a JavaScript package rather than a standalone binary. The Rust binary is larger than the upstream package alone and slightly larger than its apparent npm dependency tree, but much smaller than package plus the Node.js runtime.

The earlier 121 ms Rust startup measurement was dominated by measurement quantization plus an avoidable full-database clone during id normalization. Instrumentation on a 10,000-record fixture showed database parsing dominating startup (about 10.9 ms of 12.6 ms before listener creation), with normalization under 1 ms and CLI setup, watcher spawning, DNS resolution, and binding together well under 1 ms; there is no pre-listen sleep. Removing the normalization clone roughly halved measured startup on that fixture. Remaining startup cost is mostly `serde_json` materializing the database as JSON values, which is required before the server can reject invalid input and serve requests.

## Development

Useful commands:

```bash
cargo fmt --manifest-path rust/Cargo.toml
cargo clippy --manifest-path rust/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path rust/Cargo.toml
cargo build --release --manifest-path rust/Cargo.toml
```

Differential audit setup and invocation:

```bash
mkdir -p /tmp/jsaudit/v1 /tmp/jsaudit/v0
npm install --prefix /tmp/jsaudit/v1 json-server@1.0.0-beta.15
npm install --prefix /tmp/jsaudit/v0 json-server@0.17.4
cargo build --manifest-path rust/Cargo.toml
python3 scripts/differential_audit.py --output /tmp/differential-audit.json
```

`UPSTREAM_V1`, `UPSTREAM_V0`, and `RUST_BIN` can override the audited executables. The audit exits nonzero while any case differs.

The conversion layout is retained under `rust/src/` where reasonable. `serde_json` with ordered maps is used for JSON compatibility, `clap` for the CLI, `tiny_http` for the small HTTP server, `json5` for JSON5 input, `regex` for v0 `_like` filters, `socket2` to configure TCP listeners, and `httpdate` (already a transitive `tiny_http` dependency) to format standard `Date` headers when writing upstream-compatible unframed v1 HEAD responses. The JavaScript `inflection` dependency was replaced with the small local implementation described above.

## Attribution and license

This project is a Rust port of [typicode/json-server](https://github.com/typicode/json-server). Upstream json-server is MIT-licensed; the original `LICENSE` file is unchanged, and this port is distributed under the same MIT license. Please consult the [upstream project](https://github.com/typicode/json-server) for the TypeScript implementation, documentation, and sponsorship information.
