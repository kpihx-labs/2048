# 2048 : contrat, règles et schéma

## RÈGLES

- Grille 4x4 toujours ; cible 2048 ; annulation illimitée ; pas de mode ni de réglages.
- Terminal et web partagent le même moteur Rust (`src/game/core.rs`, `src/game/session.rs`) et la même base SQLite.
- Nom demandé à la première sauvegarde, gardé en session, réutilisé ensuite, redemandé après un restart complet.
- Une partie n'est conservée qu'après une sauvegarde explicite, l'atteinte de 2048 ou un game over. Ensuite ses coups et annulations sont persistés.
- La reprise permet de choisir toute partie conservée, y compris terminée ou anonyme.
- Classement : top 10 des parties `finished`, `score` DESC ; rang, nom ou Anonyme, score, max_tile, played_at.
- Clic sur une ligne du classement : afficher `board_state` de cette partie (grille en texte en terminal, grille visuelle dans le navigateur).
- Le nom est demandé à la sauvegarde manuelle et à la fin d'une partie sans nom.
- `board_state` : même format JSON `[[u32; 4]; 4]` pour parties en cours et terminées.

## PARTIES

Base unique : `$XDG_DATA_HOME/2048/2048.sqlite3` (par défaut `$HOME/.local/share/2048/2048.sqlite3`), créée automatiquement au premier lancement. Une seule table, aucune autre.

| Colonne | Type | Contrainte | Sens |
|---|---|---|---|
| id | INTEGER | PRIMARY KEY | Identifiant de la partie |
| player_name | TEXT | NULLABLE | Nom du joueur |
| status | TEXT | in_progress\|finished | En cours ou terminée |
| score | INTEGER | NOT NULL | Score courant ou final |
| max_tile | INTEGER | NOT NULL | Plus haute tuile |
| moves | INTEGER | NOT NULL | Nombre de coups |
| duration_seconds | REAL | NOT NULL | Durée en secondes |
| board_state | TEXT | JSON | État courant de la grille |
| played_at | TEXT | NOT NULL | Date de la partie |
| source | TEXT | terminal\|web | Origine : terminal ou web |
| history | TEXT | JSON | États précédents pour l'annulation persistante |

| id | player_name | status | score | max_tile | moves | duration_seconds | board_state | played_at | source |
|---|---|---|---|---|---|---|---|---|---|
| 1 | Ivann | in_progress | 204 | 32 | 87 | 95 | [[4,2,0,0],[0,2,4,0],[0,0,0,2],[0,0,0,0]] | 2027-01-01 | web |
| 2 | Ivann | finished | 29736 | 2048 | 1204 | 342 | [[8,16,4,2],[2,64,8,4],[16,32,1024,2048],[2,8,4,2]] | 2026-11-05 | terminal |

## Command surface

```text
2048 [OPTIONS]
make web [PORT=0]
```

| Option | Accepted values | Default | Contract |
|---|---|---|---|
| `-l`, `--layout` | `auto`, `compact`, `balanced`, `large`, `manual` | `auto` | Selects geometry policy. |
| `-w`, `--tile-width` | integer greater than or equal to 5 | none | Valid only with `--layout manual`. |
| `-t`, `--tile-height` | integer greater than or equal to 1 | none | Valid only with `--layout manual`. |
| `-c`, `--clear`, `--clear-database` | none | none | Deletes saved games and scores. |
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
- The web frontend preserves the existing visual layout, palette, theme toggle, canvas background, and responsive grid.

## Input contract

- Arrow keys and `W/A/D` move the board (terminal and web); `s` saves.
- `Backspace` undoes the most recent move (unlimited history).
- `s` in terminal or web: ask for a name if needed and save. Letter commands are
  normalized, so a single key press works regardless of Shift/Caps Lock.
- `p` in terminal or web: list retained parties and resume one.
- `l` (also `c`) opens the leaderboard; Enter or click on a row shows that
  party's board.
- `r` starts a new game; `q` leaves the terminal game or stops the web game. Neither action saves an unretained game.
- A new tile (2 at 90%, 4 at 10%) appears only after a move changes the board.

## State contract

- Every board-changing move appends an unbounded undo snapshot containing the board and score from immediately before the move.
- Ineffective moves do not append undo snapshots, and undo with an empty history is a no-op.
- Undo restores the full board and score and resumes play from game over; a new game clears the undo history.
- Both frontends persist each move and undo after a game is retained, and mark it `finished` at game over. Undo history is saved with the game.
- Migration imports existing `high-scores.json` entries as `finished` terminal parties on first run.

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
| Database absent | Created automatically with the single `PARTIES` table. |
| Terminal backend failure | Restore terminal state when possible and return the I/O error. |
