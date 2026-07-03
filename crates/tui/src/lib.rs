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
    /// Runs the minimal terminal UI loop until the user exits.
    ///
    /// This enables terminal raw mode (so key presses are delivered immediately),
    /// then continuously:
    /// - draws the transcript + composer widgets, and
    /// - blocks on `crossterm` for the next key event to update local state.
    ///
    /// Exits on Ctrl+C, and always disables raw mode before returning.
    pub fn run(&mut self) -> anyhow::Result<()> {
        // Raw mode disables line buffering and most terminal-side key handling, so the app can
        // react to keystrokes without waiting for Enter.
        enable_raw_mode()?;

        // `ratatui` renders to a backend; `CrosstermBackend` writes to stdout.
        let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;

        loop {
            terminal.draw(|frame| {
                // Split the screen vertically into:
                // - transcript (grows)
                // - composer (fixed)
                // - status/help line (fixed)
                let chunks = Layout::default()
                    .direction(Direction::Vertical)
                    .constraints([
                        Constraint::Min(3),
                        Constraint::Length(3),
                        Constraint::Length(1),
                    ])
                    .split(frame.area());

                // Join the transcript into a single string with blank lines between turns.
                let transcript = self.transcript.join("\n\n");

                // draws a Paragraph widget into the rectangle chunks[0]
                //  .block(...).title(...): adds a border and title to the widget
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

            // Block until the next terminal event. This MVP only handles key events.
            if let Event::Key(key) = event::read()? {
                match (key.code, key.modifiers) {
                    (KeyCode::Char('c'), KeyModifiers::CONTROL) => break, // Ctrl+C quits the loop
                    (KeyCode::Enter, _) => {
                        // Enter submits the composer text

                        if !self.composer.trim().is_empty() {
                            // In the MVP, we append the user's text to the transcript and insert a
                            // placeholder assistant turn. A future integration will stream model
                            // output into the transcript instead.
                            self.transcript
                                .push(format!("You: {}", self.composer.trim()));
                            self.transcript.push("Assistant: TUI model loop is not wired yet. Use `xyan exec` for the MVP path.".to_string());
                            self.composer.clear();
                        }
                    }
                    (KeyCode::Backspace, _) => {
                        // Backspace removes the last Unicode scalar value from the composer.
                        self.composer.pop();
                    }
                    (KeyCode::Char(value), _) => self.composer.push(value), // append character to composer
                    _ => {}  // catch-all fallback, do nothing
                }
            }
        }

        // Restore canonical terminal mode before returning to the caller.
        disable_raw_mode()?;
        Ok(())
    }
}
