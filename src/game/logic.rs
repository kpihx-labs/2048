use rand::Rng;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameSnapshot {
    pub board: [[u16; 4]; 4],
    pub score: u32,
    pub game_over: bool,
    pub won: bool,
}

pub struct GameLogic {
    pub board: [[u16; 4]; 4],
    pub score: u32,
    pub game_over: bool,
    pub won: bool,
    history: Vec<GameSnapshot>,
}

impl GameLogic {
    pub fn new() -> Self {
        let board = [[0; 4]; 4];
        let mut logic = Self {
            board,
            score: 0,
            game_over: false,
            won: false,
            history: Vec::new(),
        };
        logic.add_random_tile();
        logic.add_random_tile();
        logic
    }

    pub fn snapshot(&self) -> GameSnapshot {
        GameSnapshot {
            board: self.board,
            score: self.score,
            game_over: self.game_over,
            won: self.won,
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }

    pub fn undo_count(&self) -> usize {
        self.history.len()
    }

    /// Restores the most recent pre-move state. Returns false when history is empty.
    pub fn undo(&mut self) -> bool {
        let Some(snapshot) = self.history.pop() else {
            return false;
        };
        self.restore(snapshot);
        true
    }

    fn restore(&mut self, snapshot: GameSnapshot) {
        self.board = snapshot.board;
        self.score = snapshot.score;
        self.game_over = snapshot.game_over;
        self.won = snapshot.won;
    }

    pub fn add_random_tile(&mut self) {
        let mut empty_cells = Vec::new();
        for r in 0..4 {
            for c in 0..4 {
                if self.board[r][c] == 0 {
                    empty_cells.push((r, c));
                }
            }
        }

        if let Some(&(r, c)) = empty_cells.get(rand::thread_rng().gen_range(0..empty_cells.len())) {
            self.board[r][c] = if rand::thread_rng().gen_bool(0.9) {
                2
            } else {
                4
            };
        }
    }

    pub fn move_left(&mut self) -> bool {
        let before = self.snapshot();
        let moved = self.slide_left();
        self.commit_move(before, moved)
    }

    pub fn move_right(&mut self) -> bool {
        let before = self.snapshot();
        for r in 0..4 {
            self.board[r].reverse();
        }
        let moved = self.slide_left();
        for r in 0..4 {
            self.board[r].reverse();
        }
        self.commit_move(before, moved)
    }

    fn transpose(&mut self) {
        for r in 0..4 {
            for c in r..4 {
                let temp = self.board[r][c];
                self.board[r][c] = self.board[c][r];
                self.board[c][r] = temp;
            }
        }
    }

    pub fn move_up(&mut self) -> bool {
        let before = self.snapshot();
        self.transpose();
        let moved = self.slide_left();
        self.transpose();
        self.commit_move(before, moved)
    }

    pub fn move_down(&mut self) -> bool {
        let before = self.snapshot();
        self.transpose();
        for r in 0..4 {
            self.board[r].reverse();
        }
        let moved = self.slide_left();
        for r in 0..4 {
            self.board[r].reverse();
        }
        self.transpose();
        self.commit_move(before, moved)
    }

    fn commit_move(&mut self, before: GameSnapshot, moved: bool) -> bool {
        if moved {
            self.history.push(before);
        }
        moved
    }

    fn slide_left(&mut self) -> bool {
        let mut moved = false;
        for i in 0..4 {
            let row = self.board[i];
            let row_without_zeros: Vec<u16> = row.iter().filter(|&&c| c != 0).cloned().collect();
            let mut merged_row: Vec<u16> = Vec::new();
            let mut skip = false;

            for j in 0..row_without_zeros.len() {
                if skip {
                    skip = false;
                    continue;
                }
                if j < row_without_zeros.len() - 1
                    && row_without_zeros[j] == row_without_zeros[j + 1]
                {
                    let new_tile = row_without_zeros[j] * 2;
                    merged_row.push(new_tile);
                    self.score += new_tile as u32;
                    if new_tile == 2048 {
                        self.won = true;
                    }
                    skip = true;
                } else {
                    merged_row.push(row_without_zeros[j]);
                }
            }

            let mut new_row = [0; 4];
            for (idx, &val) in merged_row.iter().enumerate() {
                new_row[idx] = val;
            }

            if self.board[i] != new_row {
                moved = true;
                self.board[i] = new_row;
            }
        }
        moved
    }

    pub fn can_move(&self) -> bool {
        for r in 0..4 {
            for c in 0..4 {
                if self.board[r][c] == 0 {
                    return true;
                }
                if c < 3 && self.board[r][c] == self.board[r][c + 1] {
                    return true;
                }
                if r < 3 && self.board[r][c] == self.board[r + 1][c] {
                    return true;
                }
            }
        }
        false
    }
}

impl Default for GameLogic {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_restores_the_complete_pre_move_snapshot() {
        let mut game = GameLogic::new();
        game.board = [[1024, 1024, 0, 0], [0; 4], [0; 4], [0; 4]];
        game.score = 500;
        game.won = false;
        let before = game.snapshot();

        assert!(game.move_left());
        assert_eq!(game.score, 2548);
        assert!(game.won);
        assert_eq!(game.undo_count(), 1);

        assert!(game.undo());
        assert_eq!(game.snapshot(), before);
        assert!(!game.can_undo());
    }

    #[test]
    fn undo_restores_unrotated_boards_for_every_direction() {
        let mut game = GameLogic::new();
        let directions = [
            (GameLogic::move_left as fn(&mut GameLogic) -> bool, "left"),
            (GameLogic::move_right, "right"),
            (GameLogic::move_up, "up"),
            (GameLogic::move_down, "down"),
        ];

        for (direction, name) in directions {
            game.board = [[2, 2, 0, 0], [0, 4, 0, 4], [0; 4], [0; 4]];
            game.score = 42;
            let before = game.snapshot();
            assert!(direction(&mut game), "expected {name} to move");
            assert!(game.undo(), "expected {name} to undo");
            assert_eq!(
                game.snapshot(),
                before,
                "undo after {name} restored a different state"
            );
        }
    }

    #[test]
    fn ineffective_moves_do_not_record_history() {
        let mut game = GameLogic::new();
        game.board = [[2, 4, 8, 16], [16, 8, 4, 2], [2, 4, 8, 16], [16, 8, 4, 2]];

        assert!(!game.move_left());
        assert!(!game.move_right());
        assert!(!game.move_up());
        assert!(!game.move_down());
        assert!(!game.can_undo());
        assert!(!game.undo());
    }

    #[test]
    fn undo_with_empty_history_is_a_noop() {
        let mut game = GameLogic::new();
        let before = game.snapshot();

        assert!(!game.undo());
        assert_eq!(game.snapshot(), before);

        game.board = [[2, 2, 0, 0], [0; 4], [0; 4], [0; 4]];
        game.score = 12;
        assert!(game.move_left());
        assert!(game.undo());
        assert!(!game.undo());
        assert_eq!(game.score, 12);
        assert_eq!(game.board[0], [2, 2, 0, 0]);
    }
}
