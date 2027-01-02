//! Single SQLite backend shared by the terminal and the web server.

use crate::game::core;
use crate::game::session::{self, Party, Source, Status};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Path, PathBuf};

pub fn database_path() -> PathBuf {
    let dir = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share")
        });
    dir.join("2048").join("2048.sqlite3")
}

pub struct Store {
    connection: Connection,
}

impl Store {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
        }
        let connection = Connection::open(path)?;
        connection.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS PARTIES (
               id INTEGER PRIMARY KEY,
               player_name TEXT,
               status TEXT NOT NULL CHECK (status IN ('in_progress','finished')),
               score INTEGER NOT NULL,
               max_tile INTEGER NOT NULL,
               moves INTEGER NOT NULL,
               duration_seconds REAL NOT NULL,
               board_state TEXT NOT NULL,
               played_at TEXT NOT NULL,
               source TEXT NOT NULL CHECK (source IN ('terminal','web')),
               history TEXT NOT NULL DEFAULT '[]'
             );",
        )?;
        let has_history = connection
            .prepare("PRAGMA table_info(PARTIES)")?
            .query_map([], |row| row.get::<_, String>(1))?
            .collect::<rusqlite::Result<Vec<_>>>()?
            .iter()
            .any(|name| name == "history");
        if !has_history {
            if let Err(error) = connection.execute(
                "ALTER TABLE PARTIES ADD COLUMN history TEXT NOT NULL DEFAULT '[]'",
                [],
            ) {
                let columns = connection
                    .prepare("PRAGMA table_info(PARTIES)")?
                    .query_map([], |row| row.get::<_, String>(1))?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                if !columns.iter().any(|name| name == "history") {
                    return Err(error);
                }
            }
        }
        Ok(Self { connection })
    }

    pub fn open_default() -> rusqlite::Result<Self> {
        Self::open(&database_path())
    }

    pub fn clear(&self) -> rusqlite::Result<usize> {
        self.connection.execute("DELETE FROM PARTIES", [])
    }

    /// Persist only retained games; both terminal and web use this policy.
    pub fn save(&self, party: &mut Party) -> rusqlite::Result<bool> {
        if !session::game(party.clone(), 0.0).should_persist() {
            return Ok(false);
        }
        if party.id == 0 {
            party.played_at = now_stamp();
            party.id = self.insert(party)?;
        } else {
            self.update(party)?;
        }
        Ok(true)
    }

    pub fn insert(&self, party: &Party) -> rusqlite::Result<i64> {
        self.connection.execute(
            "INSERT INTO PARTIES (player_name,status,score,max_tile,moves,duration_seconds,board_state,played_at,source,history)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![
                party.player_name,
                party.status.as_str(),
                party.score,
                party.max_tile,
                party.moves,
                party.duration_seconds,
                party.board_state,
                party.played_at,
                party.source.as_str(),
                serde_json::to_string(&party.history).map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?
            ],
        )?;
        Ok(self.connection.last_insert_rowid())
    }

    pub fn update(&self, party: &Party) -> rusqlite::Result<()> {
        self.connection.execute(
            "UPDATE PARTIES SET player_name=?2,status=?3,score=?4,max_tile=?5,moves=?6,
             duration_seconds=?7,board_state=?8,played_at=?9,history=?10 WHERE id=?1",
            params![
                party.id,
                party.player_name,
                party.status.as_str(),
                party.score,
                party.max_tile,
                party.moves,
                party.duration_seconds,
                party.board_state,
                party.played_at,
                serde_json::to_string(&party.history)
                    .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?,
            ],
        )?;
        Ok(())
    }

    pub fn get(&self, id: i64) -> rusqlite::Result<Option<Party>> {
        self.connection
            .query_row(
                "SELECT id,player_name,status,score,max_tile,moves,duration_seconds,board_state,played_at,source,history
                 FROM PARTIES WHERE id=?1",
                params![id],
                row_to_party,
            )
            .optional()
    }

    pub fn by_name(&self, name: &str) -> rusqlite::Result<Vec<Party>> {
        let mut statement = self.connection.prepare(
            "SELECT id,player_name,status,score,max_tile,moves,duration_seconds,board_state,played_at,source,history
             FROM PARTIES WHERE player_name=?1 ORDER BY played_at DESC, id DESC",
        )?;
        let rows = statement.query_map(params![name], row_to_party)?;
        rows.collect()
    }

    pub fn active_for(&self, name: &str) -> rusqlite::Result<Option<Party>> {
        self.connection
            .query_row(
                "SELECT id,player_name,status,score,max_tile,moves,duration_seconds,board_state,played_at,source,history
                 FROM PARTIES WHERE player_name=?1 AND status='in_progress'
                 ORDER BY played_at DESC, id DESC LIMIT 1",
                params![name],
                row_to_party,
            )
            .optional()
    }

    pub fn by_status(&self, status: Status) -> rusqlite::Result<Vec<Party>> {
        let mut statement = self.connection.prepare(
            "SELECT id,player_name,status,score,max_tile,moves,duration_seconds,board_state,played_at,source,history
             FROM PARTIES WHERE status=?1 ORDER BY played_at DESC, id DESC LIMIT 10",
        )?;
        let rows = statement.query_map(params![status.as_str()], row_to_party)?;
        rows.collect()
    }

    pub fn leaderboard(&self) -> rusqlite::Result<Vec<Party>> {
        let mut statement = self.connection.prepare(
            "SELECT id,player_name,status,score,max_tile,moves,duration_seconds,board_state,played_at,source,history
             FROM PARTIES WHERE status='finished' ORDER BY score DESC, id ASC LIMIT 10",
        )?;
        let rows = statement.query_map([], row_to_party)?;
        rows.collect()
    }

    pub fn resumable(&self) -> rusqlite::Result<Vec<Party>> {
        let mut statement = self.connection.prepare(
            "SELECT id,player_name,status,score,max_tile,moves,duration_seconds,board_state,played_at,source,history FROM PARTIES ORDER BY played_at DESC, id DESC"
        )?;
        let rows = statement.query_map([], row_to_party)?;
        rows.collect()
    }
}

