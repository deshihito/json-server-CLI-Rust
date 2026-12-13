#!/usr/bin/env python3
"""Differential HTTP audit for the Rust port against upstream json-server.

The harness starts upstream and Rust servers with identical temporary databases,
sends identical request sequences, and compares status, selected compatibility
headers, exact response bytes (after canonicalizing random ids/ports), and
semantically decoded JSON. It intentionally uses only Python's standard library.
"""

from __future__ import annotations

import argparse
import copy
import http.client
import json
import os
import re
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time
import urllib.parse
from dataclasses import dataclass
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
RUST_BIN = Path(
    os.environ.get("RUST_BIN", str(ROOT / "rust" / "target" / "debug" / "json-server"))
)
UPSTREAM_V1 = os.environ.get(
    "UPSTREAM_V1", "/tmp/jsaudit/v1/node_modules/.bin/json-server"
)
UPSTREAM_V0 = os.environ.get(
    "UPSTREAM_V0", "/tmp/jsaudit/v0/node_modules/.bin/json-server"
)

IMPORTANT_HEADERS = {
    "content-type",
    "content-length",
    "access-control-allow-origin",
    "access-control-allow-methods",
    "access-control-allow-headers",
    "access-control-allow-credentials",
    "access-control-expose-headers",
    "vary",
    "cache-control",
    "pragma",
    "expires",
    "x-content-type-options",
    "x-total-count",
    "link",
    "location",
}

GENERATED_V1_ID = re.compile(r"^[A-Za-z0-9_-]{11}$")
GENERATED_V0_ID = re.compile(r"^[A-Za-z0-9_-]{7}$")


def fixture_data() -> dict[str, Any]:
    posts = []
    titles = [
        "alpha post",
        "Beta title",
        "gamma post",
        "delta entry",
        "epsilon post",
        "zeta title",
        "eta post",
        "theta entry",
        "iota post",
        "kappa title",
        "lambda post",
        "mu entry",
    ]
    for index in range(1, 13):
        posts.append(
            {
                "id": index,
                "title": titles[index - 1],
                "views": index * 37,
                "published": index % 2 == 0,
                "author": {"name": "typicode" if index % 3 else "other"},
                "tags": ["red", "blue"] if index % 2 else ["green"],
                "userId": 1 if index % 2 else 2,
            }
        )
    return {
        "posts": posts,
        "users": [
            {"id": 1, "name": "typicode", "active": True},
            {"id": 2, "name": "other", "active": False},
        ],
        "comments": [
            {"id": 1, "postId": 1, "userId": 1, "text": "first alpha comment", "published": True},
            {"id": 2, "postId": 1, "userId": 2, "text": "second beta comment", "published": False},
            {"id": 3, "postId": 2, "userId": 1, "text": "third gamma comment", "published": True},
            {"id": 4, "postId": 3, "userId": 2, "text": "fourth delta comment", "published": False},
        ],
        "profile": {"name": "typicode", "settings": {"theme": "dark"}},
        "empty": [],
    }


def write_fixture(directory: Path, data: dict[str, Any], filename: str = "db.json") -> Path:
    path = directory / filename
    text = json.dumps(data, indent=2) + "\n"
    if filename.endswith(".json5"):
        # Exercise JSON5-only input rather than merely JSON with a .json5 name.
        head, sep, tail = text.rpartition("\n}")
        text = "// json5 fixture comment\n" + head + ",\n}" + tail
    path.write_text(text, encoding="utf-8")
    return path


def free_port() -> int:
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return int(sock.getsockname()[1])


@dataclass
class ResponseCapture:
    status: int
    headers: list[tuple[str, str]]
    body: bytes
    error: str | None = None
    elapsed_ms: float = 0.0


