use std::io::{stdout, IsTerminal};
use terminal_2048::cli::{help, parse_args, CliAction};
use terminal_2048::game::ui::GameUI;

fn main() -> std::io::Result<()> {
    let action = match parse_args(std::env::args()) {
        Ok(action) => action,
        Err(error) => {
            eprintln!("error: {error}\n\n{}", help());
            std::process::exit(2);
        }
    };

    match action {
        CliAction::Help => {
            println!("{}", help());
            Ok(())
        }
        CliAction::Version => {
            println!("2048 {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        CliAction::ClearDatabase => {
            let store = terminal_2048::game::storage::Store::open_default()
                .map_err(std::io::Error::other)?;
            let count = store.clear().map_err(std::io::Error::other)?;
            println!("Deleted {count} saved games and scores.");
            Ok(())
        }
        CliAction::Run(layout) => {
            if !stdout().is_terminal() {
                eprintln!("Not running in an interactive terminal.");
                eprintln!("This game requires an interactive terminal to run.");
                return Ok(());
            }
            GameUI::with_layout(layout).run()
        }
    }
}
