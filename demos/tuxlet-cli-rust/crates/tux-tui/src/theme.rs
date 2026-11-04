//! Colors shared by every view.

use ratatui::style::{Color, Modifier, Style};

/// How a row or message should be colored, independent of its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Health {
    Plain,
    Good,
    Active,
    Warn,
    Bad,
    Muted,
}

impl Health {
    pub fn style(self) -> Style {
        match self {
            Self::Plain => Style::new(),
            Self::Good => Style::new().fg(Color::Green),
            Self::Active => Style::new().fg(Color::Cyan),
            Self::Warn => Style::new().fg(Color::Yellow),
            Self::Bad => Style::new().fg(Color::Red),
            Self::Muted => Style::new().fg(Color::DarkGray),
        }
    }
}

pub fn heading() -> Style {
    Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)
}

pub fn dim() -> Style {
    Style::new().fg(Color::DarkGray)
}

pub fn bold() -> Style {
    Style::new().add_modifier(Modifier::BOLD)
}
