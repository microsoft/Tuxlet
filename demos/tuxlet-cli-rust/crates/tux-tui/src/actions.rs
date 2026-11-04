//! Every command the TUI can run, with its key, label and the CLI command it mirrors.

use crate::rows::RowKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Show,
    Start,
    Stop,
    Restart,
    Delete,
    Connect,
    OpenEditor,
    Prepare,
    Ssh,
    Rdp,
    Yubikey,
    New,
    CloseConnection,
    ResumeOperation,
    UseContext,
    Provision,
    Unprovision,
    OnboardUser,
    Configure,
    Doctor,
    Version,
    AuthStatus,
    AuthLogin,
    CreateOptions,
    ToggleDryRun,
    CycleScenario,
    Help,
    Quit,
}

impl Action {
    pub const ALL: [Action; 28] = [
        Self::Show,
        Self::Start,
        Self::Stop,
        Self::Restart,
        Self::Delete,
        Self::Connect,
        Self::OpenEditor,
        Self::Prepare,
        Self::Ssh,
        Self::Rdp,
        Self::Yubikey,
        Self::New,
        Self::CloseConnection,
        Self::ResumeOperation,
        Self::UseContext,
        Self::Provision,
        Self::Unprovision,
        Self::OnboardUser,
        Self::Configure,
        Self::Doctor,
        Self::Version,
        Self::AuthStatus,
        Self::AuthLogin,
        Self::CreateOptions,
        Self::ToggleDryRun,
        Self::CycleScenario,
        Self::Help,
        Self::Quit,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Show => "Show details",
            Self::Start => "Start environment",
            Self::Stop => "Stop (deallocate) environment",
            Self::Restart => "Restart environment",
            Self::Delete => "Delete environment",
            Self::Connect => "Connect",
            Self::OpenEditor => "Connect and open VS Code",
            Self::Prepare => "Prepare connection only",
            Self::Ssh => "SSH into environment",
            Self::Rdp => "Open RDP session",
            Self::Yubikey => "Forward YubiKey",
            Self::New => "Create new environment",
            Self::CloseConnection => "Close connection",
            Self::ResumeOperation => "Resume interrupted operation",
            Self::UseContext => "Use this context",
            Self::Provision => "Provision context infrastructure",
            Self::Unprovision => "Unprovision context infrastructure",
            Self::OnboardUser => "Onboard a user",
            Self::Configure => "Configure a context",
            Self::Doctor => "Run diagnostics",
            Self::Version => "Show version",
            Self::AuthStatus => "Show sign-in status",
            Self::AuthLogin => "Sign in",
            Self::CreateOptions => "Show create options and policies",
            Self::ToggleDryRun => "Toggle dry-run mode",
            Self::CycleScenario => "Cycle notice scenario",
            Self::Help => "Help and keys",
            Self::Quit => "Quit",
        }
    }

    /// The CLI command this mirrors, shown in the palette so the two surfaces stay learnable together.
    pub fn command(self) -> &'static str {
        match self {
            Self::Show => "tux show",
            Self::Start => "tux start",
            Self::Stop => "tux stop",
            Self::Restart => "tux restart",
            Self::Delete => "tux delete",
            Self::Connect => "tux connect",
            Self::OpenEditor => "tux connect --editor vscode",
            Self::Prepare => "tux connect --prepare",
            Self::Ssh => "tux ssh",
            Self::Rdp => "tux rdp",
            Self::Yubikey => "tux yubikey",
            Self::New => "tux create",
            Self::CloseConnection => "tux connections close",
            Self::ResumeOperation => "tux operations resume",
            Self::UseContext => "tux context use",
            Self::Provision => "tux provision",
            Self::Unprovision => "tux unprovision",
            Self::OnboardUser => "tux onboard-user",
            Self::Configure => "tux configure",
            Self::Doctor => "tux doctor",
            Self::Version => "tux version",
            Self::AuthStatus => "tux auth status",
            Self::AuthLogin => "tux auth login",
            Self::CreateOptions => "tux options create",
            Self::ToggleDryRun => "--dry-run",
            Self::CycleScenario => "--scenario",
            Self::Help => "",
            Self::Quit => "",
        }
    }

    /// The row kind this action needs selected, if any.
    fn needs(self) -> Option<Need> {
        match self {
            Self::Show => Some(Need::AnyRow),
            Self::Start
            | Self::Stop
            | Self::Restart
            | Self::Delete
            | Self::Connect
            | Self::OpenEditor
            | Self::Prepare
            | Self::Ssh
            | Self::Rdp
            | Self::Yubikey => Some(Need::Kind(RowKind::Environment)),
            Self::CloseConnection => Some(Need::Kind(RowKind::Connection)),
            Self::ResumeOperation => Some(Need::Kind(RowKind::Operation)),
            Self::UseContext => Some(Need::Kind(RowKind::Context)),
            _ => None,
        }
    }

    pub fn available(self, selected: Option<RowKind>) -> bool {
        match self.needs() {
            None => true,
            Some(Need::AnyRow) => selected.is_some(),
            Some(Need::Kind(kind)) => selected == Some(kind),
        }
    }

    /// The actions offered when Enter is pressed on a row.
    pub fn for_row(kind: RowKind) -> Vec<Action> {
        match kind {
            RowKind::Environment => vec![
                Self::Show,
                Self::Start,
                Self::Stop,
                Self::Restart,
                Self::Connect,
                Self::OpenEditor,
                Self::Prepare,
                Self::Ssh,
                Self::Rdp,
                Self::Yubikey,
                Self::Delete,
            ],
            RowKind::Recipe => vec![Self::Show, Self::New],
            RowKind::Operation => vec![Self::Show, Self::ResumeOperation],
            RowKind::Connection => vec![Self::Show, Self::CloseConnection],
            RowKind::Notice => vec![Self::Show],
            RowKind::Context => {
                vec![
                    Self::Show,
                    Self::UseContext,
                    Self::Provision,
                    Self::Unprovision,
                    Self::OnboardUser,
                    Self::Configure,
                ]
            }
        }
    }

    pub fn from_key(selected: Option<RowKind>, key: char) -> Option<Action> {
        let by_row = match (selected, key) {
            (Some(RowKind::Environment), 's') => Some(Self::Start),
            (Some(RowKind::Environment), 'x') => Some(Self::Stop),
            (Some(RowKind::Environment), 'r') => Some(Self::Restart),
            (Some(RowKind::Environment), 'd') => Some(Self::Delete),
            (Some(RowKind::Environment), 'c') => Some(Self::Connect),
            (Some(RowKind::Environment), 'e') => Some(Self::OpenEditor),
            (Some(RowKind::Environment), 'p') => Some(Self::Prepare),
            (Some(RowKind::Environment), 't') => Some(Self::Ssh),
            (Some(RowKind::Environment), 'g') => Some(Self::Rdp),
            (Some(RowKind::Environment), 'y') => Some(Self::Yubikey),
            (Some(RowKind::Connection), 'x' | 'd') => Some(Self::CloseConnection),
            (Some(RowKind::Operation), 'r') => Some(Self::ResumeOperation),
            (Some(RowKind::Context), 'u') => Some(Self::UseContext),
            (Some(RowKind::Context), 'v') => Some(Self::Provision),
            (Some(RowKind::Context), 'U') => Some(Self::Unprovision),
            (Some(RowKind::Context), 'o') => Some(Self::OnboardUser),
            (Some(RowKind::Context), 'e') => Some(Self::Configure),
            _ => None,
        };
        by_row.or(match key {
            'n' => Some(Self::New),
            'D' => Some(Self::Doctor),
            'V' => Some(Self::Version),
            'a' => Some(Self::AuthStatus),
            'A' => Some(Self::AuthLogin),
            'i' => Some(Self::CreateOptions),
            'P' => Some(Self::ToggleDryRun),
            'S' => Some(Self::CycleScenario),
            '?' => Some(Self::Help),
            'q' => Some(Self::Quit),
            _ => None,
        })
    }

    /// The key that triggers this action for the given row kind, for menus and hints.
    pub fn key_for(self, selected: Option<RowKind>) -> Option<char> {
        ('!'..='~').find(|key| Self::from_key(selected, *key) == Some(self))
    }
}

