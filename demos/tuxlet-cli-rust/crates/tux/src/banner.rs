//! Advisory service-notice banners printed to stderr before a command's result.

use std::io::{self, Write};

use tuxlet_core::{
    FeedState, MockService, NoticeFeed, NoticeScenario, NoticeSeverity, NoticeTarget, now,
};

use crate::cli::Command;
use crate::terminal::{Tone, paint};

/// The audience a command's banner is resolved for. Owned so it can outlive command dispatch.
enum Scope {
    Context(Option<String>),
    Subscription(String),
    Environment(String),
}

impl Scope {
    fn target(&self) -> NoticeTarget<'_> {
        match self {
            Self::Context(name) => NoticeTarget::Context(name.as_deref()),
            Self::Subscription(id) => NoticeTarget::Subscription(id),
            Self::Environment(selector) => NoticeTarget::Environment(selector),
        }
    }
}

fn scope_for(command: &Command) -> Option<Scope> {
    let environment = |selector: &String| Some(Scope::Environment(selector.clone()));
    let context = |name: &Option<String>| Some(Scope::Context(name.clone()));
    match command {
        // These print machine-friendly or self-describing output, so a banner would only add noise.
        Command::Version | Command::Completions { .. } | Command::Tui | Command::Notices(_) => None,
        Command::Show(args) => environment(&args.environment),
        Command::Start(args)
        | Command::Stop(args)
        | Command::Restart(args)
        | Command::Rdp(args)
        | Command::Yubikey(args) => environment(&args.target.environment),
        Command::Delete(args) => environment(&args.target.environment),
        Command::Connect(args) => environment(&args.target.environment),
        Command::Ssh(args) => environment(&args.target.environment),
        Command::List(args) => match &args.subscription {
            Some(id) => Some(Scope::Subscription(id.clone())),
            None => context(&args.context),
        },
        Command::Create(args) => context(&args.context),
        Command::Provision(args) => context(&args.context),
        Command::OnboardUser(args) => context(&args.context),
        Command::Unprovision(args) => Some(Scope::Context(Some(args.context.clone()))),
        Command::Options(crate::cli::OptionsCommand::Create { context: name }) => context(name),
        _ => Some(Scope::Context(None)),
    }
}

/// Resolves the feed for a command up front, because the command may remove its own target.
/// Failures to fetch notices never affect a command, so errors are swallowed.
pub fn feed_for(
    service: &MockService,
    command: &Command,
    scenario: NoticeScenario,
) -> Option<NoticeFeed> {
    let scope = scope_for(command)?;
    service.notices(scope.target(), scenario, now()).ok()
}

pub fn write(w: &mut dyn Write, feed: &NoticeFeed) -> io::Result<()> {
    for notice in feed.banner_notices() {
        let (label, tone) = match notice.severity {
            NoticeSeverity::Error => ("ERROR", Tone::Error),
            _ => ("WARNING", Tone::Warning),
        };
        writeln!(
            w,
            "{}",
            paint(tone, &format!("[Tuxlet Mock - {label}] {}", notice.title))
        )?;
        writeln!(w, "{}", notice.message)?;
    }
    let caveat = match feed.state {
        FeedState::Fresh => return Ok(()),
        FeedState::Stale => "Cached - status may have changed",
        FeedState::Unavailable => "Service status unavailable",
    };
    writeln!(
        w,
        "{}",
        paint(Tone::Warning, &format!("[Tuxlet Mock] {caveat}"))
    )
}
