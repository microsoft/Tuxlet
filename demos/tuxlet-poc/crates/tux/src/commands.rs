//! Handles commands that need no Azure runtime, then hands everything else to the live backend.

use std::io::Write;

use anyhow::Result;
use clap::CommandFactory;

use crate::cli::{Cli, Command};
use crate::terminal::Terminal;

pub fn run(cli: &Cli, term: &mut Terminal) -> Result<()> {
    let Some(command) = &cli.command else {
        writeln!(term.out, "{}", Cli::command().render_help().ansi())?;
        return Ok(());
    };
    if let Command::Completions { shell } = command {
        clap_complete::generate(*shell, &mut Cli::command(), "tux", &mut term.out);
        return Ok(());
    }
    if let Command::SessionWorker { record } = command {
        return tuxlet_core::sessions::worker(record);
    }
    crate::live::run(cli, command, term)
}