@dataclass
class Server:
    name: str
    command: list[str]
    cwd: Path
    port: int
    process: subprocess.Popen[bytes] | None = None

    def start(self) -> None:
        self.process = subprocess.Popen(
            self.command,
            cwd=self.cwd,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            stdin=subprocess.DEVNULL,
            start_new_session=True,
        )
        deadline = time.time() + 8
        while time.time() < deadline:
            if self.process.poll() is not None:
                raise RuntimeError(f"{self.name} exited with {self.process.returncode}")
            try:
                conn = http.client.HTTPConnection("127.0.0.1", self.port, timeout=0.25)
                conn.request("GET", "/db")
                response = conn.getresponse()
                response.read()
                conn.close()
                return
            except OSError:
                time.sleep(0.05)
        raise RuntimeError(f"{self.name} did not start on port {self.port}")

    def stop(self) -> None:
        if not self.process or self.process.poll() is not None:
            return
        try:
            os.killpg(self.process.pid, signal.SIGTERM)
            self.process.wait(timeout=2)
        except Exception:
            try:
                os.killpg(self.process.pid, signal.SIGKILL)
            except Exception:
                pass
            try:
                self.process.wait(timeout=1)
            except Exception:
                pass


def make_server(
    name: str,
    generation: str,
    implementation: str,
    cwd: Path,
    extra: list[str],
    fixture_name: str = "db.json",
) -> Server:
    port = free_port()
    db = cwd / fixture_name
    if implementation == "rust":
        command = [
            str(RUST_BIN),
            "--host",
            "127.0.0.1",
            "--port",
            str(port),
            "--compat",
            generation,
            *extra,
            str(db),
        ]
    elif generation == "v1":
        command = [
            UPSTREAM_V1,
            "--host",
            "127.0.0.1",
            "--port",
            str(port),
            *extra,
            str(db),
        ]
    else:
        command = [
            UPSTREAM_V0,
            "-H",
            "127.0.0.1",
            "--port",
            str(port),
            "--quiet",
            *extra,
            str(db),
        ]
    return Server(name=name, command=command, cwd=cwd, port=port)


def perform_request(server: Server, case: dict[str, Any]) -> ResponseCapture:
    body = case.get("body")
    if isinstance(body, (dict, list)):
        body = json.dumps(body, separators=(",", ":")).encode()
    elif isinstance(body, str):
        body = body.encode()
    headers = dict(case.get("headers", {}))
    try:
        started = time.perf_counter()
        conn = http.client.HTTPConnection("127.0.0.1", server.port, timeout=4)
        conn.request(case.get("method", "GET"), case["path"], body=body, headers=headers)
        response = conn.getresponse()
        raw = response.read()
        headers_out = [(key.lower(), value) for key, value in response.getheaders()]
        conn.close()
        elapsed_ms = (time.perf_counter() - started) * 1000
        return ResponseCapture(response.status, headers_out, raw, elapsed_ms=elapsed_ms)
    except Exception as error:  # keep auditing after a server-side failure
        return ResponseCapture(0, [], b"", error=str(error))


def canonicalize_value(value: Any, generated_ids: bool) -> Any:
    if isinstance(value, dict):
        out = {}
        for key, item in value.items():
            if generated_ids and key == "id" and isinstance(item, str):
                if GENERATED_V1_ID.fullmatch(item):
                    out[key] = "<GENERATED_V1_ID>"
                    continue
                if GENERATED_V0_ID.fullmatch(item):
                    out[key] = "<GENERATED_V0_ID>"
                    continue
            out[key] = canonicalize_value(item, generated_ids)
        return out
    if isinstance(value, list):
        return [canonicalize_value(item, generated_ids) for item in value]
    return value


