//! Terminal capabilities and styling.

use std::fmt;
use std::io::{IsTerminal, Stderr, Stdout};

use anstream::{AutoStream, ColorChoice};
use anstyle::{AnsiColor, Effects, Style};

use crate::cli::{ColorMode, GlobalArgs, OutputFormat};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Heading,
    Info,
    Success,
    Warning,
    Error,
    Dim,
}

impl Tone {
    fn style(self) -> Style {
        match self {
            Self::Heading => AnsiColor::Cyan.on_default().effects(Effects::BOLD),
            Self::Info => AnsiColor::Cyan.on_default(),
            Self::Success => AnsiColor::Green.on_default(),
            Self::Warning => AnsiColor::Yellow.on_default(),
            Self::Error => AnsiColor::Red.on_default().effects(Effects::BOLD),
            Self::Dim => Style::new().effects(Effects::DIMMED),
        }
    }
}

/// Displays `text` in a tone. The stream strips the escape codes when color is off.
pub struct Paint<'a>(pub Option<Tone>, pub &'a str);

impl fmt::Display for Paint<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Some(tone) => {
                let style = tone.style();
                write!(f, "{style}{}{style:#}", self.1)
            }
            None => f.write_str(self.1),
        }
    }
}

pub fn paint(tone: Tone, text: &str) -> Paint<'_> {
    Paint(Some(tone), text)
}

/// The two output streams and what the process is attached to.
pub struct Terminal {
    pub out: AutoStream<Stdout>,
    pub err: AutoStream<Stderr>,
    pub format: OutputFormat,
    pub non_interactive: bool,
    stdin_tty: bool,
    stdout_tty: bool,
    stderr_tty: bool,
}

impl Terminal {
    pub fn new(global: &GlobalArgs) -> Self {
        let choice = match (
            global.color,
            global.output.is_human(),
            global.non_interactive,
        ) {
            (_, false, _) | (ColorMode::Never, _, _) | (ColorMode::Auto, _, true) => {
                ColorChoice::Never
            }
            (ColorMode::Always, _, _) => ColorChoice::Always,
            (ColorMode::Auto, _, false) => ColorChoice::Auto,
        };
        Self {
            out: AutoStream::new(std::io::stdout(), choice),
            err: AutoStream::new(std::io::stderr(), choice),
            format: global.output,
            non_interactive: global.non_interactive,
            stdin_tty: std::io::stdin().is_terminal(),
            stdout_tty: std::io::stdout().is_terminal(),
            stderr_tty: std::io::stderr().is_terminal(),
        }
    }

    /// Columns available to tables, only when stdout is a terminal. Piped output is never truncated.
    pub fn width(&self) -> Option<usize> {
        if !self.stdout_tty {
            return None;
        }
        terminal_size::terminal_size().map(|(width, _)| usize::from(width.0))
    }

    /// Advisory banners are for people reading a terminal, never for scripts.
    pub fn shows_banners(&self) -> bool {
        self.format.is_human() && !self.non_interactive
    }

    pub fn can_prompt(&self) -> bool {
        !self.non_interactive && self.stdin_tty && self.stderr_tty
    }

    pub fn can_animate(&self) -> bool {
        self.format.is_human() && !self.non_interactive && self.stderr_tty
    }

    pub fn has_tty(&self) -> bool {
        self.stdin_tty && self.stdout_tty
    }
}
