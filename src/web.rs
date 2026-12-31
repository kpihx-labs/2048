use crate::game::core::{self, Direction};
use serde::Deserialize;
use wasm_bindgen::prelude::*;

const MAX_TILE: u32 = 1 << 30;
const MAX_SCORE: u64 = (1 << 53) - 1;

#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rules {
    grid_size: usize,
    target_tile: u32,
    unlimited_undo: bool,
    god_mode: bool,
}

#[derive(Clone)]
struct Position {
    board: Vec<u32>,
    score: u64,
    moves: u32,
    won: bool,
}

#[wasm_bindgen]
pub struct WebGame {
    rules: Rules,
    state: Position,
    history: Vec<Position>,
}

#[wasm_bindgen]
impl WebGame {
    #[wasm_bindgen(constructor)]
    pub fn new(rules: &str) -> Result<WebGame, String> {
        let rules: Rules = serde_json::from_str(rules).map_err(|error| error.to_string())?;
        if !(2..=12).contains(&rules.grid_size) {
            return Err("Grid size must be from 2 to 12.".into());
        }
        if !(2..=MAX_TILE).contains(&rules.target_tile) || !rules.target_tile.is_power_of_two() {
            return Err("Target must be a power of two from 2 to 1073741824.".into());
        }
        let mut game = Self {
            rules,
            state: Position {
                board: vec![0; rules.grid_size * rules.grid_size],
                score: 0,
                moves: 0,
                won: false,
            },
            history: Vec::new(),
        };
        game.spawn();
        game.spawn();
        Ok(game)
    }

    pub fn view(&self) -> String {
        serde_json::json!({
            "board": self.state.board,
            "score": self.state.score,
            "moves": self.state.moves,
            "won": self.state.won,
            "stuck": !core::can_move(&self.state.board, self.rules.grid_size, MAX_TILE / 2),
            "undo_count": self.history.len(),
        })
        .to_string()
    }

    pub fn play(&mut self, direction_json: &str) -> Result<bool, String> {
        let direction: Direction =
            serde_json::from_str(direction_json).map_err(|error| error.to_string())?;
        let before = self.state.clone();
        let Some(result) = core::slide(
            &mut self.state.board,
            self.rules.grid_size,
            direction,
            MAX_TILE,
        ) else {
            return Ok(false);
        };
        self.remember(before);
        self.state.score = self
            .state
            .score
            .saturating_add(result.points)
            .min(MAX_SCORE);
        self.state.won |= result.largest_merge >= self.rules.target_tile;
        self.state.moves = self.state.moves.saturating_add(1);
        self.spawn();
        Ok(true)
    }

    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.history.pop() else {
            return false;
        };
        self.state = previous;
        true
    }

    pub fn clear_smallest(&mut self) -> bool {
        if !self.rules.god_mode {
            return false;
        }
        let mut occupied = self
            .state
            .board
            .iter()
            .enumerate()
            .filter(|(_, &tile)| tile != 0)
            .peekable();
        let Some(first) = occupied.next() else {
            return false;
        };
        if occupied.peek().is_none() {
            return false;
        }
        let (index, _) = occupied
            .chain(std::iter::once(first))
            .min_by_key(|&(index, tile)| (*tile, index))
            .expect("at least two occupied tiles");
        self.remember(self.state.clone());
        self.state.board[index] = 0;
        true
    }
}

impl WebGame {
    fn remember(&mut self, previous: Position) {
        if self.rules.unlimited_undo || self.rules.god_mode {
            self.history.push(previous);
        }
    }

    fn spawn(&mut self) {
        if let Some((index, tile)) = core::spawn(&self.state.board) {
            self.state.board[index] = tile.into();
            self.state.won |= u32::from(tile) >= self.rules.target_tile;
        }
    }
}
