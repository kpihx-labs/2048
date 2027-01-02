use crate::game::core::{self, Direction};
use crate::game::display::{label_lines, LabelLine};
use crate::game::layout::{BoardLayout, LayoutError, LayoutOptions, BOARD_SIZE};
use crate::game::session::{Game, Party, Source};
use crate::game::storage::{migrate_legacy, Store};
use crossterm::{
    cursor::MoveTo,
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode},
    execute, queue,
    style::{
        Attribute, Color, Print, ResetColor, SetAttribute, SetBackgroundColor, SetForegroundColor,
    },
    terminal::{
        self, disable_raw_mode, enable_raw_mode, Clear, ClearType, EnterAlternateScreen,
        LeaveAlternateScreen,
    },
};
use std::io::{stdout, Stdout, Write};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct GameUI {
    store: Store,
    game: Game,
    layout_options: LayoutOptions,
    light_tiles: bool,
}

impl GameUI {
    pub fn new() -> Self {
        Self::with_layout(LayoutOptions::default())
    }

    pub fn with_layout(layout_options: LayoutOptions) -> Self {
        let store = Store::open_default().expect("failed to open 2048.sqlite3");
        let legacy = dirs_legacy_json();
        if let Err(error) = migrate_legacy(&legacy, &store) {
            eprintln!("legacy migration skipped: {error}");
        }
        let game = Game::new(0, None, Source::Terminal, now());
        Self {
            store,
            game,
            layout_options,
            light_tiles: light_tiles(),
        }
    }

    pub fn run(&mut self) -> std::io::Result<()> {
        let mut stdout = stdout();

        execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
        enable_raw_mode()?;
        let result = self.run_loop(&mut stdout);
        let raw_result = disable_raw_mode();
        let screen_result = execute!(stdout, DisableMouseCapture, LeaveAlternateScreen);
        result.and(raw_result).and(screen_result)
    }

    fn run_loop(&mut self, stdout: &mut Stdout) -> std::io::Result<()> {
        self.show_welcome_screen(stdout)?;
        loop {
            self.draw_board(stdout)?;
            if self.game.view().game_over {
                self.finish_current();
                if self.show_final_score_screen(stdout)? {
                    break;
                }
                continue;
            }
            match event::read()? {
                Event::Key(key_event) => match key_event.code {
                    KeyCode::Up => self.play_move(Direction::Up),
                    KeyCode::Down => self.play_move(Direction::Down),
                    KeyCode::Left => self.play_move(Direction::Left),
                    KeyCode::Right => self.play_move(Direction::Right),
                    KeyCode::Char(command) if command.eq_ignore_ascii_case(&'w') => {
                        self.play_move(Direction::Up)
                    }
                    KeyCode::Char(command) if command.eq_ignore_ascii_case(&'a') => {
                        self.play_move(Direction::Left)
                    }
                    KeyCode::Char(command) if command.eq_ignore_ascii_case(&'d') => {
                        self.play_move(Direction::Right)
                    }
                    KeyCode::Backspace => {
                        if self.game.undo(now()) {
                            self.persist();
                        }
                    }
                    KeyCode::Char(command) if command.eq_ignore_ascii_case(&'s') => {
                        self.save_action(stdout)?
                    }
                    KeyCode::Char(command)
                        if command.eq_ignore_ascii_case(&'l')
                            || command.eq_ignore_ascii_case(&'c') =>
                    {
                        self.show_leaderboard(stdout)?;
                        self.draw_board(stdout)?;
                    }
                    KeyCode::Char(command) if command.eq_ignore_ascii_case(&'p') => {
                        self.show_parties(stdout)?;
                        self.draw_board(stdout)?;
                    }
                    KeyCode::Char(command) if command.eq_ignore_ascii_case(&'r') => {
                        self.start_new_party();
                    }
                    KeyCode::Char(command) if command.eq_ignore_ascii_case(&'q') => {
                        self.persist();
                        break;
                    }
                    _ => {}
                },
                Event::Resize(_, _) => continue,
                _ => {}
            }
        }
        Ok(())
    }

    fn persist(&mut self) {
        if let Err(error) = self.store.save(&mut self.game.party) {
            eprintln!("save failed: {error}");
        }
    }

