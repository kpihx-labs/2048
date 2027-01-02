use crate::game::core::Direction;
use crate::game::session::{self, Game, Party, Source};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct WebGame {
    game: Game,
}

#[wasm_bindgen]
impl WebGame {
    #[wasm_bindgen(constructor)]
    pub fn new(now: f64) -> Self {
        Self {
            game: Game::new(0, None, Source::Web, now),
        }
    }

    pub fn from_party(party_json: &str, now: f64) -> Result<WebGame, String> {
        let party: Party = serde_json::from_str(party_json).map_err(|error| error.to_string())?;
        let value = serde_json::from_str(&party.board_state)
            .map_err(|error: serde_json::Error| error.to_string())?;
        crate::game::core::is_board(&value).ok_or_else(|| "Invalid board".to_string())?;
        Ok(Self {
            game: session::game(party, now),
        })
    }

    pub fn view(&self) -> String {
        serde_json::to_string(self.game.view()).expect("state is serializable")
    }

    pub fn play(&mut self, direction: &str, now: f64) -> Result<bool, String> {
        let direction: Direction =
            serde_json::from_str(direction).map_err(|error| error.to_string())?;
        Ok(self.game.play(direction, now))
    }

    pub fn can_undo(&self) -> bool {
        self.game.can_undo()
    }

    pub fn undo(&mut self, now: f64) -> bool {
        self.game.undo(now)
    }

    pub fn snapshot(&mut self, now: f64) -> String {
        serde_json::to_string(self.game.snapshot(now)).expect("party is serializable")
    }

    pub fn set_name(&mut self, name: &str) {
        self.game.set_name(name);
    }

    pub fn needs_name(&self) -> bool {
        self.game.needs_name()
    }

    pub fn request_save(&mut self) {
        self.game.request_save();
    }

    pub fn should_persist(&self) -> bool {
        self.game.should_persist()
    }

    pub fn set_saved_identity(&mut self, id: i64, played_at: &str) {
        self.game.party.id = id;
        self.game.party.played_at = played_at.to_owned();
    }
}
