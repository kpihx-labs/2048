# 2048

A colorful, responsive 2048 game with one shared Rust backend for the terminal and the browser, backed by a single SQLite database.

This repository is a GPLv3 fork of [Ken VanDine's terminal-2048](https://github.com/kenvandine/terminal-2048). The original game logic, movement tests, license, and authorship remain preserved.

## Install

```bash
cargo install --path . --locked
2048
```

For the browser frontend:

```bash
make web
```

Requires the `wasm32-unknown-unknown` Rust target, `wasm-bindgen-cli`, and Python 3.10+. The server binds to loopback on a free port and prints its URL.

## Play

See [`PLAY.md`](PLAY.md) in French for launch commands, save/resume, leaderboard, and undo.

Terminal controls: `W/A/D` / arrows to move, `Backspace` to undo, `s` to save, `p` for saved parties, `l` (or `c`) for the leaderboard, `r` for a new game, `q` to quit. Letter commands are case-insensitive and require only a single key press.

A new game stays in memory until you save it or reach 2048 or game over. Once retained, later moves and undo history are saved and can be resumed in either interface. Existing saved games remain available; their earlier undo history cannot be recovered if it was never stored.

CLI options have short forms: `-l` / `--layout`, `-w` / `--tile-width`, `-t` / `--tile-height`, `-c` / `--clear`, `-h` / `--help`, and `-V` / `--version`. `--clear-database` remains an alias for `--clear`; clearing deletes saved games and scores.

The terminal uses the background reported by `COLORFGBG` for its palette. Set `PI_UI_THEME=dark` for Obsidienne or `PI_UI_THEME=light` for Brume. Layout presets remain available through `--layout auto|compact|balanced|large|manual`.

## Shared backend

- Engine: `src/game/core.rs` (4x4 slide, merge, spawn, win/game-over) and `src/game/session.rs` (undo, save/resume, party state), compiled to native and `wasm32`.
- Storage: `src/game/storage.rs` (native) accessed by the terminal and the web server through the Rust storage bridge, using `$XDG_DATA_HOME/2048/2048.sqlite3`.
- Frontends: `src/game/ui.rs` for the terminal and `web/app.js` for the browser.

See [`CONTRACT.md`](CONTRACT.md) for the full rules and schema.

## Development

```bash
make check
```

`make check` runs formatting, Clippy, unit and integration tests, release build, CLI smoke checks, WASM clippy, the web build, and JS syntax validation.

## License and provenance

GNU GPL v3 or later. See [`LICENSE`](LICENSE). This fork preserves the upstream license, commit history, and attribution.
