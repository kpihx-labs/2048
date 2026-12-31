#!/usr/bin/env python3
"""Serve the WASM game on loopback and persist records across port changes."""

import argparse
import errno
from contextlib import closing
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import mimetypes
import os
from pathlib import Path
import re
import signal
import sqlite3
from urllib.parse import urlsplit


WEB_ROOT = Path(__file__).resolve().parents[1] / "target/web"
STATS = {"score": 0, "tile": 0, "moves": None, "milliseconds": None}
RECORD_PATH = re.compile(r"/records/([a-zA-Z0-9_-]{1,100})")
ASSET_PATH = re.compile(r"/[a-zA-Z0-9_.-]+")
MAX_SAFE_INTEGER = 2**53 - 1


def data_directory():
    if os.name == "nt":
        return Path(os.environ.get("LOCALAPPDATA") or Path.home()) / "terminal-2048"
    xdg = os.environ.get("XDG_DATA_HOME")
    return Path(xdg or Path.home() / ".local/share") / "terminal-2048"


def validate_stats(value):
    if not isinstance(value, dict) or value.keys() != STATS.keys():
        raise ValueError("Expected 2048 records.")
    for key, number in value.items():
        if number is None and STATS[key] is None:
            continue
        if type(number) is not int or not 0 <= number <= MAX_SAFE_INTEGER:
            raise ValueError("Expected a nonnegative integer record.")
    return value


def update_records(path, scope, attempt=None):
    if attempt is None and not path.is_file():
        return STATS
    path.parent.mkdir(parents=True, exist_ok=True)
    with closing(sqlite3.connect(path, timeout=2)) as database, database:
        if attempt is not None:
            database.execute("BEGIN IMMEDIATE")
        database.execute("""
            CREATE TABLE IF NOT EXISTS records
            (scope TEXT PRIMARY KEY, score INTEGER, tile INTEGER, moves INTEGER, milliseconds INTEGER)
        """)
        row = database.execute(
            "SELECT score, tile, moves, milliseconds FROM records WHERE scope = ?", (scope,)
        ).fetchone()
        result = dict(zip(STATS, row)) if row else STATS.copy()
        if attempt is not None:
            for field in ("score", "tile"):
                result[field] = max(result[field], attempt[field])
            for field in ("moves", "milliseconds"):
                if attempt[field] is not None:
                    result[field] = min(result[field], attempt[field]) if result[field] is not None else attempt[field]
            database.execute(
                "INSERT OR REPLACE INTO records VALUES (?, ?, ?, ?, ?)",
                (scope, *result.values()),
            )
        return result


class GameHandler(BaseHTTPRequestHandler):
    def setup(self):
        super().setup()
        self.connection.settimeout(3)

    def send_content(self, content, mime):
        self.send_response(HTTPStatus.OK)
        self.send_header("Content-Type", mime)
        self.send_header("Content-Length", str(len(content)))
        self.send_header("Cache-Control", "no-store")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(content)

    def local_host(self):
        port = self.server.server_port
        return self.headers.get("Host") in (f"127.0.0.1:{port}", f"localhost:{port}")

    def records(self, scope, attempt=None):
        try:
            stats = update_records(self.server.database_path, scope, attempt)
        except (OSError, sqlite3.Error) as error:
            self.log_error("Record storage failed: %s", error)
            self.send_error(HTTPStatus.SERVICE_UNAVAILABLE)
            return
        self.send_content(json.dumps(stats).encode(), "application/json")

    def do_GET(self):
        if not self.local_host():
            self.send_error(HTTPStatus.FORBIDDEN)
            return
        path = urlsplit(self.path).path
        if match := RECORD_PATH.fullmatch(path):
            self.records(match[1])
            return
        if path == "/config.json":
            self.send_content(self.server.configuration, "application/json")
            return
        if path == "/":
            path = "/index.html"
        if not ASSET_PATH.fullmatch(path):
            self.send_error(HTTPStatus.NOT_FOUND)
            return
        asset = WEB_ROOT / path[1:]
        if not asset.is_file():
            self.send_error(HTTPStatus.NOT_FOUND)
            return
        mime = mimetypes.guess_type(asset.name)[0] or "application/octet-stream"
        if asset.suffix == ".wasm":
            mime = "application/wasm"
        self.send_content(asset.read_bytes(), mime)

    do_HEAD = do_GET

    def do_POST(self):
        match = RECORD_PATH.fullmatch(self.path)
        if not match:
            self.send_error(HTTPStatus.NOT_FOUND)
            return
        if not self.local_host() or self.headers.get("Origin") != f"http://{self.headers.get('Host')}":
            self.send_error(HTTPStatus.FORBIDDEN)
            return
        if self.headers.get_content_type() != "application/json":
            self.send_error(HTTPStatus.UNSUPPORTED_MEDIA_TYPE)
            return
        try:
            length = int(self.headers.get("Content-Length", 0))
            if not 0 < length <= 2048:
                raise ValueError("Record payload must be at most 2048 bytes.")
            attempt = validate_stats(json.loads(self.rfile.read(length)))
        except (ValueError, TimeoutError):
            self.send_error(HTTPStatus.BAD_REQUEST)
            return
        self.records(match[1], attempt)


class GameServer(ThreadingHTTPServer):
    daemon_threads = False
    timeout = 0.25


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--port", type=int, default=0, help="Local port (default: an available port)")
    parser.add_argument("--config", type=Path, default=WEB_ROOT / "config.json", help="Configuration JSON")
    parser.add_argument("--data-dir", type=Path, default=data_directory(), help="Persistent record directory")
    args = parser.parse_args()
    if not 0 <= args.port <= 65535:
        parser.error("--port must be in 0..65535")
    if not (WEB_ROOT / "engine_bg.wasm").is_file():
        parser.error("Web build missing. Run make web first.")
    try:
        configuration = args.config.read_bytes()
        json.loads(configuration)
    except (OSError, ValueError) as error:
        parser.error(f"Cannot load {args.config}: {error}")

    stopped = False

    def stop(_signal, _frame):
        nonlocal stopped
        stopped = True

    for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
        signal.signal(sig, stop)
    try:
        server = GameServer(("127.0.0.1", args.port), GameHandler)
    except OSError as error:
        if error.errno != errno.EADDRINUSE or not args.port:
            raise
        server = GameServer(("127.0.0.1", 0), GameHandler)
    with server:
        server.configuration = configuration
        server.database_path = args.data_dir / "web-records.sqlite3"
        print(f"http://127.0.0.1:{server.server_port}/", flush=True)
        while not stopped:
            server.handle_request()


if __name__ == "__main__":
    main()
