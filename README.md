# 2048

A colorful, responsive 2048 game that treats the terminal as a real interface rather than a fixed text canvas. The board grows with a tmux pane, redraws when the pane is resized, and can also use deterministic tile dimensions.

This repository is a GPLv3 fork of [Ken VanDine's terminal-2048](https://github.com/kenvandine/terminal-2048). The original game logic, score system, history, and authorship remain preserved.

## What changed in this fork

- Responsive layout fills the current terminal or tmux pane.
- Live redraw on terminal resize.
- High-quality adaptive pixel numerals powered by `tui-big-text` and its tested 8x8 font.
- Unlimited undo with full board and score history, available during play and from game over.
- Frozen game-over board with an explicit overlay and restart/undo/history/quit choices.
- Keyboard and mouse performance history with responsive final-board snapshots.
- Five layout modes: `auto`, `compact`, `balanced`, `large`, and `manual`.
- Explicit manual tile width and height.
- Native `2048` binary, independent of Snap.
- XDG-compliant score storage with migration from the legacy score file.
- Strict local formatting, Clippy, unit, integration, release-build, and CLI smoke checks through one `make check` gate.

## Install

### From this checkout

```bash
git clone git@github.com:kpihx-labs/2048.git
cd 2048
make install
```

`make install` runs the complete check suite and installs the native `2048` binary through Cargo.

### Build without installing

```bash
make build
./target/release/2048
```

## Play

```bash
2048
```

The default `auto` mode uses all safe space available in the current terminal. A `118x30` split pane, for example, produces four `28x4` tiles and a `117x21` board.

### Layout modes

```bash
2048 --layout auto
2048 --layout compact
2048 --layout balanced
2048 --layout large
2048 --layout manual --tile-width 18 --tile-height 5
```

| Mode | Behavior |
|---|---|
| `auto` | Recalculates tile dimensions from the current terminal size. |
| `compact` | Fixed `5x1` tiles for very small panes. |
| `balanced` | Fixed `11x3` tiles with centered numerals. |
| `large` | Fixed `17x5` tiles for roomy terminals. |
| `manual` | Requires both `--tile-width` and `--tile-height`. |

Run `2048 --help` for the complete CLI contract.

## Controls

| Key | Action |
|---|---|
| Arrow keys or `WASD` | Move the tiles |
| `U`, `Z`, or `Backspace` | Undo the last move (unlimited history) |
| `H` | Show high scores |
| `R` | Restart the board |
| `Q` or `Esc` | Quit |

Every valid move stores the previous board, score, and win/game-over state. Undo steps back through the entire run, including out of game over, and an empty history is a no-op. Restart clears the undo history. Ranked scores are recorded only when a finished run is committed via restart or quit, so undoing game over does not save an abandoned result.

At game over, the final position remains visible under a `GAME OVER` overlay. Press `R` or `Enter` to restart, `U` / `Z` / `Backspace` to undo the fatal move, `H` to inspect performance history, or `Q` to leave.

Inside history, use arrows, `j`/`k`, Page Up/Down, or the mouse wheel to move. Press `Enter` or click a performance to reconstruct its final board; use arrows or the wheel to browse neighboring snapshots.

## Scores

Scores live at:

```text
$XDG_DATA_HOME/2048/high-scores.json
```

When `XDG_DATA_HOME` is unset, the standard location is `$HOME/.local/share/2048/high-scores.json`. Existing `$HOME/.2048_high_scores.json` data is read and migrated without deleting the legacy file. New entries include the final board; older entries remain visible and are explicitly marked when no historical snapshot exists.

## Development

```bash
make help
make check
```

The render geometry is pure and tested independently from the terminal backend. Tests cover auto growth, split-pane dimensions, manual dimensions, minimum-size errors, CLI validation, adaptive pixel numerals from `2` through `2048`, tile row integrity, the original movement rules, and multi-step undo restoration. `make check` is the sole quality gate; no redundant remote CI duplicates it.

Maintainers finalize a version with `make release`, which checks the project and synchronizes the branch and Cargo-derived release tag to both mirrors.

## Architecture

- `src/cli.rs`: command-line contract and validation.
- `src/game/layout.rs`: terminal-to-board geometry.
- `src/game/display.rs`: adaptive plain and `tui-big-text` pixel numeral labels.
- `src/game/ui.rs`: terminal lifecycle, events, and rendering.
- `src/game/logic.rs`: 2048 movement and merge rules.
- `src/scores.rs`: score persistence and legacy migration.

The behavioral contract is specified in [`CONTRACT.md`](CONTRACT.md).

## License and provenance

GNU GPL v3 or later. See [`LICENSE`](LICENSE). This fork preserves the upstream license, commit history, and attribution.

## Web game

Run `make serve` to build the browser game and print its URL. The server binds to
loopback on a free port by default and closes on SIGINT, SIGTERM, or SIGHUP. If the requested port is occupied, open the fallback URL printed by the launcher. Building
requires the `wasm32-unknown-unknown` Rust target and `wasm-bindgen-cli` matching
the version in `Cargo.lock`. Serving requires Python 3.10+ and uses its standard
library. `make web` assembles a static build in `target/web`.

Start from [the default configuration](web/config.json). Use **Settings** to
edit, import and export JSON in the browser. Applying a configuration starts a
new game. To reuse an exported configuration at startup, run:

```sh
make serve WEB_ARGS='--config custom.json'
```

- `keyboard` accepts several shortcuts per action, including physical key codes
  such as `code:KeyW`. The browser merges events from attached keyboards.
- `gamepad.bindings` maps buttons and signed axes, for example `button:12` and
  `axis:1:-`. `gamepad.deadzone` sets the stick threshold.
- `touch.pad` and `touch.swipes` map the four directions independently. Set a
  direction to `null` to disable it.

- `rules.grid_size` supports 2–12 cells per side. `target_tile` accepts powers
  of two from 2 to 1,073,741,824. Play can continue after reaching the target.
- `rules.unlimited_undo` keeps every successful move in the current run.
  `god_mode` also enables undo and lets you clear the smallest tile to recover
  from a blocked board.
- `keyboard` maps each action to an array of browser key names. A blank
  array disables that shortcut. `touch.swipes` maps physical swipe directions
  to actions or `null`. `touch.buttons` controls the on-screen direction pad.
  `touch.swipe_threshold` sets the minimum swipe distance in CSS pixels.
- `storage.mode` accepts `server`, `browser` or `off`. Server mode saves scores
  and performance records in a local SQLite database independently of the
  port. Use `--data-dir` to choose another location. Browser mode scopes
  persistent records to the current origin and works on static hosting. Use
  a stable port or hostname to reuse that origin. Off mode keeps results
  in memory. The namespace, grid size, target and assistance settings scope
  the records. The time to target is measured from the first successful move.
- `appearance` selects `dark`, `light` or `system` and enables or disables
  tile motion. The browser also honors the device’s reduced-motion preference.