enum Need {
    AnyRow,
    Kind(RowKind),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_action_is_listed_and_reachable() {
        for action in Action::ALL {
            assert!(!action.label().is_empty());
        }
        let mut seen = Action::ALL.to_vec();
        seen.dedup();
        assert_eq!(seen.len(), Action::ALL.len());
    }

    #[test]
    fn keys_depend_on_the_selected_row() {
        assert_eq!(
            Action::from_key(Some(RowKind::Environment), 'r'),
            Some(Action::Restart)
        );
        assert_eq!(
            Action::from_key(Some(RowKind::Operation), 'r'),
            Some(Action::ResumeOperation)
        );
        assert_eq!(Action::from_key(None, 'r'), None);
        assert_eq!(Action::from_key(None, 'n'), Some(Action::New));
        assert_eq!(Action::Stop.key_for(Some(RowKind::Environment)), Some('x'));
    }

    #[test]
    fn row_menus_only_offer_applicable_actions() {
        for kind in [
            RowKind::Environment,
            RowKind::Recipe,
            RowKind::Operation,
            RowKind::Connection,
            RowKind::Notice,
            RowKind::Context,
        ] {
            for action in Action::for_row(kind) {
                assert!(action.available(Some(kind)), "{action:?} on {kind:?}");
            }
        }
    }
}
