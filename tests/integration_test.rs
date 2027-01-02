use terminal_2048::game::core::{self, Direction, State, TARGET_TILE};
use terminal_2048::game::session::{self, Party, Source, Status};
use terminal_2048::game::storage::Store;

#[test]
fn legacy_database_migrates_and_threshold_games_keep_undo_history() {
    let path = std::env::temp_dir().join(format!(
        "2048-migration-{}-{}.sqlite3",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    {
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute_batch("CREATE TABLE PARTIES (id INTEGER PRIMARY KEY, player_name TEXT, status TEXT NOT NULL, score INTEGER NOT NULL, max_tile INTEGER NOT NULL, moves INTEGER NOT NULL, duration_seconds REAL NOT NULL, board_state TEXT NOT NULL, played_at TEXT NOT NULL, source TEXT NOT NULL);
            INSERT INTO PARTIES VALUES (1,'Legacy','in_progress',4,4,1,1,'[[4,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0]]','2020','terminal');").unwrap();
    }
    {
        let store = Store::open(&path).unwrap();
        let legacy = store.get(1).unwrap().unwrap();
        assert_eq!(legacy.player_name.as_deref(), Some("Legacy"));
        assert_eq!(legacy.score, 4);
        assert!(legacy.history.is_empty());
        for (board, expected_status) in [
            (
                [[1024, 1024, 2, 0], [0; 4], [0; 4], [0; 4]],
                Status::InProgress,
            ),
            (
                [
                    [2, 2, 8, 16],
                    [8, 16, 32, 64],
                    [16, 32, 64, 128],
                    [32, 64, 128, 256],
                ],
                Status::Finished,
            ),
        ] {
            let party = Party {
                id: 0,
                player_name: None,
                status: Status::InProgress,
                score: 0,
                max_tile: core::max_tile(&board),
                moves: 0,
                duration_seconds: 0.0,
                board_state: core::board_json(&board),
                played_at: String::new(),
                source: Source::Web,
                history: vec![],
                save_requested: false,
            };
            let mut game = session::game(party, 0.0);
            assert!(!game.should_persist());
            let mut unsaved = game.snapshot(0.0).clone();
            assert!(!store.save(&mut unsaved).unwrap());
            assert_eq!(unsaved.id, 0);
            assert!(game.play(Direction::Left, 1.0));
            assert!(game.should_persist());
            let mut retained = game.snapshot(1.0).clone();
            assert!(store.save(&mut retained).unwrap());
            let id = retained.id;
            let saved = store.get(id).unwrap().unwrap();
            assert_eq!(saved.status, expected_status);
            assert_eq!(saved.history.len(), 1);
            let mut resumed = session::game(saved, 2.0);
            assert!(resumed.undo(3.0));
            assert_eq!(resumed.view().board, board);
            assert!(store.save(&mut resumed.snapshot(3.0).clone()).unwrap());
            assert_eq!(store.get(id).unwrap().unwrap().history.len(), 0);
        }
        assert_eq!(store.get(1).unwrap().unwrap().score, 4);
    }
    std::fs::remove_file(path).unwrap();
}

fn assert_spawned_once(actual: [[u32; 4]; 4], expected: [[u32; 4]; 4]) {
    let mut spawned = 0;
    for (row, expected_row) in actual.iter().zip(expected) {
        for (&tile, expected_tile) in row.iter().zip(expected_row) {
            if tile != expected_tile {
                assert_eq!(expected_tile, 0);
                assert!(tile == 2 || tile == 4);
                spawned += 1;
            }
        }
    }
    assert_eq!(spawned, 1);
}

#[test]
fn test_move_left() {
    let mut game = State::new();
    game.board = [[2, 2, 0, 0], [4, 0, 4, 0], [8, 8, 8, 8], [2, 4, 8, 16]];
    game.score = 0;
    let moved = game.play(Direction::Left);
    assert!(moved);
    assert_spawned_once(
        game.board,
        [[4, 0, 0, 0], [8, 0, 0, 0], [16, 16, 0, 0], [2, 4, 8, 16]],
    );
    assert_eq!(game.score, 4 + 8 + 16 + 16);
}

#[test]
fn test_move_right() {
    let mut game = State::new();
    game.board = [[2, 2, 0, 0], [4, 0, 4, 0], [8, 8, 8, 8], [16, 8, 4, 2]];
    game.score = 0;
    let moved = game.play(Direction::Right);
    assert!(moved);
    assert_spawned_once(
        game.board,
        [[0, 0, 0, 4], [0, 0, 0, 8], [0, 0, 16, 16], [16, 8, 4, 2]],
    );
}

#[test]
fn test_move_up() {
    let mut game = State::new();
    game.board = [[2, 4, 8, 16], [2, 4, 8, 16], [0; 4], [0; 4]];
    game.score = 0;
    assert!(game.play(Direction::Up));
    assert_eq!(game.board[0], [4, 8, 16, 32]);
}

#[test]
fn test_move_down() {
    let mut game = State::new();
    game.board = [[2, 4, 8, 16], [2, 4, 8, 16], [0; 4], [0; 4]];
    game.score = 0;
    assert!(game.play(Direction::Down));
    assert_eq!(game.board[3], [4, 8, 16, 32]);
}

#[test]
fn test_can_move() {
    let mut game = State::new();
    game.board = [[2, 4, 8, 16], [16, 8, 4, 2], [2, 4, 8, 16], [16, 8, 4, 0]];
    assert!(core::can_move(&game.board));
    game.board[3][3] = 4;
    assert!(core::can_move(&game.board));
    game.board = [[2, 4, 2, 4], [4, 2, 4, 2], [2, 4, 2, 4], [4, 2, 4, 2]];
    assert!(!core::can_move(&game.board));
}

#[test]
fn test_win_scenario() {
    let mut game = State::new();
    game.board = [[1024, 1024, 0, 0], [0; 4], [0; 4], [0; 4]];
    game.score = 0;
    game.won = false;
    assert!(game.play(Direction::Left));
    assert!(game.won);
    assert_eq!(game.board[0][0], TARGET_TILE);
    assert!(game.score >= TARGET_TILE);
}

#[test]
fn test_game_over_scenario() {
    let mut game = State::new();
    game.board = [[2, 4, 8, 16], [16, 8, 4, 2], [2, 4, 8, 16], [16, 8, 4, 2]];
    game.game_over = true;
    let before = game.clone();
    assert!(!game.play(Direction::Left));
    assert!(!game.play(Direction::Right));
    assert!(!game.play(Direction::Up));
    assert!(!game.play(Direction::Down));
    assert_eq!(game, before);
}