def canonicalize_raw_body(text: str) -> str:
    # Node stack frames contain installation-specific absolute paths. Keep the
    # portable first error line/template and normalize the non-portable frames.
    text = re.sub(r"<br> &nbsp; &nbsp;at .*?</pre>", "</pre>", text, flags=re.DOTALL)
    text = re.sub(r"\n    at .*", "", text, flags=re.DOTALL)

    # Random ids are the only intentionally nondeterministic response bytes.
    # Restrict replacement to JSON string values to avoid canonicalizing real
    # words such as the `nosniff` header value.
    text = re.sub(
        r'(\"id\":\s*\")[A-Za-z0-9_-]{11}(\")',
        r"\1<GENERATED_V1_ID>\2",
        text,
    )
    text = re.sub(
        r'(\"id\":\s*\")[A-Za-z0-9_-]{7}(\")',
        r"\1<GENERATED_V0_ID>\2",
        text,
    )
    return text


def body_comparison(body: bytes, generated_ids: bool) -> tuple[Any, bytes]:
    text = body.decode("utf-8", "replace")
    canonical_raw = canonicalize_raw_body(text) if generated_ids else text
    try:
        parsed = json.loads(body)
        semantic = canonicalize_value(parsed, generated_ids)
        return semantic, canonical_raw.encode()
    except Exception:
        return None, canonical_raw.encode()


def normalize_header_value(name: str, value: str, ports: tuple[int, int]) -> str:
    for port in ports:
        value = value.replace(f"127.0.0.1:{port}", "127.0.0.1:<PORT>")
        value = value.replace(f"localhost:{port}", "localhost:<PORT>")
    if name == "location":
        value = re.sub(r"/[A-Za-z0-9_-]{11}$", "/<GENERATED_V1_ID>", value)
        value = re.sub(r"/[A-Za-z0-9_-]{7}$", "/<GENERATED_V0_ID>", value)
    if name == "link":
        value = re.sub(r"page=\d+", "page=<N>", value) if "page=<N>" in value else value
    return value


def compare_responses(
    upstream: ResponseCapture,
    rust: ResponseCapture,
    ports: tuple[int, int],
) -> dict[str, Any]:
    differences: list[str] = []
    details: dict[str, Any] = {}
    if upstream.status != rust.status:
        differences.append("status")
        details["status"] = [upstream.status, rust.status]

    def selected(headers: list[tuple[str, str]]) -> dict[str, list[str]]:
        out: dict[str, list[str]] = {}
        for name, value in headers:
            if name in IMPORTANT_HEADERS:
                out.setdefault(name, []).append(normalize_header_value(name, value, ports))
        return out

    upstream_headers = selected(upstream.headers)
    rust_headers = selected(rust.headers)
    if upstream.status >= 400 or rust.status >= 400:
        # Upstream uses chunked framing for several error paths while tiny_http
        # calculates a length. Framing is not part of the compatibility surface;
        # status, content type, and portable body shape are checked separately.
        upstream_headers.pop("content-length", None)
        rust_headers.pop("content-length", None)
    if upstream_headers != rust_headers:
        differences.append("headers")
        details["headers"] = {
            "upstream": upstream_headers,
            "rust": rust_headers,
        }

    upstream_json, upstream_canonical = body_comparison(upstream.body, generated_ids=True)
    rust_json, rust_canonical = body_comparison(rust.body, generated_ids=True)
    if upstream_canonical != rust_canonical:
        if upstream_json is not None and rust_json is not None and upstream_json == rust_json:
            differences.append("body-exact")
        else:
            differences.append("body")
        details["body"] = {
            "upstream": upstream.body.decode("utf-8", "replace")[:1000],
            "rust": rust.body.decode("utf-8", "replace")[:1000],
        }

    if upstream.error or rust.error:
        differences.append("transport")
        details["transport"] = [upstream.error, rust.error]

    return {"match": not differences, "differences": differences, "details": details}


