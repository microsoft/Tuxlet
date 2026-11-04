//! Domain model, demo data, and an in-memory simulated service for the Tuxlet CLI demo.
//!
//! This crate has no I/O. The `tux` binary and the `tux-tui` crate are thin layers over it.

mod error;
mod fixtures;
mod model;
mod notices;
mod operations;
mod outcome;
mod service;
mod text;

pub use error::{Error, Result};
pub use fixtures::{DEMO_TENANT, DEMO_USER};
pub use model::{
    AuthStatus, CheckStatus, Connection, ConnectionKind, ConnectionStatus, Context, CreateDefaults,
    CreateOptions, DoctorCheck, DoctorReport, Editor, Environment, OperatingSystem, Operation,
    OperationStatus, OperationStep, PowerState, Recipe, ResolvedCreate, StepStatus, Timestamp,
    VersionInfo,
};
pub use notices::{
    FeedState, NoticeFeed, NoticeKind, NoticeScenario, NoticeScope, NoticeSeverity, NoticeStatus,
    ServiceNotice, now,
};
pub use operations::PROGRESS_PER_TICK;
pub use outcome::{Mode, Outcome, OutcomeStatus};
pub use service::{
    ConfigureRequest, ConnectOptions, CreateRequest, ListScope, MockService, NoticeTarget,
};
pub use text::humanize;
