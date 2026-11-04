//! Service notices: outage, maintenance, and announcement feeds with selectable demo scenarios.

use std::fmt;
use std::str::FromStr;

use chrono::{Duration, SubsecRound, Utc};
use serde::Serialize;

use crate::error::Error;
use crate::fixtures::TEAM_SUBSCRIPTION;
use crate::model::{Context, Environment, Timestamp};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NoticeKind {
    Outage,
    Maintenance,
    Announcement,
}

/// Declared most-severe first so the derived ordering sorts errors ahead of info.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NoticeSeverity {
    Error,
    Warning,
    Info,
}

impl fmt::Display for NoticeSeverity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Info => "info",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NoticeStatus {
    Active,
    Resolved,
}

impl fmt::Display for NoticeStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Active => "active",
            Self::Resolved => "resolved",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FeedState {
    Fresh,
    Stale,
    Unavailable,
}

impl fmt::Display for FeedState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Fresh => "fresh",
            Self::Stale => "stale",
            Self::Unavailable => "unavailable",
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoticeScope {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subscription_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
}

impl NoticeScope {
    /// Human label for the narrowest scope that was set.
    pub fn label(&self) -> &str {
        self.context
            .as_deref()
            .or(self.subscription_id.as_deref())
            .unwrap_or("Global")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceNotice {
    pub id: String,
    pub revision: u32,
    pub kind: NoticeKind,
    pub severity: NoticeSeverity,
    pub status: NoticeStatus,
    pub title: String,
    pub message: String,
    pub affected_operations: Vec<String>,
    pub scope: NoticeScope,
    pub starts_at: Timestamp,
    pub updated_at: Timestamp,
    pub expires_at: Timestamp,
    pub details_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoticeFeed {
    pub schema_version: u32,
    pub mock: bool,
    pub published_at: Option<Timestamp>,
    pub state: FeedState,
    pub last_checked_at: Option<Timestamp>,
    pub notices: Vec<ServiceNotice>,
}

impl NoticeFeed {
    /// Active warnings and errors: the notices worth interrupting a command for.
    pub fn banner_notices(&self) -> impl Iterator<Item = &ServiceNotice> {
        self.notices.iter().filter(|notice| {
            notice.status == NoticeStatus::Active && notice.severity != NoticeSeverity::Info
        })
    }

    /// Narrows a subscription-scoped feed to what applies to one environment.
    pub(crate) fn retain_for_environment(&mut self, environment: &Environment) {
        self.notices.retain(|notice| {
            notice
                .scope
                .context
                .as_ref()
                .is_none_or(|context| environment.context.as_ref() == Some(context))
                && notice
                    .scope
                    .region
                    .as_ref()
                    .is_none_or(|region| *region == environment.region)
        });
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum NoticeScenario {
    #[default]
    Outage,
    Announcement,
    AnnouncementUpdated,
    Resolved,
    Stale,
    Unavailable,
    Clear,
}

impl NoticeScenario {
    pub const ALL: [Self; 7] = [
        Self::Outage,
        Self::Announcement,
        Self::AnnouncementUpdated,
        Self::Resolved,
        Self::Stale,
        Self::Unavailable,
        Self::Clear,
    ];

    pub const NAMES: [&'static str; 7] = [
        "outage",
        "announcement",
        "announcement-updated",
        "resolved",
        "stale",
        "unavailable",
        "clear",
    ];

    pub fn as_str(self) -> &'static str {
        Self::NAMES[self as usize]
    }

    /// The next scenario in the demo cycle, wrapping around.
    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }
}

impl fmt::Display for NoticeScenario {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for NoticeScenario {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|scenario| scenario.as_str() == value)
            .ok_or_else(|| Error::UnknownScenario(value.to_owned(), Self::NAMES.join(", ")))
    }
}

/// Builds the feed a context (or, for administrators, a whole subscription) would see.
pub(crate) fn build_feed(
    scenario: NoticeScenario,
    now: Timestamp,
    context: &Context,
    subscription_scoped: bool,
) -> NoticeFeed {
    let at = |minutes: i64| now + Duration::minutes(minutes);
    let stale = scenario == NoticeScenario::Stale;
    let unavailable = scenario == NoticeScenario::Unavailable;
    let age = if stale { -25 } else { -5 };

    let base = ServiceNotice {
        id: String::new(),
        revision: 1,
        kind: NoticeKind::Announcement,
        severity: NoticeSeverity::Info,
        status: NoticeStatus::Active,
        title: String::new(),
        message: String::new(),
        affected_operations: Vec::new(),
        scope: NoticeScope::default(),
        starts_at: at(-60),
        updated_at: at(age),
        expires_at: at(120),
        details_url: "https://status.example.invalid/tuxlet".to_owned(),
    };

    let outage = ServiceNotice {
        id: "mock-operator-outage".to_owned(),
        kind: NoticeKind::Outage,
        severity: NoticeSeverity::Error,
        title: "Service incident: automated VM operations delayed".to_owned(),
        message:
            "The in-sub operator is experiencing delays. Direct VM lifecycle and existing SSH \
                  sessions remain available."
                .to_owned(),
        affected_operations: vec![
            "scheduled maintenance".to_owned(),
            "automatic cleanup".to_owned(),
        ],
        ..base.clone()
    };
    let maintenance = ServiceNotice {
        id: "mock-bastion-maintenance".to_owned(),
        kind: NoticeKind::Maintenance,
        severity: NoticeSeverity::Warning,
        title: "Bastion maintenance in team-dev".to_owned(),
        message:
            "New connections may be delayed during this maintenance window. Existing sessions are \
                  not affected."
                .to_owned(),
        affected_operations: vec!["connect".to_owned()],
        scope: NoticeScope {
            subscription_id: Some(TEAM_SUBSCRIPTION.to_owned()),
            context: Some("team-dev".to_owned()),
            region: Some("westus3".to_owned()),
        },
        ..base.clone()
    };
    let announcement = ServiceNotice {
        id: "mock-admin-announcement".to_owned(),
        title: "Subscription administration preview is available".to_owned(),
        message:
            "Explore the Admin: Subscription VMs pane and infrastructure teardown previews. All \
                  actions remain static mocks."
                .to_owned(),
        details_url: "https://docs.example.invalid/tuxlet/admin".to_owned(),
        ..base
    };

    let notices = match scenario {
        NoticeScenario::Unavailable | NoticeScenario::Clear => Vec::new(),
        NoticeScenario::Announcement => vec![announcement],
        NoticeScenario::AnnouncementUpdated => vec![ServiceNotice {
            revision: 2,
            title: "Updated: subscription administration preview".to_owned(),
            ..announcement
        }],
        NoticeScenario::Resolved => vec![ServiceNotice {
            revision: 2,
            status: NoticeStatus::Resolved,
            severity: NoticeSeverity::Info,
            title: "Service recovered: automated operations are available".to_owned(),
            message: "The incident is resolved. This recovery notice can be dismissed.".to_owned(),
            ..outage
        }],
        NoticeScenario::Outage | NoticeScenario::Stale => vec![outage, maintenance, announcement],
    };

    let mut notices: Vec<ServiceNotice> = notices
        .into_iter()
        .filter(|notice| {
            notice.starts_at <= now
                && notice.expires_at > now
                && notice
                    .scope
                    .subscription_id
                    .as_ref()
                    .is_none_or(|subscription| *subscription == context.subscription_id)
                && (subscription_scoped
                    || (notice
                        .scope
                        .context
                        .as_ref()
                        .is_none_or(|name| *name == context.name)
                        && notice
                            .scope
                            .region
                            .as_ref()
                            .is_none_or(|region| *region == context.region)))
        })
        .collect();
    notices.sort_by(|left, right| {
        left.severity
            .cmp(&right.severity)
            .then_with(|| right.updated_at.cmp(&left.updated_at))
    });

    NoticeFeed {
        schema_version: 1,
        mock: true,
        published_at: (!unavailable).then(|| at(age)),
        state: match scenario {
            NoticeScenario::Unavailable => FeedState::Unavailable,
            NoticeScenario::Stale => FeedState::Stale,
            _ => FeedState::Fresh,
        },
        last_checked_at: (!unavailable).then(|| at(if stale { -20 } else { 0 })),
        notices,
    }
}

/// The clock the service uses, truncated to whole seconds so timestamps print cleanly.
pub fn now() -> Timestamp {
    Utc::now().trunc_subsecs(0)
}