COMMON_READ_CASES = [
    {"name": "collection list", "path": "/posts"},
    {"name": "collection trailing slash", "path": "/posts/"},
    {"name": "item by id", "path": "/posts/1"},
    {"name": "missing item", "path": "/posts/999"},
    {"name": "missing collection", "path": "/missing"},
    {"name": "singular object", "path": "/profile"},
    {"name": "singular object item path", "path": "/profile/1"},
    {"name": "empty collection", "path": "/empty"},
    {"name": "db dump", "path": "/db"},
    {"name": "root", "path": "/"},
    {"name": "head collection", "method": "HEAD", "path": "/posts"},
    {"name": "cors simple origin", "path": "/posts", "headers": {"Origin": "https://example.test"}},
    {
        "name": "cors preflight",
        "method": "OPTIONS",
        "path": "/posts",
        "headers": {
            "Origin": "https://example.test",
            "Access-Control-Request-Method": "POST",
            "Access-Control-Request-Headers": "content-type,x-test",
        },
    },
]

V1_QUERY_CASES = [
    {"name": "v1 gt", "path": "/posts?views:gt=200"},
    {"name": "v1 gte", "path": "/posts?views:gte=222"},
    {"name": "v1 lt", "path": "/posts?views:lt=100"},
    {"name": "v1 lte", "path": "/posts?views:lte=74"},
    {"name": "v1 eq", "path": "/posts?title:eq=alpha%20post"},
    {"name": "v1 ne", "path": "/posts?title:ne=alpha%20post"},
    {"name": "v1 in", "path": "/posts?id:in=1,3,5"},
    {"name": "v1 contains", "path": "/posts?title:contains=post"},
    {"name": "v1 startsWith", "path": "/posts?title:startsWith=alpha"},
    {"name": "v1 endsWith", "path": "/posts?title:endsWith=entry"},
    {"name": "v1 nested field", "path": "/posts?author.name:eq=typicode"},
    {"name": "v1 array contains", "path": "/posts?tags:contains=red"},
    {"name": "v1 underscore operator", "path": "/posts?views_gte=222"},
    {"name": "v1 direct equality", "path": "/posts?published=true"},
    {
        "name": "v1 where json",
        "path": "/posts?_where=" + urllib.parse.quote('{"views":{"gte":222},"author":{"name":{"eq":"typicode"}}}', safe=""),
    },
    {
        "name": "v1 where or",
        "path": "/posts?_where=" + urllib.parse.quote('{"or":[{"views":{"lt":50}},{"views":{"gt":400}}]}', safe=""),
    },
    {"name": "v1 sort desc", "path": "/posts?_sort=-views"},
    {"name": "v1 sort multi", "path": "/posts?_sort=author.name,-views"},
    {"name": "v1 page", "path": "/posts?_page=2&_per_page=5"},
    {"name": "v1 page out of range", "path": "/posts?_page=99&_per_page=5"},
    {"name": "v1 page zero", "path": "/posts?_page=0&_per_page=5"},
    {"name": "v1 empty page", "path": "/empty?_page=1&_per_page=5"},
    {"name": "v1 embed plural", "path": "/posts?_embed=comments"},
    {"name": "v1 item embed", "path": "/posts/1?_embed=comments"},
    {"name": "v1 repeated embed", "path": "/posts?_embed=comments&_embed=user"},
    {"name": "v1 nested route", "path": "/posts/1/comments"},
    {"name": "v1 v0-style suffix strict", "path": "/posts?views_gte=200"},
    {"name": "v1 v0-style q strict", "path": "/posts?q=alpha"},
]

