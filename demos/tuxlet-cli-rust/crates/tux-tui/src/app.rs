//! Application state and behavior. Everything here is pure: input arrives as key events and ticks,
//! so the whole TUI can be driven and asserted on without a terminal.

use std::time::{Duration, Instant};

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::text::Line;
use ratatui::widgets::TableState;
use serde::Serialize;
use serde_json::Value;
use tuxlet_core::{
    ConfigureRequest, ConnectOptions, Editor, Error, FeedState, MockService, Mode, NoticeScenario,
    NoticeSeverity, NoticeTarget, OperationStatus, Outcome, now,
};

use crate::actions::Action;
use crate::modal::{
    ConfirmModal, FormKind, FormModal, InputKind, InputModal, MenuModal, Modal, OutputModal,
    PaletteModal, Pending, Preview,
};
use crate::rows::{self, Row, RowKind, Tab};
use crate::theme::Health;
use crate::view::{doctor_lines, outcome_lines, value_lines};

/// How often simulated operations advance while any are running.
const TICK: Duration = Duration::from_millis(200);
/// How long a status message stays on screen.
const STATUS_TTL: Duration = Duration::from_secs(6);
/// Commands whose result is worth reading in full, so it opens a dialog instead of a status line.
const OUTPUT_COMMANDS: [&str; 9] = [
    "connect",
    "ssh",
    "rdp",
    "yubikey",
    "auth login",
    "provision",
    "unprovision",
    "onboard-user",
    "configure",
];

pub struct Status {
    pub text: String,
    pub health: Health,
    at: Instant,
}

pub struct App {
    pub service: MockService,
    pub scenario: NoticeScenario,
    pub tab: Tab,
    pub tables: [TableState; 7],
    pub filter: String,
    pub dry_run: bool,
    pub modal: Option<Modal>,
    pub status: Option<Status>,
    pub quit: bool,
    last_tick: Instant,
}

impl App {
    pub fn new(service: MockService, scenario: NoticeScenario) -> Self {
        let mut app = Self {
            service,
            scenario,
            tab: Tab::Environments,
            tables: std::array::from_fn(|_| TableState::default()),
            filter: String::new(),
            dry_run: false,
            modal: None,
            status: None,
            quit: false,
            last_tick: Instant::now(),
        };
        for tab in Tab::ALL {
            app.tab = tab;
            app.clamp();
        }
        app.tab = Tab::Environments;
        app
    }

    // ----- Rows and selection -----

    pub fn rows(&self) -> Vec<Row> {
        let mut rows = rows::build(&self.service, self.tab, self.scenario);
        let needle = self.filter.trim().to_lowercase();
        if !needle.is_empty() {
            rows.retain(|row| row.matches(&needle));
        }
        rows
    }

    pub fn selected_row(&self) -> Option<Row> {
        let index = self.tables[self.tab.index()].selected()?;
        self.rows().into_iter().nth(index)
    }

    fn clamp(&mut self) {
        let len = self.rows().len();
        let table = &mut self.tables[self.tab.index()];
        match (len, table.selected()) {
            (0, _) => table.select(None),
            (_, None) => table.select(Some(0)),
            (len, Some(index)) if index >= len => table.select(Some(len - 1)),
            _ => {}
        }
    }

    pub fn move_selection(&mut self, delta: isize) {
        let len = self.rows().len();
        if len == 0 {
            return;
        }
        let table = &mut self.tables[self.tab.index()];
        let current = table.selected().unwrap_or(0) as isize;
        table.select(Some((current + delta).clamp(0, len as isize - 1) as usize));
    }

    fn select_key(&mut self, key: &str) {
        if let Some(index) = self.rows().iter().position(|row| row.key == key) {
            self.tables[self.tab.index()].select(Some(index));
        }
    }

    fn switch_tab(&mut self, tab: Tab) {
        if tab != self.tab {
            self.tab = tab;
            self.filter.clear();
        }
        self.clamp();
    }

    // ----- Status and dialogs -----

    pub fn say(&mut self, health: Health, text: impl Into<String>) {
        self.status = Some(Status {
            text: text.into(),
            health,
            at: Instant::now(),
        });
    }

    fn fail(&mut self, error: &Error) {
        self.say(Health::Bad, error.to_string());
    }

    fn open_output(&mut self, title: impl Into<String>, lines: Vec<Line<'static>>) {
        self.modal = Some(Modal::Output(OutputModal {
            title: title.into(),
            lines,
            scroll: 0,
        }));
    }

