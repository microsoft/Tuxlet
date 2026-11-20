//! Command-line definition. Parsing only: nothing here touches the service.

use clap::{Args, Parser, Subcommand, ValueEnum};
use clap_complete::Shell;
use std::path::PathBuf;

const AFTER_HELP: &str = "\
Azure mode performs real operations in the configured central subscription.
Set standalone=true and admin=null in the runtime configuration to use Azure
without the optional administration API, VM limits, or scheduled maintenance.
See the PoC README.";

#[derive(Debug, Parser)]
#[command(
    name = "tux",
    bin_name = "tux",
    version,
    about = "Tuxlet central-subscription proof of concept",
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
    /// Deployment configuration; contains no access tokens.
    #[arg(long, global = true, env = "TUX_POC_CONFIG")]
    pub config: Option<PathBuf>,
    /// Local JSON recipe catalog; the bundled Ubuntu recipe is the default.
    #[arg(long, global = true, env = "TUX_POC_CATALOG")]
    pub catalog: Option<PathBuf>,
    /// Output format. `json` and `jsonl` keep stdout machine-readable.
    #[arg(short, long, global = true, value_enum, default_value_t = OutputFormat::Table, help_heading = "Global options")]
    pub output: OutputFormat,

    /// When to use color in human output.
    #[arg(long, global = true, value_enum, default_value_t = ColorMode::Auto, help_heading = "Global options")]
    pub color: ColorMode,

    /// Never prompt, animate, or print advisory banners.
    #[arg(long, global = true, help_heading = "Global options")]
    pub non_interactive: bool,

    /// Write each progress step to stderr as a JSON line ({"progress":"..."}) for tools that
    /// drive tux, even with --output json or --non-interactive. Stdout is unchanged.
    #[arg(long, global = true, help_heading = "Global options")]
    pub progress_events: bool,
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

/// Shared by every command that changes state.
#[derive(Debug, Args)]
pub struct Preview {
    /// Show what would change without changing it.
    #[arg(long)]
    pub dry_run: bool,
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
    /// Bootstrap the private registry and administration API using subscription permissions.
    Bootstrap(BootstrapArgs),
    /// Grant a user access to a provisioned context (administrators).
    OnboardUser(OnboardArgs),
    /// Remove Tuxlet's shared infrastructure from a context (administrators).
    Unprovision(UnprovisionArgs),
    /// Show your VM limit, or set per-user limits (administrators).
    #[command(subcommand)]
    Limits(LimitsCommand),
    /// Show or schedule apt package-index maintenance on running VMs (administrators).
    #[command(subcommand)]
    Maintenance(MaintenanceCommand),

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
    /// List, inspect, close, or prune connections.
    #[command(subcommand)]
    Connections(ConnectionsCommand),
    /// Open an SSH session, or run a remote command.
    Ssh(SshArgs),
    /// Open a remote desktop session.
    Rdp(RdpArgs),
    /// Forward a YubiKey to an environment.
    Yubikey(YubikeyArgs),

    #[command(name = "__session-worker", hide = true)]
    SessionWorker { record: PathBuf },

