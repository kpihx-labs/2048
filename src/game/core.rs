//! Shared core for both frontends (native and wasm).

use rand::{seq::IteratorRandom, Rng};
use serde::{Deserialize, Serialize};

pub const SIZE: usize = 4;
pub const TARGET_TILE: u32 = 2048;

pub type Board = [[u32; SIZE]; SIZE];

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    pub board: Board,
    pub score: u32,
    pub moves: u32,
    pub won: bool,
    pub game_over: bool,
}

impl State {
    pub fn new() -> Self {
        let mut board = [[0_u32; SIZE]; SIZE];
        spawn(&mut board);
        spawn(&mut board);
        Self {
            board,
            score: 0,
            moves: 0,
            won: false,
            game_over: false,
        }
    }

    pub fn from_board(board: Board, score: u32, moves: u32) -> Self {
        Self {
            won: max_tile(&board) >= TARGET_TILE,
            game_over: !can_move(&board),
            board,
            score,
            moves,
        }
    }

    pub fn play(&mut self, direction: Direction) -> bool {
        if self.game_over {
            return false;
        }
        let mut gained = 0_u32;
        let index = |line: usize, offset: usize| match direction {
            Direction::Left => (line, offset),
            Direction::Right => (line, SIZE - 1 - offset),
            Direction::Up => (offset, line),
            Direction::Down => (SIZE - 1 - offset, line),
        };
        let mut moved = false;
        for line in 0..SIZE {
            let mut occupied = (0..SIZE)
                .map(|offset| {
                    let (r, c) = index(line, offset);
                    self.board[r][c]
                })
                .filter(|&tile| tile != 0)
                .peekable();
            let mut next = [0_u32; SIZE];
            let mut slot = 0;
            while let Some(tile) = occupied.next() {
                if occupied.next_if_eq(&tile).is_some() {
                    let merged = tile.saturating_mul(2);
                    next[slot] = merged;
                    gained = gained.saturating_add(merged);
                    slot += 1;
                } else {
                    next[slot] = tile;
                    slot += 1;
                }
            }
            for (offset, value) in next.into_iter().enumerate() {
                let (r, c) = index(line, offset);
                moved |= self.board[r][c] != value;
                self.board[r][c] = value;
            }
        }
        if !moved {
            return false;
        }
        self.score = self.score.saturating_add(gained);
        self.moves = self.moves.saturating_add(1);
        self.won |= max_tile(&self.board) >= TARGET_TILE;
        spawn(&mut self.board);
        self.won |= max_tile(&self.board) >= TARGET_TILE;
        self.game_over = !can_move(&self.board);
        true
    }
}

impl Default for State {
    fn default() -> Self {
        Self::new()
    }
}

pub fn spawn(board: &mut Board) {
    let empty: Vec<(usize, usize)> = (0..SIZE)
        .flat_map(|row| (0..SIZE).map(move |col| (row, col)))
        .filter(|&(row, col)| board[row][col] == 0)
        .collect();
    let Some(&(row, col)) = empty.iter().choose(&mut rand::thread_rng()) else {
        return;
    };
    board[row][col] = if rand::thread_rng().gen_bool(0.9) {
        2
    } else {
        4
    };
}

pub fn can_move(board: &Board) -> bool {
    for row in 0..SIZE {
        for col in 0..SIZE {
            let tile = board[row][col];
            if tile == 0
                || (col + 1 < SIZE && board[row][col + 1] == tile)
                || (row + 1 < SIZE && board[row + 1][col] == tile)
            {
                return true;
            }
        }
    }
    false
}

pub fn max_tile(board: &Board) -> u32 {
    board.iter().flatten().copied().max().unwrap_or(0)
}

pub fn is_board(value: &serde_json::Value) -> Option<Board> {
    let rows = value.as_array()?;
    if rows.len() != SIZE {
        return None;
    }
    let mut board = [[0_u32; SIZE]; SIZE];
    for (row, cells) in rows.iter().enumerate() {
        let cells = cells.as_array()?;
        if cells.len() != SIZE {
            return None;
        }
        for (col, cell) in cells.iter().enumerate() {
            let tile = cell.as_u64()?;
            if tile > u32::MAX as u64 || (tile != 0 && !tile.is_power_of_two()) {
                return None;
            }
            board[row][col] = tile as u32;
        }
    }
    Some(board)
}

pub fn board_json(board: &Board) -> String {
    serde_json::to_string(board).expect("board is serializable")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slide_and_spawn_are_shared() {
        let mut state = State::new();
        assert_eq!(state.moves, 0);
        state.board = [[2, 2, 0, 0], [0; SIZE], [0; SIZE], [0; SIZE]];
        assert!(state.play(Direction::Left));
        assert_eq!(state.board[0][0], 4);
        assert_eq!(state.score, 4);
        assert_eq!(state.moves, 1);
        assert_eq!(state.board.iter().flatten().filter(|&&v| v != 0).count(), 2);
    }

    #[test]
    fn ineffective_moves_do_not_spawn_or_count() {
        let mut state = State::new();
        state.board = [[2, 4, 8, 16], [16, 8, 4, 2], [2, 4, 8, 16], [16, 8, 4, 2]];
        let before = state.clone();
        assert!(!state.play(Direction::Left));
        assert_eq!(state, before);
    }

    #[test]
    fn board_json_roundtrip() {
        let board = [[2, 4, 8, 16], [0; 4], [0; 4], [32, 64, 128, 2048]];
        let parsed = is_board(&serde_json::from_str(&board_json(&board)).unwrap());
        assert_eq!(parsed, Some(board));
        assert!(is_board(&serde_json::json!([
            [3, 0, 0, 0],
            [0, 0, 0, 0],
            [0, 0, 0, 0],
            [0, 0, 0, 0]
        ]))
        .is_none());
    }

    #[test]
    fn win_and_game_over_flags() {
        let mut state = State::new();
        state.board = [[1024, 1024, 0, 0], [0; SIZE], [0; SIZE], [0; SIZE]];
        assert!(state.play(Direction::Right));
        assert!(state.won);
    }
}
