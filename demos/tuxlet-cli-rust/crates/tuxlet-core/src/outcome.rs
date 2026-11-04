use serde::Serialize;
use serde_json::{Map, Value};

/// Whether a mutating command previews its plan or applies it to the in-memory demo state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    DryRun,
    Execute,
}

impl Mode {
    pub fn from_dry_run(dry_run: bool) -> Self {
        if dry_run { Self::DryRun } else { Self::Execute }
    }

    pub fn is_dry_run(self) -> bool {
        self == Self::DryRun
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum OutcomeStatus {
    /// The plan was resolved and nothing was changed.
    DryRun,
    /// The change was applied to the in-memory demo state only. Nothing outside this process changed.
    Simulated,
}

/// The result of a mutating command: what was (or would be) changed, and what stays.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub status: OutcomeStatus,
    pub command: String,
    pub target: String,
    pub consequences: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub retained: Vec<String>,
    pub message: String,
    #[serde(flatten)]
    pub details: Map<String, Value>,
}

impl Outcome {
    pub(crate) fn new(mode: Mode, command: &str, target: &str) -> Self {
        let (status, message) = match mode {
            Mode::DryRun => (
                OutcomeStatus::DryRun,
                "Dry run: no state or external resource was changed.",
            ),
            Mode::Execute => (
                OutcomeStatus::Simulated,
                "Mock only: no Azure resource was changed. State lasts for this process only.",
            ),
        };
        Self {
            status,
            command: command.to_owned(),
            target: target.to_owned(),
            consequences: Vec::new(),
            retained: Vec::new(),
            message: message.to_owned(),
            details: Map::new(),
        }
    }

    pub(crate) fn consequences<I, S>(mut self, items: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.consequences = items.into_iter().map(Into::into).collect();
        self
    }

    pub(crate) fn retained<I, S>(mut self, items: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.retained = items.into_iter().map(Into::into).collect();
        self
    }

    pub(crate) fn message(mut self, message: impl Into<String>) -> Self {
        self.message = message.into();
        self
    }

    pub(crate) fn detail(mut self, key: &str, value: impl Serialize) -> Self {
        let value = serde_json::to_value(value).expect("outcome details are serializable");
        self.details.insert(key.to_owned(), value);
        self
    }

    pub fn is_dry_run(&self) -> bool {
        self.status == OutcomeStatus::DryRun
    }

    /// A detail value as text, if present.
    pub fn detail_str(&self, key: &str) -> Option<&str> {
        self.details.get(key).and_then(Value::as_str)
    }
}
