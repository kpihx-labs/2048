# 2048 Contract

## Purpose

`2048` is an interactive terminal game. It renders one 4x4 board, accepts keyboard moves, persists local high scores, and adapts its geometry to terminal resize events.

## Command surface

```text
2048 [OPTIONS]
```

| Option | Accepted values | Default | Contract |
|---|---|---|---|
| `--layout` | `auto`, `compact`, `balanced`, `large`, `manual` | `auto` | Selects geometry policy. |
| `--tile-width` | integer greater than or equal to 5 | none | Valid only with `--layout manual`. |
| `--tile-height` | integer greater than or equal to 1 | none | Valid only with `--layout manual`. |
| `-h`, `--help` | none | none | Prints help without requiring a TTY. |
| `-V`, `--version` | none | none | Prints the package version without requiring a TTY. |

Manual mode requires both dimensions. Unknown options, malformed dimensions, partial manual dimensions, and manual dimensions outside manual mode exit with status 2 and a diagnostic on stderr.

## Rendering contract

- `auto` derives tile width and height independently from the current terminal dimensions.
- The board never draws beyond the terminal geometry reported for the current frame.
- A terminal that cannot hold the selected layout receives an explicit required-versus-actual size message.
- Resize events trigger a complete redraw using the new geometry.
- Tile labels use the tested `tui-big-text` 8x8 font: full pixels in tiles of at least eight rows, Unicode quadrants in tiles of at least four rows, and a centered plain number only when the pixel font cannot fit without clipping.
- Preset and manual layouts remain centered instead of stretching.

## Input contract

- Arrow keys and `WASD` move the board.
- `U`, `Z`, and `Backspace` undo the most recent move.
- `H` opens the high-score view.
- `R` starts a new board immediately.
- `Q` and `Esc` leave the game.
- A new tile appears only after a move changes the board.
- Game over freezes the final board and overlays the result until an explicit restart, undo, history, or quit action.
- Performance history supports keyboard selection, page scrolling, mouse-wheel scrolling, direct row clicks, and snapshot browsing.

## State contract

- Every board-changing move appends an unbounded undo snapshot containing the board, score, win flag, and game-over flag from immediately before the move.
- Ineffective moves do not append undo snapshots, and undo with an empty history is a no-op.
- Undo restores the full snapshot and resumes play from game over; a new board from `R` clears the undo history.
- A ranked game-over score is recorded only when the finished run is committed by restart or quit, not when game over is undone.
- The ten highest scores are persisted as JSON.
- Every new ranked score stores the exact final 4x4 board for responsive later reconstruction.
- The canonical path is `$XDG_DATA_HOME/2048/high-scores.json`, falling back to `$HOME/.local/share/2048/high-scores.json` through the platform data-directory API.
- Legacy `$HOME/.2048_high_scores.json` data is loaded and copied to the canonical path when no canonical file exists.
- Legacy score entries without a board deserialize with an empty snapshot and remain readable.
- Corrupt or unreadable score content does not prevent the game from starting; it yields an empty in-memory score table.

## Terminal lifecycle

- Interactive play requires stdout to be attached to a terminal.
- Help and version output work without a terminal.
- Normal and error returns restore raw mode and leave the alternate screen.

## Error model

| Condition | Behavior |
|---|---|
| Invalid CLI input | Diagnostic and help on stderr, exit 2. |
| Non-interactive gameplay | Diagnostic on stderr, no game session. |
| Selected layout does not fit | In-TUI size diagnostic; resize or quit remains possible. |
| Score file absent or invalid | Start with an empty score table. |
| Terminal backend failure | Restore terminal state when possible and return the I/O error. |
