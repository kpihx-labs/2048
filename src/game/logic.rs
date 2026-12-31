use super::core::{self, Direction};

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
        let board = self.board.as_flattened_mut();
        if let Some((index, tile)) = core::spawn(board) {
            board[index] = tile.into();
        }
    }

    pub fn move_left(&mut self) -> bool {
        self.slide(Direction::Left)
    }

    pub fn move_right(&mut self) -> bool {
        self.slide(Direction::Right)
    }

    pub fn move_up(&mut self) -> bool {
        self.slide(Direction::Up)
    }

    pub fn move_down(&mut self) -> bool {
        self.slide(Direction::Down)
    }

    fn slide(&mut self, direction: Direction) -> bool {
        let before = self.snapshot();
        let board = self.board.as_flattened_mut();
        let mut tiles = std::array::from_fn::<_, 16, _>(|index| u32::from(board[index]));
        let Some(result) = core::slide(&mut tiles, 4, direction, u16::MAX.into()) else {
            return false;
        };
        for (tile, value) in board.iter_mut().zip(tiles) {
            *tile = value as u16;
        }
        self.score = self.score.saturating_add(result.points as u32);
        self.won |= result.largest_merge >= 2048;
        self.history.push(before);
        true
    }

    pub fn can_move(&self) -> bool {
        core::can_move(self.board.as_flattened(), 4, 16384)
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
