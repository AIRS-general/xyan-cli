//! Minimal terminal UI shell for the MVP, including transcript rendering,
//! composer input, and basic keyboard handling.

use std::io;

use crossterm::event::{self, Event, KeyCode, KeyModifiers};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::widgets::{Block, Borders, Paragraph};

#[derive(Debug, Default)]
/// Owns the minimal terminal UI state for the interactive MVP.
pub struct TuiApp {
    composer: String,
    transcript: Vec<String>,
}

impl TuiApp {
    /// Starts the terminal UI event loop and renders until the user exits.
    pub fn run(&mut self) -> anyhow::Result<()> {
        enable_raw_mode()?;
        let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;

        loop {
            terminal.draw(|frame| {
                let chunks = Layout::default()
                    .direction(Direction::Vertical)
                    .constraints([
                        Constraint::Min(3),
                        Constraint::Length(3),
                        Constraint::Length(1),
                    ])
                    .split(frame.area());

                let transcript = self.transcript.join("\n\n");
                frame.render_widget(
                    Paragraph::new(transcript)
                        .block(Block::new().borders(Borders::ALL).title("Session")),
                    chunks[0],
                );
                frame.render_widget(
                    Paragraph::new(self.composer.as_str())
                        .block(Block::new().borders(Borders::ALL).title("Composer")),
                    chunks[1],
                );
                frame.render_widget(Paragraph::new("Ctrl+C quit | Enter submit"), chunks[2]);
            })?;

            if let Event::Key(key) = event::read()? {
                match (key.code, key.modifiers) {
                    (KeyCode::Char('c'), KeyModifiers::CONTROL) => break,
                    (KeyCode::Enter, _) => {
                        if !self.composer.trim().is_empty() {
                            self.transcript
                                .push(format!("You: {}", self.composer.trim()));
                            self.transcript.push("Assistant: TUI model loop is not wired yet. Use `xyan exec` for the MVP path.".to_string());
                            self.composer.clear();
                        }
                    }
                    (KeyCode::Backspace, _) => {
                        self.composer.pop();
                    }
                    (KeyCode::Char(value), _) => self.composer.push(value),
                    _ => {}
                }
            }
        }

        disable_raw_mode()?;
        Ok(())
    }
}
