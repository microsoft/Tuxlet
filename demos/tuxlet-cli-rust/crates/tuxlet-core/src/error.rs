use thiserror::Error;

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Domain failures. The CLI maps every variant to exit code 1.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum Error {
    #[error("Context \"{0}\" was not found. Run `tux context list` to see the options.")]
    ContextNotFound(String),

    #[error("Subscription \"{0}\" was not found in the demo data.")]
    SubscriptionNotFound(String),

    #[error("Environment \"{0}\" was not found. Run `tux list` to see the options.")]
    EnvironmentNotFound(String),

    #[error("Environment \"{0}\" is ambiguous. Use a full resource ID.")]
    AmbiguousEnvironment(String),

    #[error(
        "Environment \"{name}\" is outside the active context \"{context}\". \
         Use its full resource ID (see `tux list --subscription ID`)."
    )]
    OutsideContext { name: String, context: String },

    #[error("Recipe \"{0}\" was not found. Run `tux catalog list` to see the options.")]
    RecipeNotFound(String),

    #[error("Connection \"{0}\" was not found. Run `tux connections list` to see the options.")]
    ConnectionNotFound(String),

    #[error("Operation \"{0}\" was not found. Run `tux operations list` to see the options.")]
    OperationNotFound(String),

    #[error("Unknown notice scenario \"{0}\". Choose {1}.")]
    UnknownScenario(String, String),

    #[error(
        "Context \"{0}\" has dependent VMs. Remove them first or use --include-vms; \
         preview with --dry-run."
    )]
    DependentVms(String),

    #[error("{0} requires --yes; preview with --dry-run.")]
    ConfirmationRequired(String),

    #[error("Environment \"{name}\" is {state}. Run `tux start {name}` first.")]
    NotRunning { name: String, state: String },

    #[error(
        "Context \"{0}\" is not provisioned. Ask an administrator to run `tux provision --context {0}`."
    )]
    NotProvisioned(String),

    #[error("Operation \"{id}\" cannot be resumed because it is {status}.")]
    NotResumable { id: String, status: String },

    #[error("{0}")]
    Invalid(String),
}
