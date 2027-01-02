#!/usr/bin/env python3
"""Exercise the actual terminal UI with a disposable HOME and SQLite database."""
import fcntl
import json
import os
import pty
import select
import sqlite3
import struct
import subprocess
import tempfile
import termios
import threading
import time
from pathlib import Path


def wait_for(predicate, description, timeout=8):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        value = predicate()
        if value:
            return value
        time.sleep(0.03)
    raise AssertionError(f"Timed out: {description}")


class Terminal:
    def __init__(self, directory):
        self.master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 48, 140, 0, 0))
        env = dict(os.environ, HOME=directory, XDG_DATA_HOME=directory, TERM="xterm-256color")
        self.process = subprocess.Popen(["target/debug/2048"], stdin=slave, stdout=slave, stderr=slave, env=env)
        os.close(slave)
        self.output = b""
        self.lock = threading.Lock()
        self.reader = threading.Thread(target=self._read_output, daemon=True)
        self.reader.start()

    def _read_output(self):
        while self.process.poll() is None:
            if select.select([self.master], [], [], 0.1)[0]:
                try:
                    chunk = os.read(self.master, 65536)
                except OSError:
                    return
                with self.lock:
                    self.output += chunk

    def expect(self, text):
        target = text.encode()
        def find():
            with self.lock:
                index = self.output.find(target)
                if index >= 0:
                    self.output = self.output[index + len(target):]
                    return True
            if self.process.poll() is not None:
                raise AssertionError(f"Terminal exited early ({self.process.returncode}): {self.output[-2000:]!r}")
            return False
        wait_for(find, text)

    def send(self, value):
        os.write(self.master, value.encode())

    def close(self):
        if self.process.poll() is None:
            self.process.terminate()
        self.process.wait(timeout=5)
        self.reader.join(timeout=1)
        os.close(self.master)


with tempfile.TemporaryDirectory(prefix="2048-pty-") as temp:
    db_path = Path(temp) / "2048" / "2048.sqlite3"

    def rows():
        if not db_path.exists():
            return []
        try:
            with sqlite3.connect(db_path) as db:
                return db.execute("SELECT id,player_name,status,score,moves,board_state FROM PARTIES ORDER BY id").fetchall()
        except sqlite3.OperationalError:
            return []

    terminal = Terminal(temp)
    try:
        terminal.expect("Press any key to start")
        terminal.send("\n")
        terminal.expect("Arrows/WAD move")
        terminal.send("adw")
        time.sleep(0.3)
        assert rows() == [], "unsaved game was persisted"
        terminal.send("s")
        terminal.expect("Enter your name to save:")
        terminal.send("Jacques\r")
        wait_for(lambda: len(rows()) == 1 and rows()[0][1] == "Jacques", "named save, including q")
        original = rows()[0]
        assert original[4] >= 2
        terminal.send("r")
        time.sleep(0.2)
        assert len(rows()) == 1
        terminal.send("p")
        terminal.expect("SAVED PARTIES")
        terminal.send("\r")
        time.sleep(0.2)
        terminal.send("\x7f\x7f")
        wait_for(lambda: rows()[0][4] <= original[4] - 2, "two undo steps after resume")
        undone = rows()[0][4]
        terminal.send("adw")
        wait_for(lambda: rows()[0][4] > undone, "move in the resumed named game")
        resumed_board = rows()[0][5]
        terminal.send("s")
        time.sleep(0.2)
        assert rows()[0][1] == "Jacques"
        assert len(rows()) == 1
        terminal.send("q")
        assert terminal.process.wait(timeout=5) == 0
        assert rows()[0][4] > undone
    finally:
        terminal.close()

    # A full board with exactly one merge becomes game over after moving left.
    board = [[2, 2, 8, 16], [8, 16, 32, 64], [16, 32, 64, 128], [32, 64, 128, 256]]
    with sqlite3.connect(db_path) as db:
        cursor = db.execute("INSERT INTO PARTIES (player_name,status,score,max_tile,moves,duration_seconds,board_state,played_at,source) VALUES (NULL,'in_progress',0,256,1,0,?,'9999-01-01','terminal')", (json.dumps(board),))
        seeded_id = cursor.lastrowid
    terminal = Terminal(temp)
    try:
        terminal.expect("Press any key to start")
        terminal.send("\r")
        time.sleep(0.2)
        assert len(rows()) == 2
        terminal.send("p")
        terminal.expect("SAVED PARTIES")
        terminal.send("\r")
        time.sleep(0.2)
        terminal.send("a")
        terminal.expect("Enter your name to save:")
        terminal.send("Zoé\r")
        terminal.expect("GAME OVER")
        finished = wait_for(lambda: next((row for row in rows() if row[0] == seeded_id and row[2] == "finished" and row[1] == "Zoé"), None), "finished named game")
        assert finished[3] == 4
        moves_before = rows()[0][4]
        terminal.send("p")
        terminal.expect("SAVED PARTIES")
        terminal.send("\x1b[B\r")
        time.sleep(0.2)
        terminal.send("daw")
        wait_for(lambda: rows()[0][4] > moves_before, "play after resuming from game over")
        terminal.send("r")
        time.sleep(0.2)
        assert len(rows()) == 2
        terminal.send("q")
        assert terminal.process.wait(timeout=5) == 0
    finally:
        terminal.close()

    # Check both direct actions on the game-over overlay with a named dead board.
    dead_board = [[2, 4, 2, 4], [4, 2, 4, 2], [2, 4, 2, 4], [4, 2, 4, 2]]
    for action in ("q", "r"):
        with sqlite3.connect(db_path) as db:
            db.execute("INSERT INTO PARTIES (player_name,status,score,max_tile,moves,duration_seconds,board_state,played_at,source) VALUES ('Test','in_progress',12,4,4,0,?,'9999-12-31','terminal')", (json.dumps(dead_board),))
        count = len(rows())
        terminal = Terminal(temp)
        try:
            terminal.expect("Press any key to start")
            terminal.send("\r")
            time.sleep(0.2)
            assert len(rows()) == count
            terminal.send("p")
            terminal.expect("SAVED PARTIES")
            terminal.send("\r")
            terminal.expect("GAME OVER")
            terminal.send(action)
            if action == "r":
                time.sleep(0.2)
                assert len(rows()) == count
                terminal.send("q")
            assert terminal.process.wait(timeout=5) == 0
        finally:
            terminal.close()
    print("terminal PTY: new game, named save, resume, restart, quit, game over, resume and game-over actions passed")
