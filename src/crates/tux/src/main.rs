use clap::error::ErrorKind;
use clap::{Args, Parser, Subcommand, ValueEnum};
use serde_json::json;
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use tuxlet_core::azure::AzCli;
use tuxlet_core::context::{Config, ConfigError, Context, validate_name};
use uuid::Uuid;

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

    /// Local configuration file (default: ~/.tuxlet/config.json).
    #[arg(long, global = true, value_name = "PATH")]
    config: Option<PathBuf>,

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
    /// Save a named Azure scope locally without selecting it.
    Configure {
        /// A case-sensitive name for this context.
        #[arg(long, value_name = "NAME", value_parser = context_name)]
        context: String,
        /// Azure tenant GUID.
        #[arg(long, value_name = "ID")]
        tenant: Uuid,
        /// Azure subscription GUID, not a display name.
        #[arg(long, value_name = "ID")]
        subscription: Uuid,
    },
    /// List contexts or select one locally.
    #[command(subcommand)]
    Context(ContextCommand),
    /// Inspect Azure sign-in.
    #[command(subcommand)]
    Auth(AuthCommand),
    /// Check configuration, Azure CLI and sign-in for the selected scope.
    Doctor(Scope),
}

#[derive(Subcommand)]
enum ContextCommand {
    /// Show configured scopes and mark the saved selection with *.
    List,
    /// Select a configured context without changing Azure CLI defaults.
    Use {
        #[arg(value_parser = context_name)]
        name: String,
    },
}

#[derive(Subcommand)]
enum AuthCommand {
    /// Verify Azure sign-in and show the identity for the selected scope.
    Status(Scope),
}

#[derive(Args)]
struct Scope {
    /// Use this context instead of the saved selection for this command only.
    #[arg(long, value_name = "NAME", value_parser = context_name)]
    context: Option<String>,
}

fn context_name(name: &str) -> Result<String, ConfigError> {
    validate_name(name)?;
    Ok(name.into())
}

// Put globals before early help/version exits and at the same command level
// so clap rejects duplicates instead of silently preferring the inner value.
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
        if arg == "--output" || arg == "--config" {
            let mut option = arg;
            option.push("=");
            if let Some(value) = args.next_if(|s| !s.as_encoded_bytes().starts_with(b"-")) {
                option.push(value);
            }
            global.push(option);
        } else if arg.as_encoded_bytes().starts_with(b"--output=")
            || arg.as_encoded_bytes().starts_with(b"--config=")
        {
            global.push(arg);
        } else {
            rest.push(arg);
        }
    }

    // Early returns don't include parsed options.
    let output = match global
        .iter()
        .find(|arg| arg.as_encoded_bytes().starts_with(b"--output="))
    {
        Some(arg) if arg == "--output=json" => Output::Json,
        _ => Output::Text,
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

fn describe(context: &Context) -> String {
    format!(
        "{} (tenant {}, subscription {})",
        context.name, context.tenant_id, context.subscription_id
    )
}

fn run(cli: Cli) -> Result<String, Box<dyn std::error::Error>> {
    let path = || {
        cli.config
            .or_else(|| {
                std::env::home_dir()
                    .filter(|dir| dir.is_absolute())
                    .map(|dir| dir.join(".tuxlet").join("config.json"))
            })
            .ok_or("Cannot locate the home directory. Pass --config PATH.")
    };

    let doctor = matches!(cli.command, Command::Doctor(_));
    Ok(match cli.command {
        Command::Version => version(cli.output),
        Command::Configure {
            context: name,
            tenant,
            subscription,
        } => {
            let context = Context {
                name,
                tenant_id: tenant,
                subscription_id: subscription,
            };
            Config::configure(&path()?, context.clone())?;
            match cli.output {
                Output::Text => format!(
                    "Configured {}. Select with `tux context use {}`.",
                    describe(&context),
                    context.name
                ),
                Output::Json => json!({"context": context}).to_string(),
            }
        }
        Command::Context(ContextCommand::List) => {
            let config = Config::load(&path()?)?;
            match cli.output {
                Output::Text => config
                    .contexts
                    .iter()
                    .map(|context| {
                        let marker = if config.current_context.as_ref() == Some(&context.name) {
                            "*"
                        } else {
                            " "
                        };
                        format!("{marker} {}", describe(context))
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
                Output::Json => json!(config).to_string(),
            }
        }
        Command::Context(ContextCommand::Use { name }) => {
            let context = Config::use_context(&path()?, name)?;
            match cli.output {
                Output::Text => format!("Selected {}.", describe(&context)),
                Output::Json => json!({"context": context}).to_string(),
            }
        }
        Command::Auth(AuthCommand::Status(scope)) | Command::Doctor(scope) => {
            let config = Config::load(&path()?)?;
            let context = config.select(scope.context.as_deref())?;
            let identity = AzCli::from_env().check_sign_in(context)?;
            match cli.output {
                Output::Text if doctor => format!(
                    "Configuration, Azure CLI and sign-in OK for {}.",
                    describe(context)
                ),
                Output::Text => format!(
                    "Signed in as {} for {}: {}.",
                    identity.user,
                    identity.subscription_name,
                    describe(context)
                ),
                Output::Json if doctor => json!({
                    "context": context,
                    "checks": {"configuration": "ok", "azureCli": "ok", "signIn": "ok"}
                })
                .to_string(),
                Output::Json => json!({
                    "context": context, "signedIn": true, "user": identity.user,
                    "subscriptionName": identity.subscription_name
                })
                .to_string(),
            }
        }
    })
}

fn main() -> ExitCode {
    let (output, result) = match parse_cli() {
        Ok(cli) => {
            let output = cli.output;
            match run(cli) {
                Ok(result) => (output, result),
                Err(err) => return Failure::Runtime.report(output, &err.to_string()),
            }
        }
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