    fn mode(&self) -> Mode {
        Mode::from_dry_run(self.dry_run)
    }

    /// Notices that deserve a banner under the title, as colored lines.
    pub fn banner(&self) -> Vec<(Health, String)> {
        let Ok(feed) = self
            .service
            .notices(NoticeTarget::Context(None), self.scenario, now())
        else {
            return Vec::new();
        };
        let mut lines: Vec<(Health, String)> = feed
            .banner_notices()
            .map(|notice| {
                let (health, label) = match notice.severity {
                    NoticeSeverity::Error => (Health::Bad, "ERROR"),
                    _ => (Health::Warn, "WARNING"),
                };
                (
                    health,
                    format!("[{label}] {} - {}", notice.title, notice.message),
                )
            })
            .collect();
        match feed.state {
            FeedState::Fresh => {}
            FeedState::Stale => {
                lines.push((Health::Warn, "Cached - status may have changed".to_owned()))
            }
            FeedState::Unavailable => {
                lines.push((Health::Warn, "Service status unavailable".to_owned()))
            }
        }
        lines
    }

    pub fn palette_items(&self, palette: &PaletteModal) -> Vec<Action> {
        let kind = self.selected_row().map(|row| row.kind);
        Action::ALL
            .into_iter()
            .filter(|action| action.available(kind) && palette.accepts(*action))
            .collect()
    }

    // ----- Time -----

    pub fn on_tick(&mut self, now: Instant) {
        if self
            .status
            .as_ref()
            .is_some_and(|status| now.saturating_duration_since(status.at) >= STATUS_TTL)
        {
            self.status = None;
        }
        if !self.service.has_running_operations()
            || now.saturating_duration_since(self.last_tick) < TICK
        {
            return;
        }
        self.last_tick = now;
        let running: Vec<(String, String)> = self
            .service
            .operations()
            .iter()
            .filter(|operation| operation.status == OperationStatus::Running)
            .map(|operation| {
                (
                    operation.id.clone(),
                    operation.target.clone().unwrap_or_default(),
                )
            })
            .collect();
        if !self.service.tick() {
            return;
        }
        for (id, target) in running {
            if self
                .service
                .operation(&id)
                .is_ok_and(|operation| operation.status == OperationStatus::Succeeded)
            {
                self.say(Health::Good, format!("{target} is ready ({id})"));
            }
        }
        self.clamp();
    }

    // ----- Input -----

    pub fn on_key(&mut self, event: KeyEvent) {
        if event.modifiers.contains(KeyModifiers::CONTROL) && event.code == KeyCode::Char('c') {
            self.quit = true;
            return;
        }
        let Some(modal) = self.modal.take() else {
            self.main_key(event);
            return;
        };
        let kept = match modal {
            Modal::Help => self.help_key(event),
            Modal::Output(output) => self.output_key(output, event),
            Modal::Confirm(confirm) => self.confirm_key(confirm, event),
            Modal::Menu(menu) => self.menu_key(menu, event),
            Modal::Palette(palette) => self.palette_key(palette, event),
            Modal::Input(input) => self.input_key(input, event),
            Modal::Form(form) => self.form_key(form, event),
        };
        // A handler that opened a follow-up dialog wins over restoring the one it handled.
        if self.modal.is_none() {
            self.modal = kept;
        }
    }

    fn main_key(&mut self, event: KeyEvent) {
        let control = event.modifiers.contains(KeyModifiers::CONTROL);
        match event.code {
            KeyCode::Char('p') if control => {
                self.modal = Some(Modal::Palette(PaletteModal::default()))
            }
            KeyCode::Char(':') => self.modal = Some(Modal::Palette(PaletteModal::default())),
            KeyCode::Tab | KeyCode::Right | KeyCode::Char('l') => self.switch_tab(self.tab.next()),
            KeyCode::BackTab | KeyCode::Left | KeyCode::Char('h') => {
                self.switch_tab(self.tab.prev())
            }
            KeyCode::Char(digit @ '1'..='7') => {
                self.switch_tab(Tab::ALL[usize::from(digit as u8 - b'1')]);
            }
            KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
            KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
            KeyCode::PageDown => self.move_selection(10),
            KeyCode::PageUp => self.move_selection(-10),
            KeyCode::Home => self.move_selection(isize::MIN / 2),
            KeyCode::End => self.move_selection(isize::MAX / 2),
            KeyCode::Enter => self.open_menu(),
            KeyCode::Char('/') => self.modal = Some(Modal::Input(InputModal::filter(&self.filter))),
            KeyCode::Esc => {
                self.filter.clear();
                self.clamp();
            }
            KeyCode::Char(ch) if !control => {
                let kind = self.selected_row().map(|row| row.kind);
                if let Some(action) = Action::from_key(kind, ch) {
                    self.run_action(action);
                }
            }
            _ => {}
        }
    }

