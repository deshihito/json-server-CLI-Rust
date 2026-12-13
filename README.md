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
json-server --read-only db.json       # GET and CORS preflight only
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
-m, --middlewares <files>        Warns that JavaScript middleware is not yet implemented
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
| Nested routes such as `/posts/1/comments` | v0-compatible | routed, but v1 error/shape policy | v0-compatible |
| DELETE dependents | `_dependent` cascade | `_dependent` cascade | automatic broken-reference cleanup |
| Singular object POST | 404 | 404 | replace object and return 201 |
| Not-found body | `{ "error": "Not Found" }` | `{ "error": "Not Found" }` | `{}` |
| JSONP `callback` | v0-shaped responses support it | not used | supported |
| `GET /db` | full database | full database | full database |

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
| `--middlewares` | **Not yet implemented**; the CLI prints an explicit warning and continues without executing JavaScript files |
| `--delay` | Implemented for the CLI flag and `_delay` query parameter |
| `--read-only` / `--ro` | Implemented; GET and CORS preflight are allowed, writes return 403 |

## Static files and watching

- `./public` is served automatically when it exists.
- Additional directories can be supplied with repeated `--static` flags.
- In `--compat v0` mode, the small upstream v0 index/assets are embedded as a fallback when no user `public` directory provides them.
- The database file is always watched for external changes, matching json-server v1's default. `--watch` is accepted for CLI compatibility and prints the same informational note as upstream v1.
- Writes are persisted back to the original `.json` or `.json5` path atomically. JSON5 input is written as ordinary indented JSON, so JSON5 comments and formatting are not preserved.

## Not yet implemented / known differences

The implementation reports `--middlewares` as unimplemented rather than silently ignoring it. Other currently missing or approximate upstream behaviors are:

- Executing JavaScript middleware files.
- JavaScript database modules, remote database URLs, snapshot mode, config files, custom id property / foreign-key suffix options, method override, quiet mode, `--no-cors`, and `--no-gzip`.
- gzip compression and Express/serve-static conditional/range/cache metadata. Static files are served with correct basic content types, but without full `ETag`/`Last-Modified`/range semantics.
- JavaScript's complete `inflection`/`pluralize` dictionary. A small local implementation covers regular plural forms and common irregular nouns used in typical json-server resources.
- JavaScript regular-expression constructs unsupported by Rust's `regex` crate in v0 `_like` filters (for example look-around and backreferences).
- JavaScript `localeCompare` ordering details for some mixed-case/non-ASCII strings in v1 multi-key sorts. Common ASCII and numeric sorting match the oracle cases.
- Upstream duplicate-id error behavior for v0 POSTs is approximated: a duplicate supplied id is not inserted as a duplicate; a fresh id is generated instead.
- JSON5 comments and lexical formatting are not preserved when writing.
- Cosmetic startup/log output is close but not byte-identical to either upstream generation.

Unknown/unsupported CLI options are rejected by the argument parser rather than silently ignored.

## Verification

Current local verification on this branch:

```text
cargo fmt -- --check: passed
cargo clippy --all-targets -- -D warnings: passed
cargo test: 33 passed, 0 failed
```

The test suite includes ported upstream v1 oracle cases for parsing, matching, pagination, service behavior, normalized adapters, app route/status behavior, and error bodies, plus v0.17.4 oracle cases for filtering, sorting, slicing, pagination headers, relationships, nested routes, CRUD, CORS/cache headers, JSONP, rewrites, and round-trip persistence.

End-to-end smoke validation with the release binary covered:

- fixture CRUD, filtering, sorting, pagination, embedding, `/db`, and persistence in default/v1 mode;
- fixture CRUD, filters, full-text search, suffix operators, sorting, slicing, dependency deletion, and generated ids in `--compat v0` mode;
- auto-detected v0 response shape;
- static files, read-only mode, delay, watch reloads, JSON5 input/output, custom routes, and `/__rules`;
- round trips in both directions against upstream Node v1.0.0-beta.15 and upstream Node v0.17.4.

All 11 end-to-end validation groups passed.

## Benchmark

Benchmark setup:

- Same Linux machine, 4 visible CPU cores, shared/noisy environment.
- Rust binary: release build with thin LTO.
- Upstream comparison: npm package `json-server` v1.0.0-beta.15 running on Node.js v24.22.1.
- Database: generated JSON file with 10,000 post records (940,720 bytes).
- Query: `/posts?views:gt=5000&_sort=-views&_page=3&_per_page=25`.
- GET measurement: sequential requests with Python `requests` keep-alive sessions, 8 alternating chunks of 50 requests per implementation after warmup (400 measured requests per implementation).
- Startup measurement: 9 alternating cold starts per implementation, timing until the TCP listener accepted connections.

| Metric | Rust port | upstream Node v1 | comparative result |
| --- | ---: | ---: | --- |
| Cold startup median | 121.42 ms | 525.56 ms | Rust about 4.3x faster |
| Cold startup mean | 167.93 ms | 486.03 ms | Rust about 2.9x faster |
| Filtered+sorted+paginated GET median | 5.49 ms/request | 16.39 ms/request | Rust about 3.0x faster |
| Filtered+sorted+paginated GET mean | 14.88 ms/request | 32.13 ms/request | Rust about 2.2x faster |
| GET 95th percentile | 66.73 ms | 81.08 ms | Rust lower, with substantial shared-host noise |

Size comparison:

| Artifact | Size |
| --- | ---: |
| Rust `target/release/json-server` | 2,784,768 bytes (about 2.66 MiB) |
| upstream `json-server` npm package files | 38,986 bytes |
| upstream npm dependency tree (`node_modules`, apparent file bytes) | 2,636,935 bytes (about 2.51 MiB) |
| Node.js runtime used by upstream on this machine | 126,879,696 bytes (about 121.0 MiB) |

The size comparison is inherently imperfect because upstream json-server is a JavaScript package rather than a standalone binary. The Rust binary is larger than the upstream package alone and slightly larger than its apparent npm dependency tree, but much smaller than package plus the Node.js runtime. No benchmark category measured a throughput or startup regression for the Rust port; latency tails were noisy on the shared host and are reported above rather than hidden.

## Development

Useful commands:

```bash
cargo fmt --manifest-path rust/Cargo.toml
cargo clippy --manifest-path rust/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path rust/Cargo.toml
cargo build --release --manifest-path rust/Cargo.toml
```

The conversion layout is retained under `rust/src/` where reasonable. `serde_json` with ordered maps is used for JSON compatibility, `clap` for the CLI, `tiny_http` for the small HTTP server, `json5` for JSON5 input, `regex` for v0 `_like` filters, and `socket2` to configure TCP listeners. The JavaScript `inflection` dependency was replaced with the small local implementation described above.

## Attribution and license

This project is a Rust port of [typicode/json-server](https://github.com/typicode/json-server). Upstream json-server is MIT-licensed; the original `LICENSE` file is unchanged, and this port is distributed under the same MIT license. Please consult the [upstream project](https://github.com/typicode/json-server) for the TypeScript implementation, documentation, and sponsorship information.