V0_QUERY_CASES = [
    {"name": "v0 direct equality number", "path": "/posts?views=74"},
    {"name": "v0 direct equality bool", "path": "/posts?published=true"},
    {"name": "v0 nested equality", "path": "/posts?author.name=typicode"},
    {"name": "v0 array equality", "path": "/posts?tags=red"},
    {"name": "v0 repeated equality OR", "path": "/posts?id=1&id=3"},
    {"name": "v0 gte", "path": "/posts?views_gte=222"},
    {"name": "v0 lte", "path": "/posts?views_lte=111"},
    {"name": "v0 range combined", "path": "/posts?views_gte=74&views_lte=222"},
    {"name": "v0 ne repeated", "path": "/posts?id_ne=1&id_ne=2"},
    {"name": "v0 like", "path": "/posts?title_like=alpha|beta"},
    {"name": "v0 like invalid regex", "path": "/posts?title_like=["},
    {"name": "v0 full text", "path": "/posts?q=alpha"},
    {"name": "v0 full text nested", "path": "/posts?q=typicode"},
    {"name": "v0 full text false zero empty", "path": "/posts?q=false"},
    {"name": "v0 sort desc", "path": "/posts?_sort=views&_order=desc"},
    {"name": "v0 sort multi", "path": "/posts?_sort=author.name,views&_order=asc,desc"},
    {"name": "v0 v1-style sort token", "path": "/posts?_sort=-views"},
    {"name": "v0 start", "path": "/posts?_start=2"},
    {"name": "v0 end", "path": "/posts?_end=3"},
    {"name": "v0 start end", "path": "/posts?_start=2&_end=5"},
    {"name": "v0 limit", "path": "/posts?_limit=4"},
    {"name": "v0 start limit", "path": "/posts?_start=3&_limit=4"},
    {"name": "v0 page", "path": "/posts?_page=2&_limit=5"},
    {"name": "v0 page default limit", "path": "/posts?_page=2"},
    {"name": "v0 page out of range", "path": "/posts?_page=99&_limit=5"},
    {"name": "v0 page zero", "path": "/posts?_page=0&_limit=5"},
    {"name": "v0 empty page", "path": "/empty?_page=1&_limit=5"},
    {"name": "v0 embed", "path": "/posts?_embed=comments"},
    {"name": "v0 expand", "path": "/posts?_expand=user"},
    {"name": "v0 item embed expand", "path": "/posts/1?_embed=comments&_expand=user"},
    {"name": "v0 repeated embed expand", "path": "/posts?_embed=comments&_expand=user"},
    {"name": "v0 nested route", "path": "/posts/1/comments"},
    {"name": "v0 nested route query", "path": "/posts/1/comments?published=true"},
    {"name": "v0 jsonp", "path": "/posts?callback=cb"},
]

WRITE_CASES = [
    {
        "name": "post no id",
        "method": "POST",
        "path": "/posts",
        "headers": {"Content-Type": "application/json"},
        "body": {"title": "created", "views": 999},
    },
    {
        "name": "post explicit new id",
        "method": "POST",
        "path": "/posts",
        "headers": {"Content-Type": "application/json"},
        "body": {"id": 42, "title": "explicit", "views": 1},
    },
    {
        "name": "post duplicate id",
        "method": "POST",
        "path": "/posts",
        "headers": {"Content-Type": "application/json"},
        "body": {"id": 1, "title": "duplicate", "views": 2},
    },
    {
        "name": "post malformed json",
        "method": "POST",
        "path": "/posts",
        "headers": {"Content-Type": "application/json"},
        "body": "{bad json",
    },
    {
        "name": "post array json",
        "method": "POST",
        "path": "/posts",
        "headers": {"Content-Type": "application/json"},
        "body": [{"title": "array"}],
    },
    {"name": "list after array post", "path": "/posts"},
    {
        "name": "post form encoded",
        "method": "POST",
        "path": "/posts",
        "headers": {"Content-Type": "application/x-www-form-urlencoded"},
        "body": "title=form+post&views=123",
    },
    {
        "name": "put item",
        "method": "PUT",
        "path": "/posts/2",
        "headers": {"Content-Type": "application/json"},
        "body": {"id": 999, "title": "replaced", "views": 5},
    },
    {
        "name": "patch item",
        "method": "PATCH",
        "path": "/posts/3",
        "headers": {"Content-Type": "application/json"},
        "body": {"title": "patched", "id": 999},
    },
    {
        "name": "put missing item",
        "method": "PUT",
        "path": "/posts/999",
        "headers": {"Content-Type": "application/json"},
        "body": {"title": "missing"},
    },
    {
        "name": "put singular",
        "method": "PUT",
        "path": "/profile",
        "headers": {"Content-Type": "application/json"},
        "body": {"name": "replaced"},
    },
    {
        "name": "patch singular",
        "method": "PATCH",
        "path": "/profile",
        "headers": {"Content-Type": "application/json"},
        "body": {"extra": True},
    },
    {
        "name": "post singular",
        "method": "POST",
        "path": "/profile",
        "headers": {"Content-Type": "application/json"},
        "body": {"name": "post singular"},
    },
    {
        "name": "post nested route",
        "method": "POST",
        "path": "/posts/1/comments",
        "headers": {"Content-Type": "application/json"},
        "body": {"text": "nested create"},
    },
]