    fn open_menu(&mut self) {
        match self.selected_row() {
            Some(row) => {
                let items = Action::for_row(row.kind);
                self.modal = Some(Modal::Menu(MenuModal {
                    title: row.name,
                    items,
                    selected: 0,
                }));
            }
            None => self.say(Health::Muted, "Nothing is selected."),
        }
    }

    fn help_key(&mut self, event: KeyEvent) -> Option<Modal> {
        match event.code {
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q' | '?') => None,
            _ => Some(Modal::Help),
        }
    }

    fn output_key(&mut self, mut output: OutputModal, event: KeyEvent) -> Option<Modal> {
        let max = u16::try_from(output.lines.len()).unwrap_or(u16::MAX);
        match event.code {
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => return None,
            KeyCode::Down | KeyCode::Char('j') => output.scroll = (output.scroll + 1).min(max),
            KeyCode::Up | KeyCode::Char('k') => output.scroll = output.scroll.saturating_sub(1),
            KeyCode::PageDown => output.scroll = (output.scroll + 10).min(max),
            KeyCode::PageUp => output.scroll = output.scroll.saturating_sub(10),
            KeyCode::Home => output.scroll = 0,
            _ => {}
        }
        Some(Modal::Output(output))
    }

    fn menu_key(&mut self, mut menu: MenuModal, event: KeyEvent) -> Option<Modal> {
        match event.code {
            KeyCode::Esc | KeyCode::Char('q') => return None,
            KeyCode::Down | KeyCode::Char('j') => {
                menu.selected = (menu.selected + 1) % menu.items.len()
            }
            KeyCode::Up | KeyCode::Char('k') => {
                menu.selected = (menu.selected + menu.items.len() - 1) % menu.items.len();
            }
            KeyCode::Enter => {
                self.run_action(menu.items[menu.selected]);
                return None;
            }
            _ => {}
        }
        Some(Modal::Menu(menu))
    }

    fn palette_key(&mut self, mut palette: PaletteModal, event: KeyEvent) -> Option<Modal> {
        let items = self.palette_items(&palette);
        let count = items.len().max(1);
        match event.code {
            KeyCode::Esc => return None,
            KeyCode::Enter => {
                if let Some(action) = items.get(palette.selected).copied() {
                    self.run_action(action);
                }
                return None;
            }
            KeyCode::Down | KeyCode::Tab => palette.selected = (palette.selected + 1) % count,
            KeyCode::Up | KeyCode::BackTab => {
                palette.selected = (palette.selected + count - 1) % count
            }
            KeyCode::Backspace => {
                palette.query.pop();
                palette.selected = 0;
            }
            KeyCode::Char(ch) if !event.modifiers.contains(KeyModifiers::CONTROL) => {
                palette.query.push(ch);
                palette.selected = 0;
            }
            _ => {}
        }
        Some(Modal::Palette(palette))
    }

    fn input_key(&mut self, mut input: InputModal, event: KeyEvent) -> Option<Modal> {
        match event.code {
            KeyCode::Esc => {
                if input.kind == InputKind::Filter {
                    self.set_filter(String::new());
                }
                return None;
            }
            KeyCode::Enter => return self.submit_input(input),
            KeyCode::Backspace => {
                input.value.pop();
            }
            KeyCode::Char(ch) if !event.modifiers.contains(KeyModifiers::CONTROL) => {
                input.value.push(ch)
            }
            _ => return Some(Modal::Input(input)),
        }
        if input.kind == InputKind::Filter {
            self.set_filter(input.value.clone());
        }
        Some(Modal::Input(input))
    }

    fn set_filter(&mut self, filter: String) {
        self.filter = filter;
        self.tables[self.tab.index()].select(Some(0));
        self.clamp();
    }

    fn submit_input(&mut self, input: InputModal) -> Option<Modal> {
        let mode = self.mode();
        match input.kind.clone() {
            InputKind::Filter => {}
            InputKind::Onboard { context } => {
                let alias = input.value.trim().to_owned();
                if alias.is_empty() {
                    return Some(Modal::Input(input));
                }
                let result = self.service.onboard_user(&alias, Some(&context), mode);
                self.report(result);
            }
            InputKind::Ssh { key } => {
                let command: Vec<String> =
                    input.value.split_whitespace().map(str::to_owned).collect();
                let result = self.service.ssh(&key, &command, mode);
                self.report(result);
            }
        }
        None
    }

