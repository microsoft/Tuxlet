//! Command-line definition. Parsing only: nothing here touches the service.

use clap::builder::{PossibleValuesParser, TypedValueParser};
use clap::{Args, Parser, Subcommand, ValueEnum};
use clap_complete::Shell;
use tuxlet_core::{Mode, NoticeScenario};

const AFTER_HELP: &str = "\
All data is simulated and kept in memory; no Azure resource is ever touched.
Run `tux tui` for the interactive terminal UI. See the demo README for a guided tour.";

#[derive(Debug, Parser)]
#[command(
    name = "tux",
    bin_name = "tux",
    version,
    about = "Tuxlet developer environments (demo with simulated data)",
    after_help = AFTER_HELP,
    propagate_version = true
)]
pub struct Cli {
    #[command(flatten)]
    pub global: GlobalArgs,

    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Args)]
pub struct GlobalArgs {
    /// Output format. `json` and `jsonl` keep stdout machine-readable.
    #[arg(short, long, global = true, value_enum, default_value_t = OutputFormat::Table, help_heading = "Global options")]
    pub output: OutputFormat,

    /// When to use color in human output.
    #[arg(long, global = true, value_enum, default_value_t = ColorMode::Auto, help_heading = "Global options")]
    pub color: ColorMode,

    /// Never prompt, animate, or print advisory banners.
    #[arg(long, global = true, help_heading = "Global options")]
    pub non_interactive: bool,

    /// Service-notice scenario to simulate.
    #[arg(
        long,
        global = true,
        env = "TUX_MOCK_SCENARIO",
        default_value = "outage",
        value_parser = scenario_parser(),
        value_name = "NAME",
        help_heading = "Global options"
    )]
    pub scenario: NoticeScenario,
}