DELETE_CASES_V1 = [
    {"name": "v1 delete no dependent", "method": "DELETE", "path": "/posts/1"},
    {"name": "v1 comments after delete", "path": "/comments"},
    {"name": "v1 delete dependent", "method": "DELETE", "path": "/posts/2?_dependent=comments"},
    {"name": "v1 comments after dependent delete", "path": "/comments"},
    {"name": "v1 delete missing", "method": "DELETE", "path": "/posts/999"},
]

DELETE_CASES_V0 = [
    {"name": "v0 delete cascade", "method": "DELETE", "path": "/posts/1"},
    {"name": "v0 comments after cascade", "path": "/comments"},
    {"name": "v0 delete missing", "method": "DELETE", "path": "/posts/999"},
]

STATIC_CASES = [
    {"name": "static text", "path": "/static-file.txt"},
    {"name": "static nested", "path": "/nested/nested.txt"},
    {"name": "static missing", "path": "/missing-static.txt"},
    {"name": "static traversal", "path": "/../db.json"},
]

ROUTE_CASES = [
    {"name": "rewrite static", "path": "/api/posts"},
    {"name": "rewrite param", "path": "/post/2"},
    {"name": "rewrite query param", "path": "/legacy-posts?published=true"},
    {"name": "rewrite wildcard", "path": "/assets/comments"},
    {"name": "rules endpoint", "path": "/__rules"},
]


def qcases(*groups: list[dict[str, Any]]) -> list[dict[str, Any]]:
    return [case for group in groups for case in group]