    fn confirm_key(&mut self, mut confirm: ConfirmModal, event: KeyEvent) -> Option<Modal> {
        match event.code {
            KeyCode::Char('y' | 'Y') => {
                if confirm.blocked {
                    return Some(Modal::Confirm(confirm));
                }
                let result = match &confirm.pending {
                    Pending::Delete { key } => self.service.delete(key, true, Mode::Execute),
                    Pending::Unprovision {
                        context,
                        include_vms,
                    } => self
                        .service
                        .unprovision(context, *include_vms, true, Mode::Execute),
                };
                self.report(result);
                None
            }
            KeyCode::Char('i' | 'I') => {
                if let Pending::Unprovision {
                    context,
                    include_vms,
                } = &mut confirm.pending
                {
                    *include_vms = !*include_vms;
                    match self
                        .service
                        .unprovision(context, *include_vms, false, Mode::DryRun)
                    {
                        Ok(plan) => {
                            confirm.blocked = is_blocked(&plan);
                            confirm.plan = plan;
                        }
                        Err(error) => {
                            self.fail(&error);
                            return None;
                        }
                    }
                }
                Some(Modal::Confirm(confirm))
            }
            KeyCode::Esc | KeyCode::Char('n' | 'N' | 'q') => {
                self.say(Health::Muted, "Cancelled. Nothing was changed.");
                None
            }
            _ => Some(Modal::Confirm(confirm)),
        }
    }

    fn form_key(&mut self, mut form: FormModal, event: KeyEvent) -> Option<Modal> {
        let mut edited = false;
        match event.code {
            KeyCode::Esc => return None,
            KeyCode::Enter => return self.submit_form(form),
            KeyCode::Tab | KeyCode::Down => form.focus_next(1),
            KeyCode::BackTab | KeyCode::Up => form.focus_next(-1),
            KeyCode::Left if form.is_select_focused() => {
                form.cycle(-1);
                edited = true;
            }
            KeyCode::Right | KeyCode::Char(' ') if form.is_select_focused() => {
                form.cycle(1);
                edited = true;
            }
            KeyCode::Backspace => {
                form.backspace();
                edited = true;
            }
            KeyCode::Char(ch) if !event.modifiers.contains(KeyModifiers::CONTROL) => {
                form.type_char(ch);
                edited = true;
            }
            _ => {}
        }
        if edited {
            if form.kind == FormKind::Create && form.focus == 1 {
                form.sync_recipe(self.service.recipes());
            }
            self.refresh_preview(&mut form);
        }
        Some(Modal::Form(form))
    }

    // ----- Forms -----

    fn open_form(&mut self, mut form: FormModal) {
        self.refresh_preview(&mut form);
        self.modal = Some(Modal::Form(form));
    }

    fn refresh_preview(&mut self, form: &mut FormModal) {
        let result = match form.kind {
            FormKind::Create => self.service.create(&form.create_request(), Mode::DryRun),
            FormKind::Configure => {
                let request = self.configure_request(form);
                self.service.configure(&request, Mode::DryRun)
            }
        };
        form.preview = match result {
            Ok(outcome) => Preview::Plan(plan_lines(&outcome)),
            Err(error) => Preview::Error(error.to_string()),
        };
    }

    /// Only fields the user changed are sent, so editing one value does not restate the rest.
    fn configure_request(&self, form: &FormModal) -> ConfigureRequest {
        let name = form.value(0).unwrap_or_default();
        let existing = self
            .service
            .contexts()
            .iter()
            .find(|context| context.name == name);
        let changed = |field: usize, current: Option<&String>| {
            let value = form.value(field);
            if value.as_ref() == current {
                None
            } else {
                value
            }
        };
        ConfigureRequest {
            subscription_id: changed(1, existing.map(|context| &context.subscription_id)),
            subscription_name: changed(2, existing.map(|context| &context.subscription_name)),
            resource_group: changed(3, existing.map(|context| &context.resource_group)),
            region: changed(4, existing.map(|context| &context.region)),
            name,
        }
    }

