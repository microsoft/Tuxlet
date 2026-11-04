//! Interactive terminal UI for the Tuxlet CLI demo.
//!
//! `App` holds all state and reacts to key events and ticks; `ui` only draws it. That split keeps
//! the behavior testable without a terminal.

mod actions;
mod app;
mod modal;
mod rows;
#[cfg(test)]
mod tests;
mod theme;
mod ui;
mod view;

use std::time::{Duration, Instant};

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyEventKind};
use tuxlet_core::{MockService, NoticeScenario};

use crate::app::App;

/// How long to wait for input before ticking, which sets the pace of simulated progress.
const POLL: Duration = Duration::from_millis(100);

/// Runs the TUI until the user quits. The terminal is restored on every exit path, including panics.
pub fn run(service: MockService, scenario: NoticeScenario) -> anyhow::Result<()> {
    let mut app = App::new(service, scenario);
    let mut terminal = ratatui::init();
    let result = event_loop(&mut terminal, &mut app);
    ratatui::restore();
    result
}

fn event_loop(terminal: &mut DefaultTerminal, app: &mut App) -> anyhow::Result<()> {
    while !app.quit {
        terminal.draw(|frame| ui::draw(frame, app))?;
        if event::poll(POLL)?
            && let Event::Key(key) = event::read()?
            && matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat)
        {
            app.on_key(key);
        }
        app.on_tick(Instant::now());
    }
    Ok(())
}
