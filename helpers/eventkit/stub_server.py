#!/usr/bin/env python3
"""Minimal EventKit helper stub — protocol compatible, no Apple APIs."""

from __future__ import annotations

import json
import uuid
from http.server import BaseHTTPRequestHandler, HTTPServer


class Handler(BaseHTTPRequestHandler):
    def _json(self, code: int, payload: dict) -> None:
        body = json.dumps(payload).encode("utf-8")
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self) -> None:  # noqa: N802
        if self.path.rstrip("/") == "/health":
            self._json(200, {"ok": True, "service": "eventkit-stub"})
        else:
            self._json(404, {"error": "not found"})

    def do_POST(self) -> None:  # noqa: N802
        if self.path.rstrip("/") != "/v1/create":
            self._json(404, {"error": "not found"})
            return
        length = int(self.headers.get("Content-Length", "0"))
        raw = self.rfile.read(length)
        try:
            data = json.loads(raw.decode("utf-8") or "{}")
        except json.JSONDecodeError:
            self._json(400, {"error": "invalid json"})
            return
        item_id = f"stub-{uuid.uuid4().hex[:12]}"
        print(f"[eventkit-stub] create {data.get('kind')}: {data.get('title')} -> {item_id}")
        self._json(200, {"id": item_id, "stub": True})

    def log_message(self, fmt: str, *args) -> None:  # noqa: A003
        print("%s - %s" % (self.address_string(), fmt % args))


if __name__ == "__main__":
    host, port = "0.0.0.0", 8787
    print(f"EventKit stub listening on http://{host}:{port}")
    HTTPServer((host, port), Handler).serve_forever()