    fn play_move(&mut self, direction: Direction) {
        if self.game.play(direction, now()) {
            self.persist();
        }
    }

    fn finish_current(&mut self) {
        self.game.finish(now());
        self.persist();
    }

    fn start_new_party(&mut self) {
        self.game = Game::new(0, None, Source::Terminal, now());
    }

    fn save_action(&mut self, stdout: &mut Stdout) -> std::io::Result<()> {
        if self.game.needs_name() {
            self.ask_name(stdout, false)?;
        }
        self.game.request_save();
        self.game.sync(now());
        self.persist();
        Ok(())
    }

    fn ask_name(&mut self, stdout: &mut Stdout, optional: bool) -> std::io::Result<()> {
        let (width, height) = terminal::size()?;
        let lines = if optional {
            ["New record! Enter your name (optional), or press Enter to stay anonymous."]
        } else {
            ["Enter your name to save:"]
        };
        let start_y = height / 2;
        for (index, line) in lines.iter().enumerate() {
            let x = width.saturating_sub(line.len() as u16) / 2;
            queue!(
                stdout,
                Clear(ClearType::All),
                MoveTo(x, start_y + index as u16),
                SetForegroundColor(Color::Yellow),
                Print(line),
                ResetColor
            )?;
        }
        stdout.flush()?;
        let mut name = String::new();
        loop {
            match event::read()? {
                Event::Key(key) if matches!(key.code, KeyCode::Enter) => break,
                Event::Key(key) => match key.code {
                    KeyCode::Char(c) => {
                        if name.len() < 24 {
                            name.push(c);
                        }
                        queue!(stdout, MoveTo(0, start_y + 2), Print(format!("{name}_   ")))?;
                        stdout.flush()?;
                    }
                    KeyCode::Backspace => {
                        name.pop();
                        queue!(stdout, MoveTo(0, start_y + 2), Print(format!("{name}_   ")))?;
                        stdout.flush()?;
                    }
                    _ => {}
                },
                Event::Resize(_, _) => {}
                _ => {}
            }
        }
        if !optional || !name.trim().is_empty() {
            self.game.set_name(&name);
        }
        Ok(())
    }

