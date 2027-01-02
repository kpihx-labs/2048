//! Shared session, save/resume and leaderboard rules for both frontends.

use crate::game::core::{self, Direction, State};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    InProgress,
    Finished,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InProgress => "in_progress",
            Self::Finished => "finished",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Terminal,
    Web,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Terminal => "terminal",
            Self::Web => "web",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Party {
    pub id: i64,
    pub player_name: Option<String>,
    pub status: Status,
    pub score: u32,
    pub max_tile: u32,
    pub moves: u32,
    pub duration_seconds: f64,
    pub board_state: String,
    pub played_at: String,
    pub source: Source,
    #[serde(default)]
    pub history: Vec<(State, u32)>,
    #[serde(default)]
    pub save_requested: bool,
}

pub struct Game {
    pub party: Party,
    state: State,
    history: Vec<(State, u32)>,
    started_seconds: f64,
    fresh: bool,
}

pub fn game(party: Party, now_seconds: f64) -> Game {
    let board = core::is_board(&serde_json::from_str(&party.board_state).unwrap_or_default())
        .unwrap_or([[0; 4]; 4]);
    let state = State::from_board(board, party.score, party.moves);
    let max_tile = if party.max_tile > 0 {
        party.max_tile
    } else {
        core::max_tile(&state.board)
    };
    let history = party.history.clone();
    let started = now_seconds - party.duration_seconds.max(0.0);
    let mut result = Game {
        party,
        state,
        history,
        started_seconds: started,
        fresh: false,
    };
    result.party.max_tile = max_tile;
    result
}

pub fn new_game(id: i64, name: Option<String>, source: Source, now_seconds: f64) -> Game {
    let state = State::new();
    let party = Party {
        id,
        player_name: name,
        status: Status::InProgress,
        score: state.score,
        max_tile: core::max_tile(&state.board),
        moves: state.moves,
        duration_seconds: 0.0,
        board_state: core::board_json(&state.board),
        played_at: String::new(),
        source,
        history: Vec::new(),
        save_requested: false,
    };
    let mut game = Game {
        party,
        state,
        history: Vec::new(),
        started_seconds: now_seconds,
        fresh: true,
    };
    game.sync(now_seconds);
    game
}

impl Game {
    pub fn new(id: i64, name: Option<String>, source: Source, now_seconds: f64) -> Self {
        new_game(id, name, source, now_seconds)
    }

    pub fn view(&self) -> &State {
        &self.state
    }

    pub fn is_fresh(&self) -> bool {
        self.fresh
    }

    pub fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }

    pub fn request_save(&mut self) {
        self.party.save_requested = true;
    }

    pub fn should_persist(&self) -> bool {
        self.party.id != 0 || self.party.save_requested || self.state.won || self.state.game_over
    }

    pub fn needs_name(&self) -> bool {
        self.party.player_name.is_none()
    }

    pub fn set_name(&mut self, name: &str) {
        let trimmed: String = name.trim().chars().take(24).collect();
        self.party.player_name = Some(if trimmed.is_empty() {
            "Anonyme".to_owned()
        } else {
            trimmed
        });
    }

    pub fn snapshot(&mut self, now_seconds: f64) -> &Party {
        self.sync(now_seconds);
        &self.party
    }

    pub fn undo(&mut self, now_seconds: f64) -> bool {
        let Some((state, max_tile)) = self.history.pop() else {
            return false;
        };
        self.state = state;
        self.party.max_tile = max_tile;
        self.sync(now_seconds);
        true
    }

    pub fn play(&mut self, direction: Direction, now_seconds: f64) -> bool {
        let before = self.state.clone();
        let previous_max_tile = self.party.max_tile;
        if !self.state.play(direction) {
            return false;
        }
        self.history.push((before, previous_max_tile));
        self.party.max_tile = self.party.max_tile.max(core::max_tile(&self.state.board));
        self.sync(now_seconds);
        true
    }

    pub fn sync(&mut self, now_seconds: f64) {
        self.party.score = self.state.score;
        self.party.moves = self.state.moves;
        self.party.duration_seconds = (now_seconds - self.started_seconds).max(0.0);
        self.party.board_state = core::board_json(&self.state.board);
        self.party.history.clone_from(&self.history);
        self.party.status = if self.state.game_over {
            Status::Finished
        } else {
            Status::InProgress
        };
    }

    pub fn finish(&mut self, now_seconds: f64) {
        self.sync(now_seconds);
        self.party.status = Status::Finished;
    }
}