    fn submit_form(&mut self, mut form: FormModal) -> Option<Modal> {
        let mode = self.mode();
        let result = match form.kind {
            FormKind::Create => self.service.create(&form.create_request(), mode),
            FormKind::Configure => {
                let request = self.configure_request(&form);
                self.service.configure(&request, mode)
            }
        };
        match result {
            Ok(outcome) => {
                self.report(Ok(outcome));
                None
            }
            Err(error) => {
                form.preview = Preview::Error(error.to_string());
                Some(Modal::Form(form))
            }
        }
    }

    // ----- Actions -----

    pub fn run_action(&mut self, action: Action) {
        let row = self.selected_row();
        let kind = row.as_ref().map(|row| row.kind);
        if !action.available(kind) {
            self.say(
                Health::Warn,
                format!("Select a matching row first: {}.", action.label()),
            );
            return;
        }
        let mode = self.mode();
        let key = row.as_ref().map(|row| row.key.clone()).unwrap_or_default();
        let name = row.as_ref().map(|row| row.name.clone()).unwrap_or_default();
        match action {
            Action::Show => {
                if let Some(row) = &row {
                    self.open_output(row.name.clone(), value_lines(&row.value));
                }
            }
            Action::Start => {
                let result = self.service.start(&key, mode);
                self.report(result);
            }
            Action::Stop => {
                let result = self.service.stop(&key, mode);
                self.report(result);
            }
            Action::Restart => {
                let result = self.service.restart(&key, mode);
                self.report(result);
            }
            Action::Delete => {
                let plan = self.service.delete(&key, false, Mode::DryRun);
                self.confirm_or_preview(plan, Pending::Delete { key }, "Delete");
            }
            Action::Connect => {
                let result = self.service.connect(&key, ConnectOptions::default(), mode);
                self.report(result);
            }
            Action::OpenEditor => {
                let options = ConnectOptions {
                    prepare: false,
                    editor: Some(Editor::Vscode),
                };
                let result = self.service.connect(&key, options, mode);
                self.report(result);
            }
            Action::Prepare => {
                let options = ConnectOptions {
                    prepare: true,
                    editor: None,
                };
                let result = self.service.connect(&key, options, mode);
                self.report(result);
            }
            Action::Ssh => {
                self.modal = Some(Modal::Input(InputModal {
                    kind: InputKind::Ssh { key },
                    title: format!("ssh {name}"),
                    prompt: "Remote command (optional): ",
                    value: String::new(),
                }));
            }
            Action::Rdp => {
                let result = self.service.rdp(&key, mode);
                self.report(result);
            }
            Action::Yubikey => {
                let result = self.service.yubikey(&key, mode);
                self.report(result);
            }
            Action::New => {
                let preselect = row
                    .as_ref()
                    .filter(|row| row.kind == RowKind::Recipe)
                    .map(|row| row.key.as_str());
                let form = FormModal::create(self.service.recipes(), preselect);
                self.open_form(form);
            }
            Action::CloseConnection => {
                let result = self.service.close_connection(&key, mode);
                self.report(result);
            }
            Action::ResumeOperation => {
                let result = self.service.resume_operation(&key, mode);
                self.report(result);
            }
            Action::UseContext => {
                let result = self.service.use_context(&key, mode);
                self.report(result);
            }
            Action::Provision => {
                let context = self.context_target(row.as_ref());
                let result = self.service.provision(Some(&context), mode);
                self.report(result);
            }
            Action::Unprovision => {
                let context = self.context_target(row.as_ref());
                let plan = self
                    .service
                    .unprovision(&context, false, false, Mode::DryRun);
                let pending = Pending::Unprovision {
                    context,
                    include_vms: false,
                };
                self.confirm_or_preview(plan, pending, "Unprovision");
            }
            Action::OnboardUser => {
                let context = self.context_target(row.as_ref());
                self.modal = Some(Modal::Input(InputModal {
                    title: format!("Onboard a user into {context}"),
                    kind: InputKind::Onboard { context },
                    prompt: "User alias: ",
                    value: String::new(),
                }));
            }
            Action::Configure => {
                let selected = row
                    .as_ref()
                    .filter(|row| row.kind == RowKind::Context)
                    .map(|row| row.key.as_str());
                let form = match self
                    .service
                    .contexts()
                    .iter()
                    .find(|context| Some(context.name.as_str()) == selected)
                {
                    Some(context) => FormModal::configure(
                        &context.name,
                        &context.subscription_id,
                        &context.subscription_name,
                        &context.resource_group,
                        &context.region,
                    ),
                    None => FormModal::configure("", "", "", "", ""),
                };
                self.open_form(form);
            }
            Action::Doctor => {
                let report = self.service.doctor();
                self.open_output("tux doctor", doctor_lines(&report));
            }
            Action::Version => {
                let lines = value_lines(&json(&self.service.version()));
                self.open_output("tux version", lines);
            }
            Action::AuthStatus => {
                let lines = value_lines(&json(&self.service.auth_status()));
                self.open_output("tux auth status", lines);
            }
            Action::AuthLogin => {
                let outcome = self.service.auth_login(mode);
                self.report(Ok(outcome));
            }
            Action::CreateOptions => match self.service.create_options(None) {
                Ok(options) => self.open_output("tux options create", value_lines(&json(&options))),
                Err(error) => self.fail(&error),
            },
            Action::ToggleDryRun => {
                self.dry_run = !self.dry_run;
                let text = if self.dry_run {
                    "Dry-run on: commands preview their plan and change nothing."
                } else {
                    "Dry-run off: commands change the in-memory demo state."
                };
                self.say(
                    if self.dry_run {
                        Health::Active
                    } else {
                        Health::Plain
                    },
                    text,
                );
            }
            Action::CycleScenario => {
                self.scenario = self.scenario.next();
                self.say(Health::Plain, format!("Notice scenario: {}", self.scenario));
            }
            Action::Help => self.modal = Some(Modal::Help),
            Action::Quit => self.quit = true,
        }
        self.clamp();
    }