fn row_to_party(row: &rusqlite::Row<'_>) -> rusqlite::Result<Party> {
    let status: String = row.get(2)?;
    let source: String = row.get(9)?;
    let board_state: String = row.get(7)?;
    if core::is_board(&serde_json::from_str(&board_state).unwrap_or_default()).is_none() {
        return Err(rusqlite::Error::FromSqlConversionFailure(
            7,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::other("invalid board_state")),
        ));
    }
    Ok(Party {
        id: row.get(0)?,
        player_name: row.get(1)?,
        status: if status == "finished" {
            Status::Finished
        } else {
            Status::InProgress
        },
        score: row.get(3)?,
        max_tile: row.get(4)?,
        moves: row.get(5)?,
        duration_seconds: row.get(6)?,
        board_state,
        played_at: row.get(8)?,
        source: if source == "web" {
            Source::Web
        } else {
            Source::Terminal
        },
        history: serde_json::from_str(&row.get::<_, String>(10)?).map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(
                10,
                rusqlite::types::Type::Text,
                Box::new(error),
            )
        })?,
        save_requested: false,
    })
}

pub fn now_stamp() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

pub fn migrate_legacy(path: &Path, store: &Store) -> rusqlite::Result<usize> {
    if !path.is_file() {
        return Ok(0);
    }
    let Ok(text) = std::fs::read_to_string(path) else {
        return Ok(0);
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Ok(0);
    };
    let Some(entries) = value.get("scores").and_then(|v| v.as_array()) else {
        return Ok(0);
    };
    let mut imported = 0;
    for entry in entries {
        let Some(score) = entry.get("score").and_then(|v| v.as_u64()) else {
            continue;
        };
        let board = entry
            .get("board")
            .and_then(core::is_board)
            .unwrap_or([[0; 4]; 4]);
        let party = Party {
            id: 0,
            player_name: None,
            status: Status::Finished,
            score: score.min(u32::MAX as u64) as u32,
            max_tile: entry
                .get("highest_tile")
                .and_then(|v| v.as_u64())
                .unwrap_or_else(|| core::max_tile(&board) as u64)
                .min(u32::MAX as u64) as u32,
            moves: 0,
            duration_seconds: 0.0,
            board_state: core::board_json(&board),
            played_at: entry
                .get("date")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            source: Source::Terminal,
            history: Vec::new(),
            save_requested: false,
        };
        store.insert(&party)?;
        imported += 1;
    }
    Ok(imported)
}
