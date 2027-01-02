use std::io::{self, Read};
use std::path::Path;
use terminal_2048::game::session::{Party, Source, Status};
use terminal_2048::game::storage::Store;

fn run() -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).ok_or("missing database path")?;
    let mut input = String::new();
    io::stdin().read_to_string(&mut input)?;
    let request: serde_json::Value = serde_json::from_str(&input)?;
    let store = Store::open(Path::new(&path))?;
    let operation = request["operation"].as_str().ok_or("missing operation")?;
    let output = match operation {
        "active" => serde_json::to_value(store.by_status(Status::InProgress)?)?,
        "resumable" => serde_json::to_value(store.resumable()?)?,
        "leaderboard" => serde_json::to_value(store.leaderboard()?)?,
        "name" => {
            let name = request["name"].as_str().ok_or("missing name")?;
            let parties = store.by_name(name)?;
            serde_json::to_value(parties)?
        }
        "get" => serde_json::to_value(store.get(request["id"].as_i64().ok_or("missing id")?)?)?,
        "create" | "update" => {
            let mut party: Party = serde_json::from_value(request["party"].clone())?;
            if operation == "create" {
                party.source = Source::Web;
            } else {
                let old = store.get(party.id)?.ok_or("party not found")?;
                party.played_at = old.played_at;
                party.source = old.source;
            }
            if !store.save(&mut party)? {
                return Err("party is not eligible for persistence".into());
            }
            serde_json::to_value(store.get(party.id)?)?
        }
        _ => return Err("unknown operation".into()),
    };
    Ok(output)
}

fn main() {
    match run() {
        Ok(value) => println!("{value}"),
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}