    /// The selected context row, or the active context when the action is run from elsewhere.
    fn context_target(&self, row: Option<&Row>) -> String {
        match row {
            Some(row) if row.kind == RowKind::Context => row.key.clone(),
            _ => self.service.active_context().name.clone(),
        }
    }

    /// Destructive commands show their plan and wait for a yes, unless dry-run mode already only previews.
    fn confirm_or_preview(
        &mut self,
        plan: tuxlet_core::Result<Outcome>,
        pending: Pending,
        verb: &str,
    ) {
        let plan = match plan {
            Ok(plan) => plan,
            Err(error) => return self.fail(&error),
        };
        if self.dry_run {
            self.report(Ok(plan));
            return;
        }
        self.modal = Some(Modal::Confirm(ConfirmModal {
            title: format!("{verb} {}?", plan.target),
            blocked: is_blocked(&plan),
            plan,
            pending,
        }));
    }

    /// Shows a command's result and returns it. Long results open a dialog; short ones go to the status line.
    fn report(&mut self, result: tuxlet_core::Result<Outcome>) -> Option<Outcome> {
        let outcome = match result {
            Ok(outcome) => outcome,
            Err(error) => {
                self.fail(&error);
                return None;
            }
        };
        if outcome.is_dry_run() || OUTPUT_COMMANDS.contains(&outcome.command.as_str()) {
            self.open_output(
                format!("tux {} {}", outcome.command, outcome.target),
                outcome_lines(&outcome),
            );
        } else {
            self.say(Health::Good, summary(&outcome));
        }
        if outcome.command == "create"
            && !outcome.is_dry_run()
            && let Some(id) = outcome.detail_str("operationId")
        {
            self.switch_tab(Tab::Operations);
            self.select_key(id);
        }
        self.clamp();
        Some(outcome)
    }
}

fn json(item: &impl Serialize) -> Value {
    serde_json::to_value(item).unwrap_or(Value::Null)
}

fn is_blocked(plan: &Outcome) -> bool {
    plan.details.get("canUnprovision").and_then(Value::as_bool) == Some(false)
}

fn summary(outcome: &Outcome) -> String {
    let head = format!("{} {}", outcome.command, outcome.target);
    if outcome.command == "create"
        && let Some(id) = outcome.detail_str("operationId")
    {
        return format!("{head}: provisioning as {id}");
    }
    match outcome.consequences.first() {
        Some(first) => format!("{head}: {first}"),
        None => outcome.message.clone(),
    }
}

/// A short plan for a form's live preview: what would be created or changed.
fn plan_lines(outcome: &Outcome) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(Value::Object(inputs)) = outcome.details.get("resolvedInputs") {
        let text = |key: &str| inputs.get(key).and_then(Value::as_str).unwrap_or("-");
        lines.push(format!(
            "{} - {} on {} in {} ({})",
            text("name"),
            text("recipe"),
            text("vmSize"),
            text("region"),
            text("context")
        ));
    }
    lines.extend(outcome.consequences.iter().map(|item| format!("- {item}")));
    lines
}