pub fn format_board(board: &core::Board) -> String {
    let mut out = String::new();
    for row in board {
        out.push_str(
            &row.iter()
                .map(|tile| format!("{:>5}", tile))
                .collect::<Vec<_>>()
                .join(" "),
        );
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new_test_game() -> Game {
        Game::new(1, Some("Tester".to_string()), Source::Terminal, 100.0)
    }

    #[test]
    fn retention_and_history_survive_resume_and_multiple_undo() {
        let mut game = Game::new(0, None, Source::Web, 0.0);
        assert!(!game.should_persist());
        game.state = State::from_board([[1024, 1024, 2, 0], [0; 4], [0; 4], [0; 4]], 0, 0);
        assert!(game.play(Direction::Left, 1.0));
        assert!(game.view().won);
        assert!(game.should_persist());
        assert!(game.play(Direction::Down, 2.0));
        let mut saved = game.snapshot(3.0).clone();
        saved.id = 42;
        let mut resumed = super::game(saved, 10.0);
        assert!(resumed.undo(11.0));
        assert!(resumed.undo(12.0));
        assert_eq!(resumed.view().board[0], [1024, 1024, 2, 0]);
        assert!(!resumed.can_undo());
        assert!(resumed.should_persist());
        assert!(resumed.play(Direction::Left, 13.0));
        let after = resumed.snapshot(13.0).clone();
        assert_eq!(after.history.len(), 1);
        let mut restored = super::game(after, 20.0);
        assert!(restored.undo(21.0));
        assert_eq!(restored.view().board[0], [1024, 1024, 2, 0]);

        let mut manual = Game::new(0, None, Source::Terminal, 0.0);
        assert!(!manual.should_persist());
        manual.request_save();
        assert!(manual.should_persist());
    }

    #[test]
    fn anonymous_save_name_and_resume_share_session_state() {
        let mut game = Game::new(0, None, Source::Web, 10.0);
        assert!(game.needs_name());
        game.set_name("  Alice  ");
        assert!(!game.needs_name());
        let original = game.snapshot(15.0).clone();
        assert_eq!(original.player_name.as_deref(), Some("Alice"));
        assert_eq!(original.duration_seconds, 5.0);
        let mut resumed = super::game(original.clone(), 100.0);
        let next = resumed.snapshot(103.0);
        assert_eq!(next.player_name, original.player_name);
        assert_eq!(next.board_state, original.board_state);
        assert_eq!(next.duration_seconds, 8.0);
    }

    #[test]
    fn undo_restores_the_state_before_the_move() {
        let mut game = new_test_game();
        game.state.board = [[2, 2, 0, 0], [0; 4], [0; 4], [0; 4]];
        game.state.score = 10;
        game.state.moves = 3;
        game.state.game_over = false;
        game.party.max_tile = 2;
        let before = game.view().clone();

        assert!(game.play(Direction::Left, 101.0));
        assert_ne!(game.view(), &before);
        assert!(game.can_undo());

        assert!(game.undo(102.0));
        assert_eq!(game.view(), &before);
        assert_eq!(game.party.status, Status::InProgress);
        assert!(!game.can_undo());
    }

    #[test]
    fn undo_after_game_over_resumes_the_saved_party() {
        let mut game = new_test_game();
        game.state.board = [[2, 2, 0, 0], [0; 4], [0; 4], [0; 4]];
        game.state.game_over = false;
        let before = game.view().clone();

        assert!(game.play(Direction::Left, 101.0));
        game.state.game_over = true;
        game.party.status = Status::Finished;

        assert!(game.undo(102.0));
        assert_eq!(game.view(), &before);
        assert!(!game.view().game_over);
        assert_eq!(game.party.status, Status::InProgress);
    }
}
