//! Prompts and progress animation. Only used when a person is at the terminal.

use std::io::{self, BufRead, Write};
use std::thread::sleep;
use std::time::Duration;

use anyhow::Result;
use indicatif::{ProgressBar, ProgressDrawTarget, ProgressStyle};
use tuxlet_core::{MockService, OperationStatus};

use crate::terminal::Terminal;

const TICK_DELAY: Duration = Duration::from_millis(120);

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

/// Plays a simulated operation to completion with a progress bar on stderr.
pub fn follow_operation(service: &mut MockService, id: &str) -> Result<()> {
    let style =
        ProgressStyle::with_template("{spinner:.cyan} {msg:<30} [{bar:30.cyan/blue}] {pos:>3}%")
            .unwrap_or_else(|_| ProgressStyle::default_bar())
            .progress_chars("=> ");
    let bar =
        ProgressBar::with_draw_target(Some(100), ProgressDrawTarget::stderr()).with_style(style);
    bar.enable_steady_tick(Duration::from_millis(80));
    loop {
        let operation = service.operation(id)?;
        bar.set_position(u64::from(operation.progress.unwrap_or(0)));
        bar.set_message(operation.current_step.clone().unwrap_or_default());
        if operation.status != OperationStatus::Running {
            break;
        }
        service.tick();
        sleep(TICK_DELAY);
    }
    bar.finish();
    Ok(())
}
