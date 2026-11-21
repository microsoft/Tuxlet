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

pub fn select_yubikey(
    buses: &[String],
    can_prompt: bool,
    mut input: impl BufRead,
    mut output: impl Write,
) -> anyhow::Result<String> {
    match buses {
        [] => anyhow::bail!("No eligible YubiKey found; run `usbipd list`."),
        [bus] => return Ok(bus.clone()),
        _ => {}
    }
    if !can_prompt {
        anyhow::bail!(
            "Multiple eligible YubiKeys found ({}). Select one with --bus-id BUS_ID.",
            buses.join(", ")
        );
    }
    writeln!(output, "Select a YubiKey to forward:")?;
    for (index, bus) in buses.iter().enumerate() {
        writeln!(output, "  {}. {bus}", index + 1)?;
    }
    write!(output, "Device number (Enter to cancel): ")?;
    output.flush()?;
    let mut answer = String::new();
    input.read_line(&mut answer)?;
    if answer.trim().is_empty() {
        anyhow::bail!("Cancelled. No YubiKey forwarding started.");
    }
    answer
        .trim()
        .parse::<usize>()
        .ok()
        .and_then(|index| index.checked_sub(1))
        .and_then(|index| buses.get(index))
        .cloned()
        .ok_or_else(|| {
            anyhow::anyhow!("Invalid selection; choose a listed number or use --bus-id.")
        })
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

    use super::{Steps, select_yubikey};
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

    #[test]
    fn single_yubikey_is_selected_without_prompting() {
        let mut output = Vec::new();
        let bus = select_yubikey(
            &["1-2".into()],
            false,
            std::io::Cursor::new(b""),
            &mut output,
        )
        .unwrap();
        assert_eq!(bus, "1-2");
        assert!(output.is_empty());
    }

    #[test]
    fn multiple_yubikeys_prompt_and_return_the_selected_bus() {
        let mut output = Vec::new();
        let bus = select_yubikey(
            &["1-2".into(), "2-3".into()],
            true,
            std::io::Cursor::new(b"2\n"),
            &mut output,
        )
        .unwrap();
        assert_eq!(bus, "2-3");
        let text = String::from_utf8(output).unwrap();
        assert!(text.contains("1. 1-2"));
        assert!(text.contains("2. 2-3"));
    }

    #[test]
    fn multiple_yubikeys_without_a_terminal_require_an_explicit_bus() {
        let mut output = Vec::new();
        let error = select_yubikey(
            &["1-2".into(), "2-3".into()],
            false,
            std::io::Cursor::new(b"2\n"),
            &mut output,
        )
        .unwrap_err();
        let message = error.to_string();
        assert!(message.contains("--bus-id"));
        assert!(message.contains("1-2") && message.contains("2-3"));
        assert!(output.is_empty());
    }

    #[test]
    fn yubikey_picker_rejects_empty_cancelled_or_invalid_selection() {
        let keys = ["1-2".into(), "2-3".into()];
        for input in ["", "\n", "0\n", "3\n", "no\n"] {
            assert!(
                select_yubikey(&keys, true, std::io::Cursor::new(input), &mut Vec::new()).is_err()
            );
        }
        assert!(select_yubikey(&[], true, std::io::Cursor::new(b""), &mut Vec::new()).is_err());
    }
}
