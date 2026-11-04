mod banner;
mod cli;
mod commands;
mod interact;
mod render;
mod terminal;

use std::io::{self, Write};
use std::process::ExitCode;

use clap::Parser;

use cli::Cli;
use terminal::{Terminal, Tone, paint};

/// Exit codes: 0 success, 1 the command failed, 2 usage error (reported by clap).
fn main() -> ExitCode {
    let cli = Cli::parse();
    let mut term = Terminal::new(&cli.global);
    match commands::run(&cli, &mut term) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) if is_broken_pipe(&error) => ExitCode::SUCCESS,
        Err(error) => {
            let label = paint(Tone::Error, "error:");
            let _ = writeln!(term.err, "{label} {error:#}");
            ExitCode::from(1)
        }
    }
}

/// `tux ls | head` closes stdout early; that is not a failure.
fn is_broken_pipe(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<io::Error>()
        .is_some_and(|error| error.kind() == io::ErrorKind::BrokenPipe)
}
