use clap::error::ErrorKind;
use clap::{Parser, Subcommand, ValueEnum};
use serde_json::json;
use std::ffi::OsString;
use std::io::{self, Write};
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "tux",
    version,
    about = "Manage Tuxlet Linux developer environments."
)]
struct Cli {
    /// Output format for results on stdout and errors on stderr.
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

// Clap stops at help/version flags and treats everything after `help` as a
// topic. Put global output options first, leaving validation to clap.
fn parse_cli() -> Result<Cli, (Output, clap::Error)> {
    let mut args = std::env::args_os().skip(1).peekable();
    let mut global = vec![OsString::from("tux")];
    let mut rest = Vec::new();
    while let Some(arg) = args.next() {
        if arg == "--" {
            rest.push(arg);
            rest.extend(args);
            break;
        }
        if arg == "--output" {
            let mut option = OsString::from("--output=");
            if let Some(value) = args.next_if(|s| !s.as_encoded_bytes().starts_with(b"-")) {
                option.push(value);
            }
            global.push(option);
        } else if arg.as_encoded_bytes().starts_with(b"--output=") {
            global.push(arg);
        } else {
            rest.push(arg);
        }
    }

    // Early returns don't include parsed options.
    let output = if global.get(1).is_some_and(|arg| arg == "--output=json") {
        Output::Json
    } else {
        Output::Text
    };
    Cli::try_parse_from(global.into_iter().chain(rest)).map_err(|error| (output, error))
}

enum Failure {
    Usage,
    Runtime,
}

impl Failure {
    fn report(self, output: Output, message: &str) -> ExitCode {
        let (code, status) = match self {
            Self::Usage => ("usage_error", 2),
            Self::Runtime => ("runtime_error", 1),
        };
        let diagnostic = match output {
            Output::Text => message.to_owned(),
            Output::Json => json!({"error": {"code": code, "message": message}}).to_string(),
        };
        // If stderr itself is unavailable, the exit code still signals failure.
        let _ = writeln!(io::stderr().lock(), "{diagnostic}");
        ExitCode::from(status)
    }
}

fn version(output: Output) -> String {
    let info = tuxlet_core::version::current();
    match output {
        Output::Text => format!(
            "tux {} (output protocol {})",
            info.version, info.output_protocol
        ),
        Output::Json => json!(info).to_string(),
    }
}

fn main() -> ExitCode {
    let (output, result) = match parse_cli() {
        Ok(cli) => match cli.command {
            Command::Version => (cli.output, version(cli.output)),
        },
        Err((output, error)) => {
            let result = match (error.kind(), output) {
                (ErrorKind::DisplayVersion, Output::Json) => version(output),
                (ErrorKind::DisplayHelp, Output::Json) => {
                    json!({"help": error.to_string().trim_end()}).to_string()
                }
                (ErrorKind::DisplayHelp | ErrorKind::DisplayVersion, Output::Text) => {
                    error.to_string().trim_end().to_owned()
                }
                _ => return Failure::Usage.report(output, error.to_string().trim_end()),
            };
            (output, result)
        }
    };

    match writeln!(io::stdout().lock(), "{result}") {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => Failure::Runtime.report(
            output,
            &format!("error: could not write to stdout: {error}"),
        ),
    }
}
