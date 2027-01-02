#!/usr/bin/env python3
"""Serve the shared WASM 2048 frontend on loopback over the single SQLite PARTIES table."""

import argparse
import errno
from datetime import datetime
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import mimetypes
import os
from pathlib import Path
import re
import signal
import subprocess
from urllib.parse import unquote, urlsplit


WEB_ROOT = Path(__file__).resolve().parents[1] / "target/web"
ASSET_PATH = re.compile(r"/[a-zA-Z0-9_.-]+")
BRIDGE = Path(__file__).resolve().parents[1] / "target/release/storage-bridge"


def database_path():
    xdg = os.environ.get("XDG_DATA_HOME")
    base = Path(xdg) if xdg else Path.home() / ".local/share"
    return base / "2048" / "2048.sqlite3"


def storage(path, operation, **kwargs):
    result = subprocess.run(
        [str(BRIDGE), str(path)], input=json.dumps({"operation": operation, **kwargs}),
        text=True, capture_output=True, timeout=10, check=True,
    )
    return json.loads(result.stdout)


def validate_board(value):
    if not isinstance(value, list) or len(value) != 4:
        raise ValueError("board_state must be a 4x4 grid")
    for row in value:
        if not isinstance(row, list) or len(row) != 4:
            raise ValueError("board_state must be a 4x4 grid")
        for tile in row:
            if type(tile) is not int or tile < 0 or tile > 2**31 or (tile and tile & (tile - 1)):
                raise ValueError("board_state tiles must be powers of two")
    return json.dumps(value, separators=(",", ":"))


def validate_party(value, *, require_id=False):
    if not isinstance(value, dict):
        raise ValueError("Expected a party object")
    status = value.get("status")
    source = value.get("source", "web")
    if status not in ("in_progress", "finished") or source not in ("terminal", "web"):
        raise ValueError("Invalid status or source")
    name = value.get("player_name")
    if name is not None and (not isinstance(name, str) or len(name) > 64):
        raise ValueError("Invalid player_name")
    fields = {}
    for key, kind in (("score", int), ("max_tile", int), ("moves", int)):
        number = value.get(key, 0)
        if type(number) is not kind or not 0 <= number <= 2**31 - 1:
            raise ValueError(f"Invalid {key}")
        fields[key] = number
    duration = value.get("duration_seconds", 0.0)
    if type(duration) not in (int, float) or duration < 0 or duration > 1e9:
        raise ValueError("Invalid duration_seconds")
    fields["duration_seconds"] = float(duration)
    board = value.get("board_state")
    if isinstance(board, str):
        board = json.loads(board)
    fields["board_state"] = validate_board(board)
    fields["status"] = status
    fields["source"] = source
    fields["player_name"] = name
    fields["played_at"] = datetime.now().strftime("%Y-%m-%d %H:%M:%S")
    history = value.get("history", [])
    if not isinstance(history, list):
        raise ValueError("Invalid history")
    fields["history"] = history
    fields["save_requested"] = value.get("save_requested", False) is True
    if require_id:
        party_id = value.get("id")
        if type(party_id) is not int or party_id <= 0:
            raise ValueError("Invalid party id")
        fields["id"] = party_id
    return fields


class GameHandler(BaseHTTPRequestHandler):
    def setup(self):
        super().setup()
        self.connection.settimeout(3)

    def send_content(self, content, mime, code=HTTPStatus.OK):
        self.send_response(code)
        self.send_header("Content-Type", mime)
        self.send_header("Content-Length", str(len(content)))
        self.send_header("Cache-Control", "no-store")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(content)

    def send_json(self, payload, code=HTTPStatus.OK):
        self.send_content(json.dumps(payload).encode(), "application/json", code)

    def local_host(self):
        port = self.server.server_port
        return self.headers.get("Host") in (f"127.0.0.1:{port}", f"localhost:{port}")

    def storage(self, operation, **kwargs):
        return storage(self.server.database_path, operation, **kwargs)

    def do_GET(self):
        if not self.local_host():
            self.send_error(HTTPStatus.FORBIDDEN)
            return
        path = urlsplit(self.path).path
        if path == "/api/parties/resumable":
            self.send_json(self.storage("resumable"))
            return
        if path == "/api/parties/active":
            self.send_json(self.storage("active"))
            return
        if path == "/api/leaderboard":
            self.send_json(self.storage("leaderboard"))
            return
        if path.startswith("/api/parties/name/") and path != "/api/parties/name":
            name = path[len("/api/parties/name/"):]
            if name.endswith("/"):
                name = name[:-1]
                status = "in_progress"
            else:
                status = None
            name = unquote(name)
            if not name or len(name) > 64:
                self.send_error(HTTPStatus.BAD_REQUEST)
                return
            self.send_json(self.storage("name", name=name, active=bool(status)))
            return
        if path.startswith("/api/parties/"):
            raw = path[len("/api/parties/"):]
            if not raw.isdigit():
                self.send_error(HTTPStatus.BAD_REQUEST)
                return
            row = self.storage("get", id=int(raw))
            if row is None:
                self.send_error(HTTPStatus.NOT_FOUND)
                return
            self.send_json(row)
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
        path = urlsplit(self.path).path
        if path not in ("/api/parties", "/api/parties/update") or not self.local_host():
            self.send_error(HTTPStatus.FORBIDDEN)
            return
        if self.headers.get("Origin") != f"http://{self.headers.get('Host')}":
            self.send_error(HTTPStatus.FORBIDDEN)
            return
        if self.headers.get_content_type() != "application/json":
            self.send_error(HTTPStatus.UNSUPPORTED_MEDIA_TYPE)
            return
        try:
            length = int(self.headers.get("Content-Length", 0))
            if not 0 < length <= 64 * 1024 * 1024:
                raise ValueError("Party payload too large")
            fields = validate_party(json.loads(self.rfile.read(length)), require_id=path.endswith("/update"))
        except (ValueError, TimeoutError):
            self.send_error(HTTPStatus.BAD_REQUEST)
            return
        try:
            updating = "id" in fields
            if updating and self.storage("get", id=fields["id"]) is None:
                self.send_error(HTTPStatus.NOT_FOUND)
                return
            fields.setdefault("id", 0)
            self.send_json(self.storage("update" if updating else "create", party=fields))
        except (subprocess.SubprocessError, OSError) as error:
            self.log_error("Party storage failed: %s", error)
            self.send_error(HTTPStatus.SERVICE_UNAVAILABLE)


class GameServer(ThreadingHTTPServer):
    daemon_threads = False
    timeout = 0.25


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--port", type=int, default=0, help="Local port (default: an available port)")
    parser.add_argument("--data-dir", type=Path, default=None, help="Override database directory")
    args = parser.parse_args()
    if not 0 <= args.port <= 65535:
        parser.error("--port must be in 0..65535")
    if not (WEB_ROOT / "engine_bg.wasm").is_file():
        parser.error("Web build missing. Run make web first.")
    if not BRIDGE.is_file():
        parser.error("Storage backend missing. Run make web first.")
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
        server.database_path = (args.data_dir / "2048.sqlite3") if args.data_dir else database_path()
        print(f"http://127.0.0.1:{server.server_port}/", flush=True)
        while not stopped:
            server.handle_request()


if __name__ == "__main__":
    main()