fn scenario_parser() -> impl TypedValueParser<Value = NoticeScenario> {
    PossibleValuesParser::new(NoticeScenario::NAMES).try_map(|name| name.parse::<NoticeScenario>())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum OutputFormat {
    Table,
    Json,
    Jsonl,
}

impl OutputFormat {
    pub fn is_human(self) -> bool {
        self == Self::Table
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ColorMode {
    Auto,
    Always,
    Never,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum EditorChoice {
    Vscode,
}

impl From<EditorChoice> for tuxlet_core::Editor {
    fn from(value: EditorChoice) -> Self {
        match value {
            EditorChoice::Vscode => Self::Vscode,
        }
    }
}

/// Shared by every command that changes state.
#[derive(Debug, Args)]
pub struct Preview {
    /// Show what would change without changing it.
    #[arg(long)]
    pub dry_run: bool,
}

impl Preview {
    pub fn mode(&self) -> Mode {
        Mode::from_dry_run(self.dry_run)
    }
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Print version information.
    Version,
    /// Check the installation, sign-in, and active context.
    Doctor,
    /// Inspect or change the signed-in account.
    #[command(subcommand)]
    Auth(AuthCommand),
    /// Add or update a context (a subscription, resource group, and region).
    Configure(ConfigureArgs),
    /// List or switch contexts.
    #[command(subcommand)]
    Context(ContextCommand),

    /// Prepare a subscription for Tuxlet (administrators).
    Provision(ProvisionArgs),
    /// Grant a user access to a provisioned context (administrators).
    OnboardUser(OnboardArgs),
    /// Remove Tuxlet's shared infrastructure from a context (administrators).
    Unprovision(UnprovisionArgs),

    /// List environments in a context, or every VM in a subscription.
    #[command(visible_alias = "ls")]
    List(ListArgs),
    /// Show one environment.
    Show(EnvironmentArg),
    /// Browse available recipes.
    #[command(subcommand)]
    Catalog(CatalogCommand),
    /// Show what `create` accepts in a context.
    #[command(subcommand)]
    Options(OptionsCommand),

    /// Create an environment from a recipe.
    Create(CreateArgs),
    /// Start a stopped environment.
    Start(PowerArgs),
    /// Stop (deallocate) an environment. Disks are kept; compute billing ends.
    Stop(PowerArgs),
    /// Restart an environment.
    Restart(PowerArgs),
    /// Delete an environment's VM, NIC, and OS disk.
    Delete(DeleteArgs),

    /// Open a tunnel and (optionally) an editor on an environment.
    Connect(ConnectArgs),
    /// List, inspect, or close connections.
    #[command(subcommand)]
    Connections(ConnectionsCommand),
    /// Open an SSH session, or run a remote command.
    Ssh(SshArgs),
    /// Open a remote desktop session.
    Rdp(PowerArgs),
    /// Forward a YubiKey to an environment.
    Yubikey(PowerArgs),

    /// List, inspect, or resume long-running operations.
    #[command(subcommand)]
    Operations(OperationsCommand),
    /// Show service notices (outages, maintenance, announcements).
    #[command(subcommand)]
    Notices(NoticesCommand),

    /// Open the interactive terminal UI.
    Tui,
    /// Print a shell completion script.
    Completions {
        /// The shell to generate for.
        shell: Shell,
    },
}

#[derive(Debug, Subcommand)]
pub enum AuthCommand {
    /// Show the signed-in account.
    Status,
    /// Sign in (simulated).
    Login(Preview),
}

#[derive(Debug, Args)]
pub struct ConfigureArgs {
    /// Context name to add or update.
    #[arg(long, value_name = "NAME")]
    pub context: String,
    /// Subscription ID (a GUID).
    #[arg(long, value_name = "ID")]
    pub subscription: Option<String>,
    /// Friendly subscription name.
    #[arg(long, value_name = "NAME")]
    pub subscription_name: Option<String>,
    /// Resource group that holds your environments.
    #[arg(long, value_name = "RG")]
    pub resource_group: Option<String>,
    /// Azure region.
    #[arg(long)]
    pub region: Option<String>,
    #[command(flatten)]
    pub preview: Preview,
}

#[derive(Debug, Subcommand)]
pub enum ContextCommand {
    /// List contexts.
    List,
    /// Make a context the active one.
    Use {
        /// Context name.
        name: String,
        #[command(flatten)]
        preview: Preview,
    },
}

#[derive(Debug, Args)]
pub struct ProvisionArgs {
    /// Context to provision (the active context when omitted).
    #[arg(long, value_name = "NAME")]
    pub context: Option<String>,
    #[command(flatten)]
    pub preview: Preview,
}

#[derive(Debug, Args)]
pub struct OnboardArgs {
    /// User alias to onboard.
    pub alias: String,
    /// Context to onboard into (the active context when omitted).
    #[arg(long, value_name = "NAME")]
    pub context: Option<String>,
    #[command(flatten)]
    pub preview: Preview,
}

#[derive(Debug, Args)]
pub struct UnprovisionArgs {
    /// Context to unprovision.
    #[arg(long, value_name = "NAME")]
    pub context: String,
    /// Also remove every VM that depends on the context.
    #[arg(long)]
    pub include_vms: bool,
    /// Skip the confirmation prompt.
    #[arg(short, long)]
    pub yes: bool,
    #[command(flatten)]
    pub preview: Preview,
}

#[derive(Debug, Args)]
pub struct ListArgs {
    /// List your environments in this context (the active context when omitted).
    #[arg(long, value_name = "NAME", conflicts_with = "subscription")]
    pub context: Option<String>,
    /// List every VM in this subscription (administrators).
    #[arg(long, value_name = "ID")]
    pub subscription: Option<String>,
}

#[derive(Debug, Args)]
pub struct EnvironmentArg {
    /// Environment name, or a full resource ID.
    #[arg(value_name = "NAME|RESOURCE_ID")]
    pub environment: String,
}

#[derive(Debug, Subcommand)]
pub enum CatalogCommand {
    /// List recipes.
    List,
    /// Show one recipe.
    Show {
        /// Recipe ID, such as `ubuntu-dev`.
        recipe: String,
    },
}

#[derive(Debug, Subcommand)]
pub enum OptionsCommand {
    /// Show the recipes, defaults, and policies that apply to `create`.
    Create {
        /// Context to inspect (the active context when omitted).
        #[arg(long, value_name = "NAME")]
        context: Option<String>,
    },
}

#[derive(Debug, Args)]
pub struct CreateArgs {
    /// Recipe ID, such as `ubuntu-dev`. See `tux catalog list`.
    #[arg(long)]
    pub recipe: String,
    /// Environment name (generated when omitted).
    #[arg(long)]
    pub name: Option<String>,
    /// Context to create in (the active context when omitted).
    #[arg(long, value_name = "NAME")]
    pub context: Option<String>,
    /// Azure region (the context's region when omitted).
    #[arg(long)]
    pub region: Option<String>,
    /// VM size (the recipe's default when omitted).
    #[arg(long, value_name = "SIZE")]
    pub size: Option<String>,
    #[command(flatten)]
    pub preview: Preview,
}

/// An environment plus `--dry-run`.
#[derive(Debug, Args)]
pub struct PowerArgs {
    #[command(flatten)]
    pub target: EnvironmentArg,
    #[command(flatten)]
    pub preview: Preview,
}

#[derive(Debug, Args)]
pub struct DeleteArgs {
    #[command(flatten)]
    pub target: EnvironmentArg,
    /// Skip the confirmation prompt.
    #[arg(short, long)]
    pub yes: bool,
    #[command(flatten)]
    pub preview: Preview,
}

#[derive(Debug, Args)]
pub struct ConnectArgs {
    #[command(flatten)]
    pub target: EnvironmentArg,
    /// Prepare the connection without requiring a running VM.
    #[arg(long)]
    pub prepare: bool,
    /// Editor to attach.
    #[arg(long, value_enum)]
    pub editor: Option<EditorChoice>,
    #[command(flatten)]
    pub preview: Preview,
}

#[derive(Debug, Args)]
pub struct SshArgs {
    #[command(flatten)]
    pub target: EnvironmentArg,
    #[command(flatten)]
    pub preview: Preview,
    /// Command to run on the environment instead of opening a shell.
    #[arg(last = true, value_name = "COMMAND")]
    pub command: Vec<String>,
}

#[derive(Debug, Subcommand)]
pub enum ConnectionsCommand {
    /// List connections.
    List,
    /// Show one connection.
    Show { id: String },
    /// Close a connection.
    Close {
        id: String,
        #[command(flatten)]
        preview: Preview,
    },
}

#[derive(Debug, Subcommand)]
pub enum OperationsCommand {
    /// List operations.
    List,
    /// Show one operation and its deployment steps.
    Show { id: String },
    /// Resume an interrupted operation.
    Resume {
        id: String,
        #[command(flatten)]
        preview: Preview,
    },
}

#[derive(Debug, Subcommand)]
pub enum NoticesCommand {
    /// List the notices that apply to a scope.
    List(NoticeScopeArgs),
}

#[derive(Debug, Args)]
pub struct NoticeScopeArgs {
    /// Context name.
    #[arg(long, value_name = "NAME", conflicts_with_all = ["subscription", "id"])]
    pub context: Option<String>,
    /// Subscription ID.
    #[arg(long, value_name = "ID", conflicts_with_all = ["context", "id"])]
    pub subscription: Option<String>,
    /// Environment resource ID.
    #[arg(long, value_name = "RESOURCE_ID", conflicts_with_all = ["context", "subscription"])]
    pub id: Option<String>,
}