    /// List, inspect, or resume long-running operations.
    #[command(subcommand)]
    Operations(OperationsCommand),
    /// Show service notices (outages, maintenance, announcements).
    #[command(subcommand)]
    Notices(NoticesCommand),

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
    /// Sign in to the configured tenant using Azure CLI.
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
    /// Entra object ID of the user to onboard.
    #[arg(long)]
    pub object_id: Option<String>,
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
pub enum LimitsCommand {
    /// Show your effective VM limit and usage from the administration API.
    Show,
    /// List the default and per-user limits stored on the bootstrap resource group.
    List,
    /// Set the default limit or one user's limit (administrators; Azure authorizes the tag write).
    Set {
        /// `default`, or the user's Entra object ID.
        #[arg(long, value_name = "default|OBJECT_ID")]
        user: String,
        /// Maximum VMs, counting stopped VMs. 0 blocks new VMs.
        #[arg(long, value_parser = clap::value_parser!(u32).range(0..=1000))]
        max: u32,
        #[command(flatten)]
        preview: Preview,
    },
    /// Remove the default limit or one user's override.
    Clear {
        /// `default`, or the user's Entra object ID.
        #[arg(long, value_name = "default|OBJECT_ID")]
        user: String,
        #[command(flatten)]
        preview: Preview,
    },
}

#[derive(Debug, Subcommand)]
pub enum MaintenanceCommand {
    /// Show the schedule and last run summary from the administration API.
    Show,
    /// Run `apt-get update` on running Tuxlet VMs every N hours (administrators).
    Set {
        /// Hours between runs (1-720).
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..=720))]
        apt_update_hours: u32,
        #[command(flatten)]
        preview: Preview,
    },
    /// Stop scheduled apt maintenance (administrators).
    Disable(Preview),
}

#[derive(Debug, Subcommand)]
pub enum OptionsCommand {
    /// Hint whether Azure would let you administer this deployment's subscription.
    Admin,
    /// List supported, shared, unattached Windows YubiKey bus IDs after checking USB/IP prerequisites.
    Yubikeys,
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
    /// Prepare a ready tunnel without opening a terminal/editor. Azure requires a running VM.
    #[arg(long)]
    pub prepare: bool,
    /// Editor to attach.
    #[arg(long, value_enum)]
    pub editor: Option<EditorChoice>,
    #[command(flatten)]
    pub preview: Preview,
}

#[derive(Debug, Args)]
pub struct RdpArgs {
    #[command(flatten)]
    pub target: EnvironmentArg,
    /// Explicitly install XFCE/xrdp over SSH; set the guest password separately.
    #[arg(long, conflicts_with = "prepare")]
    pub setup: bool,
    /// Return the local endpoint instead of launching a Windows RDP client.
    #[arg(long)]
    pub prepare: bool,
    /// Forward a YubiKey before preparing or launching Remote Desktop.
    #[arg(short = 'y', long, conflicts_with = "setup")]
    pub yubikey: bool,
    /// Select a shared Windows YubiKey instead of automatic selection.
    #[arg(long, requires = "yubikey")]
    pub bus_id: Option<String>,
    #[command(flatten)]
    pub preview: Preview,
}

#[derive(Debug, Args)]
pub struct YubikeyArgs {
    #[command(flatten)]
    pub target: EnvironmentArg,
    /// Select a shared Windows YubiKey; omitted auto-selects one or prompts if several are available.
    #[arg(long)]
    pub bus_id: Option<String>,
    /// Install guest dependencies only, including Microsoft Identity Broker 3.0.3.
    #[arg(long, conflicts_with = "bus_id")]
    pub setup: bool,
    #[command(flatten)]
    pub preview: Preview,
}
#[derive(Debug, Args)]
pub struct BootstrapArgs {
    /// Existing, consented single-tenant Entra API application client ID.
    #[arg(long)]
    pub api_client_id: String,
    /// PoC source directory containing Dockerfile and admin/ (uploaded to your ACR build).
    #[arg(long)]
    pub source: PathBuf,
    /// Confirm creating billable subscription infrastructure and uploading build source.
    #[arg(long)]
    pub yes: bool,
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
    /// List open connections and ones needing attention (closed ones are hidden).
    List {
        /// Include closed connections.
        #[arg(long)]
        all: bool,
    },
    /// Show one connection.
    Show { id: String },
    /// Close a connection.
    Close {
        id: String,
        #[command(flatten)]
        preview: Preview,
    },
    /// Remove records of connections whose worker is gone; never stops a process.
    Prune {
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
    /// Dismiss one announcement or resolved incident revision locally.
    Dismiss {
        id: String,
        #[arg(long)]
        revision: u64,
        #[command(flatten)]
        preview: Preview,
    },
    /// Restore locally dismissed notice revisions.
    Reset {
        #[command(flatten)]
        preview: Preview,
    },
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
