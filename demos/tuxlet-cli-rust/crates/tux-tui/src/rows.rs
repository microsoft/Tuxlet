//! Tabs and the rows each one lists, built from the service's JSON form so every view shares one contract.

use ratatui::layout::Constraint;
use serde::Serialize;
use serde_json::Value;
use tuxlet_core::{ListScope, MockService, NoticeScenario, NoticeTarget, now};

use crate::theme::Health;
use crate::view::progress_bar;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Environments,
    Admin,
    Catalog,
    Operations,
    Connections,
    Notices,
    Contexts,
}

/// What a row represents, which decides the actions that apply to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    Environment,
    Recipe,
    Operation,
    Connection,
    Notice,
    Context,
}

impl Tab {
    pub const ALL: [Tab; 7] = [
        Self::Environments,
        Self::Admin,
        Self::Catalog,
        Self::Operations,
        Self::Connections,
        Self::Notices,
        Self::Contexts,
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|tab| *tab == self).unwrap_or(0)
    }

    pub fn next(self) -> Self {
        Self::ALL[(self.index() + 1) % Self::ALL.len()]
    }

    pub fn prev(self) -> Self {
        Self::ALL[(self.index() + Self::ALL.len() - 1) % Self::ALL.len()]
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Environments => "Environments",
            Self::Admin => "Admin",
            Self::Catalog => "Catalog",
            Self::Operations => "Operations",
            Self::Connections => "Connections",
            Self::Notices => "Notices",
            Self::Contexts => "Contexts",
        }
    }

    pub fn blurb(self) -> &'static str {
        match self {
            Self::Environments => "Your VMs in the active context",
            Self::Admin => "Every VM in the active subscription",
            Self::Catalog => "Recipes you can create from",
            Self::Operations => "Create and recovery progress",
            Self::Connections => "Local tunnels to your VMs",
            Self::Notices => "Service notices for the active context",
            Self::Contexts => "Subscriptions and their setup",
        }
    }

    pub fn headers(self) -> &'static [&'static str] {
        match self {
            Self::Environments => &["NAME", "STATE", "SIZE", "REGION", "EXPIRES"],
            Self::Admin => &["NAME", "STATE", "REGION", "CONTEXT", "OWNER"],
            Self::Catalog => &["ID", "NAME", "OS", "DEFAULT SIZE"],
            Self::Operations => &["ID", "COMMAND", "TARGET", "STATUS", "PROGRESS"],
            Self::Connections => &["ID", "ENVIRONMENT", "KIND", "PORT", "STATUS", "EDITOR"],
            Self::Notices => &["SEVERITY", "STATUS", "TITLE", "SCOPE"],
            Self::Contexts => &["NAME", "SUBSCRIPTION", "REGION", "ACTIVE", "PROVISIONED"],
        }
    }

    pub fn widths(self) -> Vec<Constraint> {
        use Constraint::{Length, Min};
        match self {
            Self::Environments => vec![Min(16), Length(12), Length(18), Length(9), Length(11)],
            Self::Admin => vec![Min(16), Length(12), Length(9), Length(11), Min(14)],
            Self::Catalog => vec![Length(20), Min(16), Length(8), Length(18)],
            Self::Operations => vec![Length(16), Length(9), Min(14), Length(12), Length(16)],
            Self::Connections => vec![
                Length(12),
                Min(14),
                Length(8),
                Length(6),
                Length(8),
                Length(8),
            ],
            Self::Notices => vec![Length(9), Length(9), Min(24), Length(14)],
            Self::Contexts => vec![Min(14), Min(18), Length(9), Length(7), Length(12)],
        }
    }

    /// The column whose text takes the row's health color.
    pub fn status_column(self) -> Option<usize> {
        match self {
            Self::Environments | Self::Admin => Some(1),
            Self::Catalog => None,
            Self::Operations => Some(3),
            Self::Connections => Some(4),
            Self::Notices => Some(0),
            Self::Contexts => Some(3),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Row {
    pub kind: RowKind,
    /// What commands target: a resource ID, operation ID, connection ID or context name.
    pub key: String,
    pub name: String,
    pub cells: Vec<String>,
    pub health: Health,
    pub value: Value,
}

impl Row {
    pub fn matches(&self, needle: &str) -> bool {
        self.cells
            .iter()
            .any(|cell| cell.to_lowercase().contains(needle))
    }
}

pub fn build(service: &MockService, tab: Tab, scenario: NoticeScenario) -> Vec<Row> {
    match tab {
        Tab::Environments => service
            .environments(ListScope::Context(None))
            .map(|items| {
                items
                    .into_iter()
                    .map(|item| {
                        environment_row(
                            item,
                            &["name", "powerState", "vmSize", "region", "expiresAt"],
                        )
                    })
                    .collect()
            })
            .unwrap_or_default(),
        Tab::Admin => {
            let subscription = service.active_context().subscription_id.clone();
            service
                .environments(ListScope::Subscription(&subscription))
                .map(|items| {
                    items
                        .into_iter()
                        .map(|item| {
                            environment_row(
                                item,
                                &["name", "powerState", "region", "context", "owner"],
                            )
                        })
                        .collect()
                })
                .unwrap_or_default()
        }
        Tab::Catalog => service
            .recipes()
            .iter()
            .map(|recipe| {
                let value = json(recipe);
                make(
                    RowKind::Recipe,
                    &value,
                    "id",
                    "id",
                    &["id", "displayName", "operatingSystem", "defaultSize"],
                    Health::Plain,
                )
            })
            .collect(),
        Tab::Operations => service
            .operations()
            .iter()
            .map(|operation| {
                let value = json(operation);
                let health = match field(&value, "status").as_str() {
                    "running" => Health::Active,
                    "succeeded" => Health::Good,
                    "interrupted" => Health::Bad,
                    _ => Health::Plain,
                };
                let mut row = make(
                    RowKind::Operation,
                    &value,
                    "id",
                    "id",
                    &["id", "command", "target", "status"],
                    health,
                );
                row.cells.push(
                    operation
                        .progress
                        .map_or_else(|| "-".to_owned(), |percent| progress_bar(percent, 8)),
                );
                row
            })
            .collect(),
        Tab::Connections => service
            .connections()
            .iter()
            .map(|connection| {
                let value = json(connection);
                let health = if field(&value, "status") == "ready" {
                    Health::Good
                } else {
                    Health::Muted
                };
                make(
                    RowKind::Connection,
                    &value,
                    "id",
                    "id",
                    &["id", "environment", "kind", "localPort", "status", "editor"],
                    health,
                )
            })
            .collect(),
        Tab::Notices => service
            .notices(NoticeTarget::Context(None), scenario, now())
            .map(|feed| {
                feed.notices
                    .iter()
                    .map(|notice| {
                        let value = json(notice);
                        let health = if field(&value, "status") == "resolved" {
                            Health::Muted
                        } else {
                            match field(&value, "severity").as_str() {
                                "error" => Health::Bad,
                                "warning" => Health::Warn,
                                _ => Health::Plain,
                            }
                        };
                        let mut row = make(
                            RowKind::Notice,
                            &value,
                            "id",
                            "title",
                            &["severity", "status", "title"],
                            health,
                        );
                        row.cells.push(notice.scope.label().to_owned());
                        row
                    })
                    .collect()
            })
            .unwrap_or_default(),
        Tab::Contexts => service
            .contexts()
            .iter()
            .map(|context| {
                let value = json(context);
                let health = if context.active {
                    Health::Good
                } else {
                    Health::Plain
                };
                make(
                    RowKind::Context,
                    &value,
                    "name",
                    "name",
                    &[
                        "name",
                        "subscriptionName",
                        "region",
                        "active",
                        "provisioned",
                    ],
                    health,
                )
            })
            .collect(),
    }
}

fn environment_row(environment: &impl Serialize, columns: &[&str]) -> Row {
    let value = json(environment);
    let health = match field(&value, "powerState").as_str() {
        "running" => Health::Good,
        _ => Health::Muted,
    };
    make(RowKind::Environment, &value, "id", "name", columns, health)
}

fn make(
    kind: RowKind,
    value: &Value,
    key: &str,
    name: &str,
    columns: &[&str],
    health: Health,
) -> Row {
    Row {
        kind,
        key: raw(value, key),
        name: raw(value, name),
        cells: columns.iter().map(|column| field(value, column)).collect(),
        health,
        value: value.clone(),
    }
}

fn json(item: &impl Serialize) -> Value {
    serde_json::to_value(item).unwrap_or(Value::Null)
}

fn raw(value: &Value, key: &str) -> String {
    match value.get(key) {
        Some(Value::String(text)) => text.clone(),
        _ => String::new(),
    }
}

/// A table cell: dates are trimmed to the day and missing values show as a dash.
fn field(value: &Value, key: &str) -> String {
    let text = match value.get(key) {
        Some(Value::String(text)) if key.ends_with("At") => {
            text.split('T').next().unwrap_or_default().to_owned()
        }
        Some(Value::String(text)) => text.clone(),
        Some(Value::Bool(flag)) => (if *flag { "yes" } else { "no" }).to_owned(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    };
    if text.is_empty() {
        "-".to_owned()
    } else {
        text
    }
}
