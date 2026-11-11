//! Prompts and progress animation. Only used when a person is at the terminal.

use std::io::{self, BufRead, Write};
use std::time::Duration;

use indicatif::{ProgressBar, ProgressDrawTarget, ProgressStyle};

use crate::terminal::Terminal;

/// Asks a yes/no question on stderr so stdout stays clean. Anything but `y` or `yes` is a no.
pub fn confirm(term: &mut Terminal, question: &str) -> io::Result<bool> {
    write!(term.err, "{question} [y/N] ")?;
    term.err.flush()?;
    let mut answer = String::new();
    io::stdin().lock().read_line(&mut answer)?;
    Ok(matches!(
        answer.trim().to_ascii_lowercase().as_str(),
        "y" | "yes"
    ))
}

/// Step-by-step progress on stderr for slow live work. Scripts and JSON callers see nothing unless
/// they ask for `--progress-events`.
pub enum Steps {
    Spinner(ProgressBar, Option<String>),
    Lines,
    Events,
    Silent,
}

impl Steps {
    pub fn new(term: &Terminal) -> Self {
        if term.progress_events {
            Self::Events
        } else if term.can_animate() {
            let style = ProgressStyle::with_template("{spinner:.cyan} {msg} {elapsed:.dim}")
                .unwrap_or_else(|_| ProgressStyle::default_spinner());
            let bar =
                ProgressBar::with_draw_target(None, ProgressDrawTarget::stderr()).with_style(style);
            bar.enable_steady_tick(Duration::from_millis(100));
            Self::Spinner(bar, None)
        } else if term.shows_banners() {
            Self::Lines
        } else {
            Self::Silent
        }
    }

    pub fn step(&mut self, message: &str) {
        match self {
            Self::Spinner(bar, current) => {
                if let Some(done) = current.take() {
                    bar.println(format!("  ✓ {done}"));
                }
                bar.reset_elapsed();
                bar.set_message(message.to_owned());
                *current = Some(message.to_owned());
            }
            Self::Lines => eprintln!("{message}..."),
            Self::Events => eprintln!("{}", serde_json::json!({ "progress": message })),
            Self::Silent => {}
        }
    }

    /// Marks the last step complete and clears the spinner before another program owns the terminal.
    pub fn done(mut self) {
        if let Self::Spinner(bar, current) = &mut self
            && let Some(done) = current.take()
        {
            bar.println(format!("  ✓ {done}"));
        }
    }
}

impl Drop for Steps {
    fn drop(&mut self) {
        if let Self::Spinner(bar, current) = self {
            if let Some(failed) = current.take() {
                bar.println(format!("  ✗ {failed}"));
            }
            bar.finish_and_clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::Steps;
    use crate::{cli::Cli, terminal::Terminal};

    fn steps(args: &[&str]) -> Steps {
        let cli = Cli::try_parse_from(args).unwrap();
        Steps::new(&Terminal::new(&cli.global))
    }

    #[test]
    fn machine_callers_never_get_progress_on_stderr() {
        assert!(matches!(
            steps(&["tux", "-o", "json", "version"]),
            Steps::Silent
        ));
        assert!(matches!(
            steps(&["tux", "--non-interactive", "version"]),
            Steps::Silent
        ));
    }

    #[test]
    fn tools_can_opt_in_to_progress_events() {
        assert!(matches!(
            steps(&[
                "tux",
                "-o",
                "json",
                "--non-interactive",
                "--progress-events",
                "version"
            ]),
            Steps::Events
        ));
    }
}