def run_group(
    generation: str,
    group_name: str,
    cases: list[dict[str, Any]],
    extra_upstream: list[str] | None = None,
    extra_rust: list[str] | None = None,
    fixture_name: str = "db.json",
    static: bool = False,
    routes: dict[str, str] | None = None,
) -> dict[str, Any]:
    extra_upstream = list(extra_upstream or [])
    extra_rust = list(extra_rust or [])
    temp = Path(tempfile.mkdtemp(prefix=f"jsaudit-{generation}-{group_name}-"))
    upstream_dir = temp / "upstream"
    rust_dir = temp / "rust"
    upstream_dir.mkdir()
    rust_dir.mkdir()
    data = fixture_data()
    write_fixture(upstream_dir, data, fixture_name)
    write_fixture(rust_dir, copy.deepcopy(data), fixture_name)

    if static:
        for directory in (upstream_dir, rust_dir):
            static_dir = directory / "static"
            (static_dir / "nested").mkdir(parents=True)
            (static_dir / "static-file.txt").write_text("static hello\n", encoding="utf-8")
            (static_dir / "nested" / "nested.txt").write_text("nested hello\n", encoding="utf-8")
        extra_upstream += ["--static", "static"]
        extra_rust += ["--static", "static"]

    if routes is not None:
        for directory in (upstream_dir, rust_dir):
            (directory / "routes.json").write_text(json.dumps(routes), encoding="utf-8")
        extra_upstream += ["--routes", "routes.json"]
        extra_rust += ["--routes", "routes.json"]

    upstream = make_server(
        "upstream", generation, "upstream", upstream_dir, extra_upstream, fixture_name
    )
    rust = make_server("rust", generation, "rust", rust_dir, extra_rust, fixture_name)
    results = []
    try:
        upstream.start()
        rust.start()
        for case in cases:
            if write_update := case.get("write_update"):
                for directory in (upstream_dir, rust_dir):
                    db_path = directory / fixture_name
                    current = json.loads(db_path.read_text(encoding="utf-8"))
                    current.update(copy.deepcopy(write_update))
                    db_path.write_text(json.dumps(current, indent=2) + "\n", encoding="utf-8")
                time.sleep(float(case.get("write_wait_seconds", 1.4)))
            upstream_response = perform_request(upstream, case)
            rust_response = perform_request(rust, case)
            comparison = compare_responses(
                upstream_response, rust_response, (upstream.port, rust.port)
            )
            if minimum := case.get("min_elapsed_ms"):
                slow_enough = (
                    upstream_response.elapsed_ms >= minimum * 0.8
                    and rust_response.elapsed_ms >= minimum * 0.8
                )
                if not slow_enough:
                    comparison["match"] = False
                    comparison["differences"].append("timing")
                    comparison["details"]["timing"] = [
                        upstream_response.elapsed_ms,
                        rust_response.elapsed_ms,
                    ]
            results.append(
                {
                    "name": case["name"],
                    "method": case.get("method", "GET"),
                    "path": case["path"],
                    "upstream_elapsed_ms": round(upstream_response.elapsed_ms, 2),
                    "rust_elapsed_ms": round(rust_response.elapsed_ms, 2),
                    **comparison,
                }
            )
        # Compare final database state after mutating request sequences. This
        # catches cases where the response matches but persistence diverged.
        mutating = any(
            case.get("method", "GET") not in {"GET", "HEAD", "OPTIONS"} for case in cases
        )
        if mutating:
            try:
                upstream_db = json.loads((upstream_dir / fixture_name).read_text(encoding="utf-8"))
                rust_db = json.loads((rust_dir / fixture_name).read_text(encoding="utf-8"))
                upstream_db = canonicalize_value(upstream_db, generated_ids=True)
                rust_db = canonicalize_value(rust_db, generated_ids=True)
                db_match = upstream_db == rust_db
            except Exception as error:
                db_match = False
                results.append(
                    {
                        "name": "final database state",
                        "method": "FILE",
                        "path": fixture_name,
                        "match": False,
                        "differences": ["database-read"],
                        "details": {"error": str(error)},
                    }
                )
            else:
                results.append(
                    {
                        "name": "final database state",
                        "method": "FILE",
                        "path": fixture_name,
                        "match": db_match,
                        "differences": [] if db_match else ["database"],
                        "details": {}
                        if db_match
                        else {
                            "upstream": json.dumps(upstream_db, sort_keys=True)[:1000],
                            "rust": json.dumps(rust_db, sort_keys=True)[:1000],
                        },
                    }
                )
    finally:
        upstream.stop()
        rust.stop()
        shutil.rmtree(temp, ignore_errors=True)

    return {
        "group": group_name,
        "generation": generation,
        "total": len(results),
        "matches": sum(1 for result in results if result["match"]),
        "results": results,
    }