    fn show_final_score_screen(&mut self, stdout: &mut Stdout) -> std::io::Result<bool> {
        if self.game.needs_name() {
            self.ask_name(stdout, false)?;
            self.persist();
        }
        loop {
            self.draw_board(stdout)?;
            if let Ok(layout) = BoardLayout::calculate(
                terminal::size()?.0,
                terminal::size()?.1,
                self.layout_options,
            ) {
                self.draw_game_over_overlay(stdout, layout)?;
            }
            stdout.flush()?;
            match event::read()? {
                Event::Resize(_, _) => continue,
                Event::Key(key) => match key.code {
                    KeyCode::Char(command) if command.eq_ignore_ascii_case(&'r') => {
                        self.start_new_party();
                        return Ok(false);
                    }
                    KeyCode::Char(command)
                        if command.eq_ignore_ascii_case(&'l')
                            || command.eq_ignore_ascii_case(&'c') =>
                    {
                        self.show_leaderboard(stdout)?;
                        self.draw_board(stdout)?;
                    }
                    KeyCode::Char(command) if command.eq_ignore_ascii_case(&'p') => {
                        self.show_parties(stdout)?;
                        if !self.game.view().game_over {
                            return Ok(false);
                        }
                        self.draw_board(stdout)?;
                    }
                    KeyCode::Char(command) if command.eq_ignore_ascii_case(&'s') => {
                        self.save_action(stdout)?;
                    }
                    KeyCode::Backspace => {
                        if self.game.undo(now()) {
                            self.persist();
                            return Ok(false);
                        }
                    }
                    KeyCode::Char(command) if command.eq_ignore_ascii_case(&'q') => {
                        return Ok(true)
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }

    fn show_welcome_screen(&self, stdout: &mut Stdout) -> std::io::Result<()> {
        loop {
            let (width, height) = terminal::size()?;
            queue!(stdout, Clear(ClearType::All))?;
            let lines = [
                "2048",
                "Combine equal tiles. Build the 2048 tile.",
                "Arrows: move   Backspace: undo",
                "s: save   p: resume party   l/c: leaderboard   r: restart   q: quit",
                "Press any key to start",
            ];
            let start_y = height.saturating_sub(lines.len() as u16) / 2;
            for (index, line) in lines.iter().enumerate() {
                let x = width.saturating_sub(line.chars().count() as u16) / 2;
                let color = if index == 0 {
                    Color::Yellow
                } else if index == lines.len() - 1 {
                    Color::DarkGrey
                } else {
                    Color::Cyan
                };
                queue!(
                    stdout,
                    MoveTo(x, start_y + index as u16),
                    SetForegroundColor(color),
                    SetAttribute(if index == 0 {
                        Attribute::Bold
                    } else {
                        Attribute::Reset
                    }),
                    Print(line),
                    ResetColor
                )?;
            }
            stdout.flush()?;
            match event::read()? {
                Event::Resize(_, _) => continue,
                Event::Key(_) => return Ok(()),
                _ => {}
            }
        }
    }

    fn draw_board(&self, stdout: &mut Stdout) -> std::io::Result<()> {
        let (width, height) = terminal::size()?;
        queue!(stdout, Clear(ClearType::All))?;
        let layout = match BoardLayout::calculate(width, height, self.layout_options) {
            Ok(layout) => layout,
            Err(error) => {
                self.draw_too_small(stdout, error)?;
                stdout.flush()?;
                return Ok(());
            }
        };
        self.draw_header(stdout, layout)?;
        self.draw_grid(stdout, layout, &self.game.view().board)?;
        self.draw_footer(stdout, layout)?;
        stdout.flush()
    }

    fn draw_header(&self, stdout: &mut Stdout, layout: BoardLayout) -> std::io::Result<()> {
        let best = self
            .store
            .leaderboard()
            .unwrap_or_default()
            .first()
            .map_or(0, |party| party.score);
        let title = format!(
            "2048  |  SCORE {}  |  BEST {}  |  {} {}x{}",
            self.game.party.score,
            best,
            layout.mode.name(),
            layout.tile_width,
            layout.tile_height
        );
        let title = truncate(&title, layout.board_width as usize);
        let title_x = layout.board_x + layout.board_width.saturating_sub(title.len() as u16) / 2;
        let controls = truncate(
            "Arrows/WAD move  Backspace undo  s save  p resume  l/c scores  r restart  q quit",
            layout.board_width as usize,
        );
        let controls_x =
            layout.board_x + layout.board_width.saturating_sub(controls.len() as u16) / 2;
        queue!(
            stdout,
            MoveTo(title_x, layout.content_y),
            SetAttribute(Attribute::Bold),
            SetForegroundColor(Color::Yellow),
            Print(title),
            SetAttribute(Attribute::Reset),
            MoveTo(controls_x, layout.content_y + 1),
            SetForegroundColor(Color::Cyan),
            Print(controls),
            MoveTo(layout.board_x, layout.content_y + 2),
            Print("─".repeat(layout.board_width as usize)),
            ResetColor
        )?;
        Ok(())
    }

    fn draw_grid(
        &self,
        stdout: &mut Stdout,
        layout: BoardLayout,
        board: &[[u32; 4]; 4],
    ) -> std::io::Result<()> {
        for row in 0..=BOARD_SIZE {
            self.draw_border(stdout, layout, row)?;
            if row == BOARD_SIZE {
                break;
            }
            for inner_y in 0..layout.tile_height {
                let y = layout.board_y + row * (layout.tile_height + 1) + inner_y + 1;
                queue!(stdout, MoveTo(layout.board_x, y), Print("│"))?;
                for column in 0..BOARD_SIZE {
                    self.draw_tile_row(
                        stdout,
                        layout,
                        board,
                        row as usize,
                        column as usize,
                        inner_y,
                    )?;
                    queue!(stdout, Print("│"))?;
                }
            }
        }
        Ok(())
    }

    fn draw_border(
        &self,
        stdout: &mut Stdout,
        layout: BoardLayout,
        row: u16,
    ) -> std::io::Result<()> {
        let (left, middle, right) = if row == 0 {
            ('┌', '┬', '┐')
        } else if row == BOARD_SIZE {
            ('└', '┴', '┘')
        } else {
            ('├', '┼', '┤')
        };
        let y = layout.board_y + row * (layout.tile_height + 1);
        let mut line = String::new();
        line.push(left);
        for column in 0..BOARD_SIZE {
            line.push_str(&"─".repeat(layout.tile_width as usize));
            line.push(if column + 1 == BOARD_SIZE {
                right
            } else {
                middle
            });
        }
        queue!(
            stdout,
            MoveTo(layout.board_x, y),
            SetForegroundColor(Color::DarkGrey),
            Print(line),
            ResetColor
        )?;
        Ok(())
    }

    fn draw_tile_row(
        &self,
        stdout: &mut Stdout,
        layout: BoardLayout,
        board: &[[u32; 4]; 4],
        row: usize,
        column: usize,
        inner_y: u16,
    ) -> std::io::Result<()> {
        let value = board[row][column] as u16;
        let (foreground, background) = tile_colors(value, self.light_tiles);
        let labels = if value == 0 {
            Vec::new()
        } else {
            label_lines(value, layout.tile_width, layout.tile_height)
        };
        let content = tile_row_content(layout.tile_width, inner_y, &labels);
        let x = layout.board_x + 1 + column as u16 * (layout.tile_width + 1);
        let y = layout.board_y + row as u16 * (layout.tile_height + 1) + inner_y + 1;
        if value == 0 {
            queue!(
                stdout,
                MoveTo(x, y),
                SetBackgroundColor(Color::Rgb {
                    r: 0x41,
                    g: 0x4c,
                    b: 0x5c,
                }),
                Print(content),
                ResetColor
            )?;
        } else {
            queue!(
                stdout,
                MoveTo(x, y),
                SetBackgroundColor(background),
                SetForegroundColor(foreground),
                SetAttribute(Attribute::Bold),
                Print(content),
                SetAttribute(Attribute::Reset),
                ResetColor
            )?;
        }
        Ok(())
    }

    fn draw_footer(&self, stdout: &mut Stdout, layout: BoardLayout) -> std::io::Result<()> {
        let message = if self.game.view().won && !self.game.view().game_over {
            "You reached 2048. Keep going."
        } else if self.game.view().game_over {
            "No moves remain."
        } else {
            "The board follows this pane and redraws when it is resized."
        };
        let message = truncate(message, layout.board_width as usize);
        let x = layout.board_x + layout.board_width.saturating_sub(message.len() as u16) / 2;
        queue!(
            stdout,
            MoveTo(x, layout.footer_y + 1),
            SetForegroundColor(if self.game.view().won {
                Color::Green
            } else {
                Color::DarkGrey
            }),
            Print(message),
            ResetColor
        )?;
        Ok(())
    }

    fn draw_too_small(&self, stdout: &mut Stdout, error: LayoutError) -> std::io::Result<()> {
        let lines = [
            "Terminal too small for this layout".to_string(),
            format!(
                "Need {}x{}, have {}x{}",
                error.required_width,
                error.required_height,
                error.actual_width,
                error.actual_height
            ),
            "Resize the pane or choose --layout compact".to_string(),
        ];
        let start_y = error.actual_height.saturating_sub(lines.len() as u16) / 2;
        for (index, line) in lines.iter().enumerate() {
            let x = error.actual_width.saturating_sub(line.len() as u16) / 2;
            queue!(
                stdout,
                MoveTo(x, start_y + index as u16),
                SetForegroundColor(if index == 0 { Color::Red } else { Color::White }),
                Print(line),
                ResetColor
            )?;
        }
        Ok(())
    }

    fn draw_game_over_overlay(
        &self,
        stdout: &mut Stdout,
        layout: BoardLayout,
    ) -> std::io::Result<()> {
        let width = layout.board_width.saturating_sub(2).min(48);
        let height = 9;
        if width < 20 || layout.board_height < height {
            return Ok(());
        }
        let x = layout.board_x + layout.board_width.saturating_sub(width) / 2;
        let y = layout.board_y + layout.board_height.saturating_sub(height) / 2;
        let inner = width.saturating_sub(2) as usize;
        let lines = [
            center_text("GAME OVER", inner),
            center_text(&format!("SCORE {}", self.game.party.score), inner),
            center_text("r          new game", inner),
            center_text("p          resume party", inner),
            center_text("l/c        leaderboard", inner),
            center_text("q          quit", inner),
            center_text("backspace  undo", inner),
        ];
        queue!(
            stdout,
            SetBackgroundColor(Color::DarkRed),
            SetForegroundColor(Color::White),
            SetAttribute(Attribute::Bold),
            MoveTo(x, y),
            Print(format!("┌{}┐", "─".repeat(inner)))
        )?;
        for (row, line) in lines.iter().enumerate() {
            queue!(
                stdout,
                MoveTo(x, y + row as u16 + 1),
                Print(format!("│{}│", line))
            )?;
        }
        queue!(
            stdout,
            MoveTo(x, y + height - 1),
            Print(format!("└{}┘", "─".repeat(inner))),
            SetAttribute(Attribute::Reset),
            ResetColor
        )?;
        Ok(())
    }

    fn show_leaderboard(&mut self, stdout: &mut Stdout) -> std::io::Result<()> {
        let rows = self.store.leaderboard().unwrap_or_default();
        self.show_parties_list(stdout, &rows, "LEADERBOARD", false)
    }

    fn show_parties(&mut self, stdout: &mut Stdout) -> std::io::Result<()> {
        let rows = self.store.resumable().unwrap_or_default();
        self.show_parties_list(stdout, &rows, "SAVED PARTIES", true)
    }

    fn show_parties_list(
        &mut self,
        stdout: &mut Stdout,
        rows: &[Party],
        title: &str,
        resume: bool,
    ) -> std::io::Result<()> {
        let mut selected = 0_usize;
        loop {
            let (width, height) = terminal::size()?;
            let table_width = 68_u16.min(width);
            let x = width.saturating_sub(table_width) / 2;
            queue!(stdout, Clear(ClearType::All))?;
            queue!(
                stdout,
                MoveTo(x, 1),
                SetAttribute(Attribute::Bold),
                SetForegroundColor(Color::Yellow),
                Print(title),
                SetAttribute(Attribute::Reset),
                ResetColor
            )?;
            if rows.is_empty() {
                queue!(stdout, MoveTo(x, 3), Print("No saved parties yet."))?;
            }
            for (index, party) in rows.iter().enumerate() {
                let name = party.player_name.as_deref().unwrap_or("Anonyme");
                let line = truncate(
                    &format!(
                        "{:>2}. {:.<14} {:>8} pts  tile {:>5}  {}",
                        index + 1,
                        name,
                        party.score,
                        party.max_tile,
                        party.played_at
                    ),
                    table_width as usize,
                );
                queue!(
                    stdout,
                    MoveTo(x, 3 + index as u16),
                    SetBackgroundColor(if index == selected {
                        Color::DarkYellow
                    } else {
                        Color::Reset
                    }),
                    SetForegroundColor(if index == selected {
                        Color::Black
                    } else {
                        Color::White
                    }),
                    Print(format!("{line:<width$}", width = table_width as usize)),
                    ResetColor
                )?;
            }
            queue!(
                stdout,
                MoveTo(x, height.saturating_sub(2)),
                SetForegroundColor(Color::DarkGrey),
                Print(truncate(
                    if resume {
                        "↑↓ select   Enter resume   Q back"
                    } else {
                        "↑↓ select   Enter / click board   Q back"
                    },
                    table_width as usize
                )),
                ResetColor
            )?;
            stdout.flush()?;
            match event::read()? {
                Event::Resize(_, _) => continue,
                Event::Key(key) => match key.code {
                    KeyCode::Up => selected = selected.saturating_sub(1),
                    KeyCode::Down => {
                        selected = (selected + 1).min(rows.len().saturating_sub(1));
                    }
                    KeyCode::Enter if !rows.is_empty() => {
                        if resume {
                            self.game = crate::game::game(rows[selected].clone(), now());
                            return Ok(());
                        }
                        show_party_board(stdout, &rows[selected], self.layout_options)?;
                    }
                    KeyCode::Char(command) if command.eq_ignore_ascii_case(&'q') => return Ok(()),
                    _ => {}
                },
                Event::Mouse(mouse) => match mouse.kind {
                    event::MouseEventKind::ScrollUp => selected = selected.saturating_sub(1),
                    event::MouseEventKind::ScrollDown => {
                        selected = (selected + 1).min(rows.len().saturating_sub(1));
                    }
                    event::MouseEventKind::Down(event::MouseButton::Left)
                        if mouse.column >= x
                            && mouse.column < x + table_width
                            && mouse.row >= 3
                            && mouse.row < 3 + rows.len() as u16 =>
                    {
                        let index = (mouse.row - 3) as usize;
                        if index < rows.len() {
                            if resume {
                                self.game = crate::game::game(rows[index].clone(), now());
                                return Ok(());
                            }
                            show_party_board(stdout, &rows[index], self.layout_options)?;
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }
}

fn show_party_board(
    stdout: &mut Stdout,
    party: &Party,
    layout_options: LayoutOptions,
) -> std::io::Result<()> {
    let board = core::is_board(&serde_json::from_str(&party.board_state).unwrap_or_default())
        .unwrap_or([[0; 4]; 4]);
    let name = party.player_name.as_deref().unwrap_or("Anonyme");
    loop {
        let (width, height) = terminal::size()?;
        queue!(stdout, Clear(ClearType::All))?;
        if let Ok(layout) = BoardLayout::calculate(width, height, layout_options) {
            let title = truncate(
                &format!(
                    "{}  |  {} pts  |  max tile {}  |  {}",
                    name, party.score, party.max_tile, party.played_at
                ),
                layout.board_width as usize,
            );
            let title_x =
                layout.board_x + layout.board_width.saturating_sub(title.len() as u16) / 2;
            queue!(
                stdout,
                MoveTo(title_x, layout.content_y),
                SetAttribute(Attribute::Bold),
                SetForegroundColor(Color::Yellow),
                Print(title),
                SetAttribute(Attribute::Reset),
                MoveTo(layout.board_x, layout.content_y + 2),
                Print("─".repeat(layout.board_width as usize)),
                ResetColor
            )?;
            for row in 0..=BOARD_SIZE {
                let y = layout.board_y + row * (layout.tile_height + 1);
                let mut line = String::new();
                if row == 0 {
                    line.push('┌');
                } else if row == BOARD_SIZE {
                    line.push('└');
                } else {
                    line.push('├');
                }
                for col in 0..BOARD_SIZE {
                    line.push_str(&"─".repeat(layout.tile_width as usize));
                    line.push(if col + 1 == BOARD_SIZE {
                        if row == 0 {
                            '┐'
                        } else if row == BOARD_SIZE {
                            '┘'
                        } else {
                            '┤'
                        }
                    } else {
                        if row == 0 {
                            '┬'
                        } else if row == BOARD_SIZE {
                            '┴'
                        } else {
                            '┼'
                        }
                    });
                }
                queue!(
                    stdout,
                    MoveTo(layout.board_x, y),
                    SetForegroundColor(Color::DarkGrey),
                    Print(line),
                    ResetColor
                )?;
                if row < BOARD_SIZE {
                    for inner_y in 0..layout.tile_height {
                        let y = y + inner_y + 1;
                        queue!(stdout, MoveTo(layout.board_x, y), Print("│"))?;
                        for col in 0..BOARD_SIZE {
                            let value = board[row as usize][col as usize] as u16;
                            let (fg, bg) = tile_colors(value, light_tiles());
                            let labels = if value == 0 {
                                Vec::new()
                            } else {
                                label_lines(value, layout.tile_width, layout.tile_height)
                            };
                            let content = tile_row_content(layout.tile_width, inner_y, &labels);
                            let x = layout.board_x + 1 + col * (layout.tile_width + 1);
                            queue!(
                                stdout,
                                MoveTo(x, y),
                                SetBackgroundColor(bg),
                                SetForegroundColor(fg),
                                SetAttribute(Attribute::Bold),
                                Print(content),
                                SetAttribute(Attribute::Reset),
                                ResetColor,
                                MoveTo(
                                    layout.board_x
                                        + 1
                                        + col * (layout.tile_width + 1)
                                        + layout.tile_width,
                                    y
                                ),
                                Print("│")
                            )?;
                        }
                    }
                }
            }
            queue!(
                stdout,
                MoveTo(layout.board_x, layout.footer_y),
                SetForegroundColor(Color::DarkGrey),
                Print(truncate(
                    &format!(
                        "{}  |  {} pts  |  max tile {}  |  {}",
                        name, party.score, party.max_tile, party.played_at
                    ),
                    layout.board_width as usize
                )),
                MoveTo(layout.board_x, layout.footer_y + 1),
                Print(truncate("Q / Enter back", layout.board_width as usize)),
                ResetColor
            )?;
        }
        stdout.flush()?;
        match event::read()? {
            Event::Resize(_, _) => continue,
            Event::Key(key)
                if matches!(key.code, KeyCode::Enter)
                    || matches!(key.code, KeyCode::Char(c) if c.eq_ignore_ascii_case(&'q')) =>
            {
                return Ok(())
            }
            _ => {}
        }
    }
}

impl Default for GameUI {
    fn default() -> Self {
        Self::new()
    }
}

fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

fn dirs_legacy_json() -> std::path::PathBuf {
    let home = std::env::var_os("HOME").unwrap_or_default();
    std::path::PathBuf::from(home).join(".local/share/2048/high-scores.json")
}

fn tile_row_content(width: u16, y: u16, labels: &[LabelLine]) -> String {
    if let Some(label) = labels.iter().find(|line| line.y == y) {
        let right = width.saturating_sub(label.x + label.text.chars().count() as u16);
        format!(
            "{}{}{}",
            " ".repeat(label.x as usize),
            label.text,
            " ".repeat(right as usize)
        )
    } else {
        " ".repeat(width as usize)
    }
}

fn light_tiles() -> bool {
    match std::env::var("PI_UI_THEME").as_deref() {
        Ok("light") => true,
        Ok("dark") => false,
        _ => std::env::var("COLORFGBG")
            .ok()
            .and_then(|value| value.rsplit(';').next()?.parse::<u8>().ok())
            .is_some_and(|background| matches!(background, 7 | 9..=15)),
    }
}

fn rgb(hex: u32) -> Color {
    Color::Rgb {
        r: (hex >> 16) as u8,
        g: (hex >> 8) as u8,
        b: hex as u8,
    }
}

fn tile_colors(value: u16, light: bool) -> (Color, Color) {
    const OBSIDIAN: [(u32, u32); 12] = [
        (0xffffff, 0x222c38),
        (0x090d13, 0x7fb3d5),
        (0xffffff, 0x175269),
        (0x090d13, 0x69c3ae),
        (0xffffff, 0x286047),
        (0x090d13, 0xc8cf70),
        (0xffffff, 0x886017),
        (0x090d13, 0xffd36b),
        (0xffffff, 0xa34229),
        (0x090d13, 0xf5a982),
        (0xffffff, 0x8a2338),
        (0x090d13, 0xf4bdcc),
    ];
    const BRUME: [(u32, u32); 12] = [
        (0x090d13, 0xd4dde6),
        (0x090d13, 0xa1cce8),
        (0xffffff, 0x3b7c9b),
        (0x16202b, 0x89d4be),
        (0xffffff, 0x2d6f52),
        (0x16202b, 0xb5c05a),
        (0xffffff, 0x755318),
        (0x090d13, 0xffe194),
        (0xffffff, 0xa3402a),
        (0x090d13, 0xffc1a4),
        (0xffffff, 0x841c35),
        (0x090d13, 0xef9db6),
    ];
    let tier = (value as f64).log2().round().max(1.0) as usize;
    let (fg, bg) = if light { BRUME } else { OBSIDIAN }[tier.saturating_sub(1).min(11)];
    (rgb(fg), rgb(bg))
}

fn center_text(text: &str, width: usize) -> String {
    let pad = width.saturating_sub(text.chars().count()) / 2;
    format!(
        "{}{}{}",
        " ".repeat(pad),
        text,
        " ".repeat(width.saturating_sub(pad + text.chars().count()))
    )
}

fn truncate(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        text.to_string()
    } else if width <= 1 {
        " ".repeat(width)
    } else {
        format!(
            "{}…",
            text.chars()
                .take(width.saturating_sub(1))
                .collect::<String>()
        )
    }
}
