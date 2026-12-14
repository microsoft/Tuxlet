use clap::{Parser, Subcommand, ValueEnum};
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "tux",
    version,
    about = "Manage Tuxlet Linux developer environments."
)]
struct Cli {
    /// Output format.
    #[arg(long, global = true, value_enum, default_value_t = Output::Text)]
    output: Output,

    #[command(subcommand)]
    command: Command,
}

#[derive(Clone, Copy, ValueEnum)]
enum Output {
    Text,
    Json,
}

#[derive(Subcommand)]
enum Command {
    /// Show the CLI version and output protocol version.
    Version,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Version => {
            let info = tuxlet_core::version::current();
            match cli.output {
                Output::Text => println!(
                    "tux {} (output protocol {})",
                    info.version, info.output_protocol
                ),
                Output::Json => match serde_json::to_string(&info) {
                    Ok(json) => println!("{json}"),
                    Err(error) => {
                        eprintln!("error: {error}");
                        return ExitCode::FAILURE;
                    }
                },
            }
        }
    }
    ExitCode::SUCCESS
}