def audit(args: argparse.Namespace) -> dict[str, Any]:
    groups: list[tuple[str, str, list[dict[str, Any]], dict[str, Any]]] = []

    v1_reads = qcases(COMMON_READ_CASES, V1_QUERY_CASES)
    v0_reads = qcases(COMMON_READ_CASES, V0_QUERY_CASES)
    groups.extend(
        [
            ("v1", "reads", v1_reads, {}),
            ("v1", "writes", WRITE_CASES, {}),
            ("v1", "deletes", DELETE_CASES_V1, {}),
            ("v1", "static", STATIC_CASES, {"static": True}),
            (
                "v1",
                "json5",
                [{"name": "json5 collection", "path": "/posts"}, {"name": "json5 db", "path": "/db"}],
                {"fixture_name": "db.json5"},
            ),
            ("v0", "reads", v0_reads, {}),
            ("v0", "writes", WRITE_CASES, {}),
            ("v0", "deletes", DELETE_CASES_V0, {}),
            ("v0", "static", STATIC_CASES, {"static": True}),
            # v0.17.4 rejects `.json5` at startup (`Unsupported source`), so
            # there is no HTTP oracle pair for a v0 JSON5 group.
            (
                "v0",
                "read-only",
                [
                    {"name": "read-only GET", "path": "/posts/1"},
                    {
                        "name": "read-only POST",
                        "method": "POST",
                        "path": "/posts",
                        "headers": {"Content-Type": "application/json"},
                        "body": {"title": "blocked"},
                    },
                    {
                        "name": "read-only OPTIONS",
                        "method": "OPTIONS",
                        "path": "/posts",
                        "headers": {"Origin": "https://example.test"},
                    },
                ],
                {"extra_upstream": ["--read-only"], "extra_rust": ["--read-only"]},
            ),
            (
                "v0",
                "delay",
                [{"name": "delay applies", "path": "/posts/1", "min_elapsed_ms": 100}],
                {"extra_upstream": ["--delay", "120"], "extra_rust": ["--delay", "120"]},
            ),
        ]
    )
    route_rules = {
        "/api/*": "/$1",
        "/post/:id": "/posts/:id",
        "/legacy-posts?published=:published": "/posts?published=:published",
        "/assets/*": "/$1",
    }
    # `--routes` is a v0-only upstream CLI feature. v1 rejects the option at
    # startup, so there is no meaningful HTTP oracle pair for a v1 routes group.
    groups.append(("v0", "routes", ROUTE_CASES, {"routes": route_rules}))
    watch_cases = [
        {
            "name": "external write reload",
            "path": "/external/99",
            "write_update": {"external": [{"id": 99, "title": "written externally"}]},
            "write_wait_seconds": 1.6,
        }
    ]
    groups.extend(
        [
            ("v1", "watch", watch_cases, {}),
            ("v0", "watch", watch_cases, {"extra_upstream": ["--watch"]}),
        ]
    )

    all_groups = []
    for generation, name, cases, options in groups:
        if args.only and f"{generation}/{name}" not in args.only:
            continue
        print(f"running {generation}/{name}...", file=sys.stderr)
        all_groups.append(
            run_group(
                generation,
                name,
                cases,
                extra_upstream=options.get("extra_upstream"),
                extra_rust=options.get("extra_rust"),
                fixture_name=options.get("fixture_name", "db.json"),
                static=options.get("static", False),
                routes=options.get("routes"),
            )
        )

    results = [result for group in all_groups for result in group["results"]]
    return {
        "summary": {
            "groups": len(all_groups),
            "cases": len(results),
            "matches": sum(1 for result in results if result["match"]),
            "mismatches": sum(1 for result in results if not result["match"]),
        },
        "groups": all_groups,
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--output", type=Path)
    parser.add_argument("--only", action="append", help="only run generation/group")
    args = parser.parse_args()
    if not RUST_BIN.exists():
        print(f"Rust binary missing: {RUST_BIN}; run cargo build first", file=sys.stderr)
        return 2
    report = audit(args)
    output = args.output or (ROOT / "rust" / "reports" / "differential-audit.json")
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(json.dumps(report["summary"], indent=2))
    for group in report["groups"]:
        mismatches = [result for result in group["results"] if not result["match"]]
        print(f"{group['generation']}/{group['group']}: {group['matches']}/{group['total']} exact")
        for result in mismatches:
            print(f"  - {result['name']}: {', '.join(result['differences'])}")
    print(f"report: {output}")
    return 0 if report["summary"]["mismatches"] == 0 else 1


if __name__ == "__main__":
    raise SystemExit(main())
