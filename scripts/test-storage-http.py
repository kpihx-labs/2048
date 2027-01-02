#!/usr/bin/env python3
"""Exercise the web API against an isolated SQLite database."""
import json
import subprocess
import tempfile
import urllib.error
import urllib.request


with tempfile.TemporaryDirectory() as directory:
    server = subprocess.Popen(
        ["python3", "scripts/serve-web.py", "--data-dir", directory],
        stdout=subprocess.PIPE, text=True,
    )
    try:
        base = server.stdout.readline().strip()
        assert base.startswith("http://"), "server did not start"

        def request(path, payload=None):
            data = None if payload is None else json.dumps(payload).encode()
            headers = {} if data is None else {"Content-Type": "application/json", "Origin": base.rstrip("/")}
            with urllib.request.urlopen(urllib.request.Request(base + path, data=data, headers=headers)) as response:
                return json.load(response)

        party = {"player_name": None, "status": "in_progress", "score": 0,
                 "max_tile": 2, "moves": 0, "duration_seconds": 0, "save_requested": True,
                 "board_state": [[2, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0]]}
        saved = request("api/parties", party)
        assert saved["player_name"] is None
        assert request(f"api/parties/{saved['id']}") == saved
        saved.update(player_name="Élodie Test", score=4, moves=1)
        saved["board_state"] = json.loads(saved["board_state"])
        updated = request("api/parties/update", saved)
        assert updated["played_at"] == saved["played_at"]
        assert request("api/parties/name/%C3%89lodie%20Test/")[0] == updated
        assert request("api/parties/active")[0] == updated
        saved.update(status="finished")
        finished = request("api/parties/update", saved)
        assert request("api/leaderboard")[0] == finished
        assert request("api/parties/name/%C3%89lodie%20Test/")[0] == finished
        assert request("api/parties/resumable")[0] == finished
        try:
            request("api/parties/999999")
            raise AssertionError("missing party should return 404")
        except urllib.error.HTTPError as error:
            assert error.code == 404
        print("isolated HTTP storage scenarios passed")
    finally:
        server.terminate()
        server.wait(timeout=10)
