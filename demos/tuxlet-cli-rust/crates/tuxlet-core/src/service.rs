//! An in-memory stand-in for the Tuxlet service.
//!
//! Reads return typed fixtures. Mutations return an [`Outcome`] and, when executed, change only
//! this struct. Nothing here reaches Azure, the network, or the local machine.

use chrono::Duration;

use crate::error::{Error, Result};
use crate::fixtures::{self, DEMO_TENANT, DEMO_USER};
use crate::model::{
    AuthStatus, CheckStatus, Connection, ConnectionKind, ConnectionStatus, Context, CreateDefaults,
    CreateOptions, DoctorCheck, DoctorReport, Editor, Environment, Operation, OperationStatus,
    PowerState, Recipe, ResolvedCreate, Timestamp, VersionInfo,
};
use crate::notices::{NoticeFeed, NoticeScenario, build_feed, now};
use crate::operations::PROGRESS_PER_TICK;
use crate::outcome::{Mode, Outcome};

/// Which environments a listing covers.
#[derive(Debug, Clone, Copy)]
pub enum ListScope<'a> {
    /// The caller's own resource group in a context (the active context when `None`).
    Context(Option<&'a str>),
    /// Every VM in a subscription, for administrators.
    Subscription(&'a str),
}

/// Which audience a notice feed is resolved for.
#[derive(Debug, Clone, Copy)]
pub enum NoticeTarget<'a> {
    Context(Option<&'a str>),
    Subscription(&'a str),
    Environment(&'a str),
}

#[derive(Debug, Clone, Default)]
pub struct CreateRequest {
    pub name: Option<String>,
    pub recipe: String,
    pub context: Option<String>,
    pub region: Option<String>,
    pub vm_size: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ConfigureRequest {
    pub name: String,
    pub subscription_id: Option<String>,
    pub subscription_name: Option<String>,
    pub resource_group: Option<String>,
    pub region: Option<String>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ConnectOptions {
    pub prepare: bool,
    pub editor: Option<Editor>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PowerAction {
    Start,
    Stop,
    Restart,
}

struct OpenSpec<'a> {
    kind: ConnectionKind,
    command: &'static str,
    prepare: bool,
    editor: Option<Editor>,
    remote_command: &'a [String],
}

#[derive(Debug, Clone)]
pub struct MockService {
    signed_in: bool,
    contexts: Vec<Context>,
    recipes: Vec<Recipe>,
    environments: Vec<Environment>,
    operations: Vec<Operation>,
    connections: Vec<Connection>,
    next_operation: u32,
    next_port: u16,
    next_name: u32,
}

impl Default for MockService {
    fn default() -> Self {
        Self::new()
    }
}

impl MockService {
    pub fn new() -> Self {
        Self {
            signed_in: true,
            contexts: fixtures::contexts(),
            recipes: fixtures::recipes(),
            environments: fixtures::environments(),
            operations: fixtures::operations(),
            connections: fixtures::connections(),
            next_operation: 6001,
            next_port: 52191,
            next_name: 1,
        }
    }

    // ----- Installation, identity, and context -----

    pub fn version(&self) -> VersionInfo {
        VersionInfo {
            cli: env!("CARGO_PKG_VERSION").to_owned(),
            core: env!("CARGO_PKG_VERSION").to_owned(),
            protocol: "1".to_owned(),
            mode: "mock".to_owned(),
        }
    }

    pub fn doctor(&self) -> DoctorReport {
        let context = self.active_context();
        let check = |name: &str, status: CheckStatus, detail: String| DoctorCheck {
            name: name.to_owned(),
            status,
            detail,
        };
        let checks = vec![
            if self.signed_in {
                check(
                    "Azure authentication",
                    CheckStatus::Ok,
                    format!("Signed in as {DEMO_USER} (simulated)."),
                )
            } else {
                check(
                    "Azure authentication",
                    CheckStatus::Fail,
                    "Not signed in. Run `tux auth login`.".into(),
                )
            },
            check("Azure CLI", CheckStatus::Ok, "Found (simulated).".into()),
            check(
                "Bastion extension",
                CheckStatus::Ok,
                "Installed (simulated).".into(),
            ),
            check("SSH client", CheckStatus::Ok, "Found (simulated).".into()),
            check(
                "YubiKey forwarding",
                CheckStatus::Ok,
                "A YubiKey is available (simulated).".into(),
            ),
            check(
                "Catalog",
                CheckStatus::Ok,
                format!("{} demo recipes.", self.recipes.len()),
            ),
            if context.provisioned {
                check(
                    "Active context",
                    CheckStatus::Ok,
                    format!(
                        "{} ({}) is provisioned.",
                        context.name, context.subscription_name
                    ),
                )
            } else {
                check(
                    "Active context",
                    CheckStatus::Warn,
                    format!(
                        "{} ({}) is not provisioned. Ask an administrator to run `tux provision`.",
                        context.name, context.subscription_name
                    ),
                )
            },
        ];
        let overall = checks
            .iter()
            .map(|check| check.status)
            .max()
            .unwrap_or(CheckStatus::Ok);
        DoctorReport { overall, checks }
    }

    pub fn auth_status(&self) -> AuthStatus {
        AuthStatus {
            authenticated: self.signed_in,
            account: self.signed_in.then(|| DEMO_USER.to_owned()),
            tenant: self.signed_in.then(|| DEMO_TENANT.to_owned()),
            mock: true,
        }
    }

    pub fn auth_login(&mut self, mode: Mode) -> Outcome {
        if !mode.is_dry_run() {
            self.signed_in = true;
        }
        Outcome::new(mode, "auth login", DEMO_USER)
            .consequences([
                "Open the Microsoft sign-in page (simulated)",
                "Cache the sign-in for this session (simulated)",
            ])
            .detail("account", DEMO_USER)
            .detail("tenant", DEMO_TENANT)
    }

    pub fn contexts(&self) -> &[Context] {
        &self.contexts
    }

    pub fn active_context(&self) -> &Context {
        self.contexts
            .iter()
            .find(|context| context.active)
            .unwrap_or(&self.contexts[0])
    }

    /// Resolves a context by name, or the active context when no name is given.
    pub fn context(&self, name: Option<&str>) -> Result<&Context> {
        match name {
            None => Ok(self.active_context()),
            Some(name) => self
                .contexts
                .iter()
                .find(|context| context.name == name)
                .ok_or_else(|| Error::ContextNotFound(name.to_owned())),
        }
    }

    fn context_by_subscription(&self, subscription_id: &str) -> Result<&Context> {
        self.contexts
            .iter()
            .find(|context| {
                context
                    .subscription_id
                    .eq_ignore_ascii_case(subscription_id)
            })
            .ok_or_else(|| Error::SubscriptionNotFound(subscription_id.to_owned()))
    }

    pub fn use_context(&mut self, name: &str, mode: Mode) -> Result<Outcome> {
        let context = self.context(Some(name))?.clone();
        if !mode.is_dry_run() {
            for candidate in &mut self.contexts {
                candidate.active = candidate.name == context.name;
            }
        }
        let active = Context {
            active: true,
            ..context
        };
        Ok(Outcome::new(mode, "context use", &active.name)
            .consequences([format!("Make {} the active context", active.name)])
            .detail("context", &active))
    }

    pub fn configure(&mut self, request: &ConfigureRequest, mode: Mode) -> Result<Outcome> {
        let name = request.name.trim();
        if name.is_empty() || name.contains(char::is_whitespace) {
            return Err(Error::Invalid(
                "A context name must be non-empty and contain no spaces.".into(),
            ));
        }
        if let Some(subscription) = &request.subscription_id
            && !looks_like_guid(subscription)
        {
            return Err(Error::Invalid(format!(
                "\"{subscription}\" is not a subscription ID (expected a GUID)."
            )));
        }
        let existing = self
            .contexts
            .iter()
            .position(|context| context.name == name);
        let mut context = match existing {
            Some(index) => self.contexts[index].clone(),
            None => Context {
                name: name.to_owned(),
                subscription_id: request.subscription_id.clone().ok_or_else(|| {
                    Error::Invalid(format!("New context \"{name}\" requires --subscription."))
                })?,
                subscription_name: "Unnamed subscription".to_owned(),
                resource_group: format!("tuxlet-{name}"),
                region: "westus3".to_owned(),
                provisioned: false,
                active: false,
            },
        };
        let mut changes = Vec::new();
        let mut apply = |label: &str, value: &Option<String>, field: &mut String| {
            if let Some(value) = value {
                changes.push(format!("Set {label} to {value}"));
                field.clone_from(value);
            }
        };
        apply(
            "subscription",
            &request.subscription_id,
            &mut context.subscription_id,
        );
        apply(
            "subscription name",
            &request.subscription_name,
            &mut context.subscription_name,
        );
        apply(
            "resource group",
            &request.resource_group,
            &mut context.resource_group,
        );
        apply("region", &request.region, &mut context.region);
        let headline = if existing.is_some() { "Update" } else { "Add" };
        changes.insert(0, format!("{headline} context {name}"));

        let outcome = Outcome::new(mode, "configure", name)
            .consequences(changes)
            .detail("context", &context);
        if !mode.is_dry_run() {
            match existing {
                Some(index) => self.contexts[index] = context,
                None => self.contexts.push(context),
            }
        }
        Ok(outcome)
    }

    // ----- Administrator setup and teardown -----

    pub fn provision(&mut self, context: Option<&str>, mode: Mode) -> Result<Outcome> {
        let mut context = self.context(context)?.clone();
        let consequences = [
            "Shared resource group and networking",
            "Standard Bastion",
            "In-sub operator and role assignments",
        ];
        let operation = (!mode.is_dry_run()).then(|| {
            context.provisioned = true;
            self.set_provisioned(&context.name, true);
            self.record_operation(
                "provision",
                &context.name,
                format!("Provisioned shared infrastructure for {}.", context.name),
            )
        });
        let mut outcome = Outcome::new(mode, "provision", &context.name)
            .consequences(consequences)
            .detail("context", &context);
        if let Some(operation) = operation {
            outcome = outcome.detail("operationId", operation);
        }
        Ok(outcome)
    }

    pub fn onboard_user(
        &mut self,
        alias: &str,
        context: Option<&str>,
        mode: Mode,
    ) -> Result<Outcome> {
        if alias.is_empty() || alias.contains(char::is_whitespace) {
            return Err(Error::Invalid(
                "A user alias must be non-empty and contain no spaces.".into(),
            ));
        }
        let context = self.context(context)?.clone();
        if !context.provisioned {
            return Err(Error::NotProvisioned(context.name));
        }
        let operation = (!mode.is_dry_run()).then(|| {
            self.record_operation(
                "onboard-user",
                alias,
                format!("Granted {alias} access in {}.", context.name),
            )
        });
        let mut outcome = Outcome::new(mode, "onboard-user", alias)
            .consequences([
                format!("Per-user resource group in {}", context.name),
                "RG-scoped access".to_owned(),
            ])
            .detail("alias", alias)
            .detail("context", &context.name);
        if let Some(operation) = operation {
            outcome = outcome.detail("operationId", operation);
        }
        Ok(outcome)
    }

    pub fn unprovision(
        &mut self,
        context: &str,
        include_vms: bool,
        confirmed: bool,
        mode: Mode,
    ) -> Result<Outcome> {
        let mut context = self.context(Some(context))?.clone();
        let dependent: Vec<&Environment> = self
            .environments
            .iter()
            .filter(|environment| environment.context.as_deref() == Some(context.name.as_str()))
            .collect();
        let blocking_vms: Vec<String> = if include_vms {
            Vec::new()
        } else {
            dependent
                .iter()
                .map(|environment| environment.id.clone())
                .collect()
        };
        let mut removed: Vec<String> = Vec::new();
        if include_vms {
            removed.extend(
                dependent
                    .iter()
                    .map(|environment| format!("{}: VM, NIC, OS disk, data disks", environment.id)),
            );
        }
        if context.provisioned {
            removed.extend(
                [
                    "Context-owned shared networking",
                    "Standard Bastion and its public IP",
                    "In-sub operator and Tuxlet-managed role assignments",
                ]
                .map(str::to_owned),
            );
        }
        if !mode.is_dry_run() {
            if !blocking_vms.is_empty() {
                return Err(Error::DependentVms(context.name));
            }
            if !confirmed {
                return Err(Error::ConfirmationRequired(format!(
                    "Unprovisioning {}",
                    context.name
                )));
            }
        }

        let mut outcome = Outcome::new(mode, "unprovision", &context.name)
            .consequences(removed)
            .retained([
                "Subscription",
                "Resource groups",
                "Unrelated resources and role assignments",
                "Central monitoring",
            ])
            .detail(
                "scope",
                if include_vms {
                    "full"
                } else {
                    "infrastructure-only"
                },
            )
            .detail("blockingVms", &blocking_vms)
            .detail("canUnprovision", blocking_vms.is_empty());
        if mode.is_dry_run() && !blocking_vms.is_empty() {
            outcome = outcome.message(format!(
                "Blocked: {} dependent VM(s) in {}. Remove them first or add --include-vms.",
                blocking_vms.len(),
                context.name
            ));
        }
        if !mode.is_dry_run() {
            let name = context.name.clone();
            if include_vms {
                let removed_names: Vec<String> = self
                    .environments
                    .iter()
                    .filter(|environment| environment.context.as_deref() == Some(name.as_str()))
                    .map(|environment| environment.name.clone())
                    .collect();
                self.environments
                    .retain(|environment| environment.context.as_deref() != Some(name.as_str()));
                for connection in &mut self.connections {
                    if removed_names.contains(&connection.environment) {
                        connection.status = ConnectionStatus::Closed;
                    }
                }
            }
            context.provisioned = false;
            self.set_provisioned(&name, false);
            let operation = self.record_operation(
                "unprovision",
                &name,
                format!("Removed shared infrastructure for {name}."),
            );
            outcome = outcome.detail("operationId", operation);
        }
        Ok(outcome.detail("context", &context))
    }

    fn set_provisioned(&mut self, name: &str, provisioned: bool) {
        if let Some(context) = self
            .contexts
            .iter_mut()
            .find(|context| context.name == name)
        {
            context.provisioned = provisioned;
        }
    }

    // ----- Discovery -----

    pub fn environments(&self, scope: ListScope<'_>) -> Result<Vec<&Environment>> {
        match scope {
            ListScope::Subscription(subscription_id) => {
                self.context_by_subscription(subscription_id)?;
                Ok(self
                    .environments
                    .iter()
                    .filter(|environment| {
                        environment
                            .subscription_id()
                            .eq_ignore_ascii_case(subscription_id)
                    })
                    .collect())
            }
            ListScope::Context(name) => {
                let context = self.context(name)?;
                Ok(self
                    .environments
                    .iter()
                    .filter(|environment| in_scope(environment, context))
                    .collect())
            }
        }
    }

    /// Finds an environment by name (within the active context) or by full resource ID (anywhere).
    pub fn environment(&self, selector: &str) -> Result<&Environment> {
        Ok(&self.environments[self.locate(selector)?])
    }

    fn locate(&self, selector: &str) -> Result<usize> {
        if selector.starts_with('/') {
            return self
                .environments
                .iter()
                .position(|environment| environment.id.eq_ignore_ascii_case(selector))
                .ok_or_else(|| Error::EnvironmentNotFound(selector.to_owned()));
        }
        let matches: Vec<usize> = self
            .environments
            .iter()
            .enumerate()
            .filter(|(_, environment)| environment.name.eq_ignore_ascii_case(selector))
            .map(|(index, _)| index)
            .collect();
        match matches.as_slice() {
            [] => Err(Error::EnvironmentNotFound(selector.to_owned())),
            [index] => {
                let (environment, context) = (&self.environments[*index], self.active_context());
                if in_scope(environment, context) {
                    Ok(*index)
                } else {
                    Err(Error::OutsideContext {
                        name: environment.name.clone(),
                        context: context.name.clone(),
                    })
                }
            }
            _ => Err(Error::AmbiguousEnvironment(selector.to_owned())),
        }
    }

    pub fn recipes(&self) -> &[Recipe] {
        &self.recipes
    }

    pub fn recipe(&self, id: &str) -> Result<&Recipe> {
        self.recipes
            .iter()
            .find(|recipe| recipe.id == id)
            .ok_or_else(|| Error::RecipeNotFound(id.to_owned()))
    }

    pub fn create_options(&self, context: Option<&str>) -> Result<CreateOptions> {
        let context = self.context(context)?;
        Ok(CreateOptions {
            context: context.clone(),
            recipes: self
                .recipes
                .iter()
                .filter(|recipe| recipe.regions.contains(&context.region))
                .cloned()
                .collect(),
            defaults: CreateDefaults {
                region: context.region.clone(),
                expiration_days: 30,
            },
            policies: vec![
                "Maximum 2 active environments per user (design placeholder).".to_owned(),
                "Windows recipes are limited to westus3 (design placeholder).".to_owned(),
            ],
        })
    }

    pub fn notices(
        &self,
        target: NoticeTarget<'_>,
        scenario: NoticeScenario,
        now: Timestamp,
    ) -> Result<NoticeFeed> {
        match target {
            NoticeTarget::Context(name) => {
                Ok(build_feed(scenario, now, self.context(name)?, false))
            }
            NoticeTarget::Subscription(id) => Ok(build_feed(
                scenario,
                now,
                self.context_by_subscription(id)?,
                true,
            )),
            NoticeTarget::Environment(selector) => {
                let environment = self.environment(selector)?;
                let context = self.context_by_subscription(environment.subscription_id())?;
                let mut feed = build_feed(scenario, now, context, true);
                feed.retain_for_environment(environment);
                Ok(feed)
            }
        }
    }

    // ----- Lifecycle -----

    pub fn create(&mut self, request: &CreateRequest, mode: Mode) -> Result<Outcome> {
        let context = self.context(request.context.as_deref())?.clone();
        let recipe = self.recipe(&request.recipe)?.clone();
        if !context.provisioned {
            return Err(Error::NotProvisioned(context.name));
        }
        let region = request
            .region
            .clone()
            .unwrap_or_else(|| context.region.clone());
        if !recipe.regions.contains(&region) {
            return Err(Error::Invalid(format!(
                "Recipe \"{}\" is not available in {region}. Available regions: {}.",
                recipe.id,
                recipe.regions.join(", ")
            )));
        }
        let vm_size = request
            .vm_size
            .clone()
            .unwrap_or_else(|| recipe.default_size.clone());
        if !recipe.sizes.contains(&vm_size) {
            return Err(Error::Invalid(format!(
                "Size \"{vm_size}\" is not offered by recipe \"{}\". Choose one of: {}.",
                recipe.id,
                recipe.sizes.join(", ")
            )));
        }
        let (name, number) = match &request.name {
            Some(name) => {
                validate_name(name)?;
                (name.clone(), self.next_name)
            }
            None => self.generate_name(&recipe.id, &context),
        };
        if self.name_taken(&name, &context) {
            return Err(Error::Invalid(format!(
                "An environment named \"{name}\" already exists in {}.",
                context.name
            )));
        }

        let resolved = ResolvedCreate {
            name: name.clone(),
            recipe: recipe.id.clone(),
            context: context.name.clone(),
            region,
            vm_size,
        };
        let mut outcome = Outcome::new(mode, "create", &name)
            .consequences([
                format!(
                    "One {} VM ({}) in {}",
                    resolved.vm_size, recipe.display_name, resolved.region
                ),
                "NIC and OS disk".to_owned(),
                "Connection preparation".to_owned(),
            ])
            .detail("resolvedInputs", &resolved);
        if !mode.is_dry_run() {
            self.next_name = number + 1;
            let id = self.start_create(resolved, &context);
            outcome = outcome
                .detail("operationId", &id)
                .message(format!(
                    "Mock only: no Azure resource was changed. Track progress with `tux operations show {id}`."
                ));
        }
        Ok(outcome)
    }

    fn start_create(&mut self, request: ResolvedCreate, context: &Context) -> String {
        let id = self.next_operation_id("create");
        let deployment = format!("tuxlet-create-{}-{}", request.name, now().format("%Y%m%d"));
        let mut operation = Operation {
            id: id.clone(),
            command: "create".to_owned(),
            target: Some(request.name.clone()),
            status: OperationStatus::Running,
            started_at: now(),
            detail: "Simulated Azure deployment.".to_owned(),
            progress: Some(0),
            current_step: None,
            deployment_id: Some(fixtures::deployment_id(
                &context.subscription_id,
                &context.resource_group,
                &deployment,
            )),
            deployment_name: Some(deployment),
            steps: Vec::new(),
            request: Some(request),
        };
        operation.begin();
        self.operations.push(operation);
        id
    }

    fn generate_name(&self, recipe: &str, context: &Context) -> (String, u32) {
        (self.next_name..)
            .map(|number| (format!("tux-{recipe}-{number}"), number))
            .find(|(name, _)| !self.name_taken(name, context))
            .expect("an unbounded range always yields a free name")
    }

    fn name_taken(&self, name: &str, context: &Context) -> bool {
        self.environments.iter().any(|environment| {
            in_scope(environment, context) && environment.name.eq_ignore_ascii_case(name)
        }) || self.operations.iter().any(|operation| {
            operation.status == OperationStatus::Running
                && operation.request.as_ref().is_some_and(|request| {
                    request.context == context.name && request.name.eq_ignore_ascii_case(name)
                })
        })
    }

    pub fn start(&mut self, selector: &str, mode: Mode) -> Result<Outcome> {
        self.power(selector, PowerAction::Start, mode)
    }

    /// Stop means deallocate: compute billing ends and disks are kept.
    pub fn stop(&mut self, selector: &str, mode: Mode) -> Result<Outcome> {
        self.power(selector, PowerAction::Stop, mode)
    }

    pub fn restart(&mut self, selector: &str, mode: Mode) -> Result<Outcome> {
        self.power(selector, PowerAction::Restart, mode)
    }

    fn power(&mut self, selector: &str, action: PowerAction, mode: Mode) -> Result<Outcome> {
        let index = self.locate(selector)?;
        let (name, current) = (
            self.environments[index].name.clone(),
            self.environments[index].power_state,
        );
        let (command, requested, plan) = match action {
            PowerAction::Start => ("start", PowerState::Running, "VM allocated and started"),
            PowerAction::Stop => (
                "stop",
                PowerState::Deallocated,
                "VM deallocated (compute billing stops; disks are kept)",
            ),
            PowerAction::Restart if current == PowerState::Running => {
                ("restart", PowerState::Running, "VM restarted")
            }
            PowerAction::Restart => ("restart", PowerState::Running, "VM allocated and started"),
        };
        let outcome = Outcome::new(mode, command, &name)
            .detail("currentState", current)
            .detail("requestedState", requested);
        if action != PowerAction::Restart && current == requested {
            return Ok(outcome.message(format!("{name} is already {current}. Nothing to do.")));
        }

        let drops_connections =
            requested == PowerState::Deallocated || action == PowerAction::Restart;
        let open_connections = self.ready_connections(&name);
        let mut consequences = vec![plan.to_owned()];
        if drops_connections && open_connections > 0 {
            consequences.push(format!("Close {open_connections} open connection(s)"));
        }
        let mut outcome = outcome.consequences(consequences);
        if !mode.is_dry_run() {
            self.environments[index].power_state = requested;
            if drops_connections {
                self.close_connections_for(&name);
            }
            let id = self.record_operation(command, &name, format!("{plan}."));
            outcome = outcome.detail("operationId", id);
        }
        Ok(outcome)
    }

    pub fn delete(&mut self, selector: &str, confirmed: bool, mode: Mode) -> Result<Outcome> {
        let index = self.locate(selector)?;
        let name = self.environments[index].name.clone();
        if !mode.is_dry_run() && !confirmed {
            return Err(Error::ConfirmationRequired(format!("Deleting {name}")));
        }
        let open_connections = self.ready_connections(&name);
        let mut consequences = vec!["VM".to_owned(), "NIC".to_owned(), "OS disk".to_owned()];
        if open_connections > 0 {
            consequences.push(format!("Close {open_connections} open connection(s)"));
        }
        let mut outcome = Outcome::new(mode, "delete", &name)
            .consequences(consequences)
            .retained(["Data disks", "Shared network", "Bastion"])
            .detail("confirmed", confirmed);
        if !mode.is_dry_run() {
            self.close_connections_for(&name);
            let environment = self.environments.remove(index);
            let id = self.record_operation("delete", &name, format!("Deleted {}.", environment.id));
            outcome = outcome.detail("operationId", id);
        }
        Ok(outcome)
    }

    // ----- Connectivity -----

    pub fn connect(
        &mut self,
        selector: &str,
        options: ConnectOptions,
        mode: Mode,
    ) -> Result<Outcome> {
        self.open(
            selector,
            OpenSpec {
                kind: ConnectionKind::Ssh,
                command: "connect",
                prepare: options.prepare,
                editor: options.editor,
                remote_command: &[],
            },
            mode,
        )
    }

    pub fn ssh(
        &mut self,
        selector: &str,
        remote_command: &[String],
        mode: Mode,
    ) -> Result<Outcome> {
        self.open(
            selector,
            OpenSpec {
                kind: ConnectionKind::Ssh,
                command: "ssh",
                prepare: false,
                editor: None,
                remote_command,
            },
            mode,
        )
    }

    pub fn rdp(&mut self, selector: &str, mode: Mode) -> Result<Outcome> {
        self.open(
            selector,
            OpenSpec {
                kind: ConnectionKind::Rdp,
                command: "rdp",
                prepare: false,
                editor: None,
                remote_command: &[],
            },
            mode,
        )
    }

    pub fn yubikey(&mut self, selector: &str, mode: Mode) -> Result<Outcome> {
        self.open(
            selector,
            OpenSpec {
                kind: ConnectionKind::Yubikey,
                command: "yubikey",
                prepare: false,
                editor: None,
                remote_command: &[],
            },
            mode,
        )
    }

    fn open(&mut self, selector: &str, spec: OpenSpec<'_>, mode: Mode) -> Result<Outcome> {
        let environment = self.environments[self.locate(selector)?].clone();
        let preview = mode.is_dry_run() || spec.prepare;
        if !preview && environment.power_state != PowerState::Running {
            return Err(Error::NotRunning {
                name: environment.name,
                state: environment.power_state.to_string(),
            });
        }

        let existing = self
            .connections
            .iter()
            .find(|connection| {
                connection.environment == environment.name
                    && connection.kind == spec.kind
                    && connection.status == ConnectionStatus::Ready
            })
            .cloned();
        let port = existing
            .as_ref()
            .map_or(self.next_port, |connection| connection.local_port);
        let host = format!("tuxlet-{}", environment.name);
        let tunnel = match &existing {
            Some(connection) => format!("Reuse connection {} on localhost:{port}", connection.id),
            None => format!("Open a Bastion tunnel on localhost:{port}"),
        };
        let mut consequences = match spec.kind {
            ConnectionKind::Ssh => vec![format!("Write SSH host entry {host}"), tunnel],
            ConnectionKind::Rdp => vec![tunnel],
            ConnectionKind::Yubikey => vec![
                "Detect the local YubiKey (simulated)".to_owned(),
                format!("Forward it to {} over a shared tunnel", environment.name),
                tunnel,
            ],
        };
        if let Some(editor) = spec.editor {
            consequences.push(format!("Launch VS Code ({editor}) Remote-SSH on {host}"));
        }
        match spec.kind {
            ConnectionKind::Ssh if spec.command == "ssh" => {
                consequences.push("Start an interactive SSH session".to_owned())
            }
            ConnectionKind::Rdp => consequences.push(format!(
                "Start a Remote Desktop session to localhost:{port}"
            )),
            _ => {}
        }

        let mut outcome = Outcome::new(mode, spec.command, &environment.name)
            .consequences(consequences)
            .detail("environment", &environment.name)
            .detail("kind", spec.kind)
            .detail("prepare", spec.prepare)
            .detail(
                "editor",
                spec.editor
                    .map_or_else(|| "terminal".to_owned(), |editor| editor.to_string()),
            )
            .detail("sshHost", &host)
            .detail("localPort", port)
            .detail("mock", true);
        match spec.kind {
            ConnectionKind::Ssh => {
                let remote = if spec.remote_command.is_empty() {
                    String::new()
                } else {
                    format!(" {}", spec.remote_command.join(" "))
                };
                outcome = outcome.detail("commandLine", format!("ssh {host}{remote}"));
            }
            ConnectionKind::Rdp => outcome = outcome.detail("address", format!("localhost:{port}")),
            ConnectionKind::Yubikey => {
                outcome = outcome.detail("device", "YubiKey 5C NFC (simulated)")
            }
        }
        if preview && environment.power_state != PowerState::Running {
            outcome = outcome.detail(
                "warnings",
                [format!(
                    "{} is deallocated. Run `tux start {}` before connecting.",
                    environment.name, environment.name
                )],
            );
        }
        if spec.prepare {
            return Ok(outcome
                .detail(
                    "nextAction",
                    "Prepared only: no tunnel, editor, or session was started.",
                )
                .message(if mode.is_dry_run() {
                    "Dry run: no state or external resource was changed."
                } else {
                    "Prepared only. No tunnel, editor, or session was started."
                }));
        }
        if !mode.is_dry_run() {
            let connection = match existing {
                Some(connection) => connection,
                None => {
                    let connection =
                        self.open_connection(&environment.name, spec.kind, spec.editor);
                    self.record_operation(
                        spec.command,
                        &environment.name,
                        format!("Opened {} connection {}.", spec.kind, connection.id),
                    );
                    connection
                }
            };
            outcome = outcome.detail("connectionId", &connection.id).detail(
                "nextAction",
                "Simulated: no tunnel, editor, or session was started.",
            );
        }
        Ok(outcome)
    }

    fn open_connection(
        &mut self,
        environment: &str,
        kind: ConnectionKind,
        editor: Option<Editor>,
    ) -> Connection {
        let port = self.next_port;
        self.next_port += 1;
        let connection = Connection {
            id: format!("conn-{port}"),
            environment: environment.to_owned(),
            kind,
            local_port: port,
            editor: editor.map(|editor| editor.to_string()),
            status: ConnectionStatus::Ready,
            created_at: now(),
        };
        self.connections.push(connection.clone());
        connection
    }

    fn ready_connections(&self, environment: &str) -> usize {
        self.connections
            .iter()
            .filter(|connection| {
                connection.environment == environment
                    && connection.status == ConnectionStatus::Ready
            })
            .count()
    }

    fn close_connections_for(&mut self, environment: &str) {
        for connection in self
            .connections
            .iter_mut()
            .filter(|connection| connection.environment == environment)
        {
            connection.status = ConnectionStatus::Closed;
        }
    }

    pub fn connections(&self) -> &[Connection] {
        &self.connections
    }

    pub fn connection(&self, id: &str) -> Result<&Connection> {
        self.connections
            .iter()
            .find(|connection| connection.id == id)
            .ok_or_else(|| Error::ConnectionNotFound(id.to_owned()))
    }

    pub fn close_connection(&mut self, id: &str, mode: Mode) -> Result<Outcome> {
        let index = self
            .connections
            .iter()
            .position(|connection| connection.id == id)
            .ok_or_else(|| Error::ConnectionNotFound(id.to_owned()))?;
        let connection = self.connections[index].clone();
        if connection.status == ConnectionStatus::Closed {
            return Ok(Outcome::new(mode, "connections close", id)
                .message(format!("{id} is already closed. Nothing to do."))
                .detail("connection", &connection));
        }
        if !mode.is_dry_run() {
            self.connections[index].status = ConnectionStatus::Closed;
        }
        let updated = if mode.is_dry_run() {
            connection.clone()
        } else {
            self.connections[index].clone()
        };
        Ok(Outcome::new(mode, "connections close", id)
            .consequences([format!(
                "Close the {} connection to {} (localhost:{})",
                connection.kind, connection.environment, connection.local_port
            )])
            .detail("connection", &updated))
    }

    // ----- Recovery and progress -----

    pub fn operations(&self) -> &[Operation] {
        &self.operations
    }

    pub fn operation(&self, id: &str) -> Result<&Operation> {
        self.operations
            .iter()
            .find(|operation| operation.id == id)
            .ok_or_else(|| Error::OperationNotFound(id.to_owned()))
    }

    pub fn resume_operation(&mut self, id: &str, mode: Mode) -> Result<Outcome> {
        let index = self
            .operations
            .iter()
            .position(|operation| operation.id == id)
            .ok_or_else(|| Error::OperationNotFound(id.to_owned()))?;
        let operation = &self.operations[index];
        if operation.status != OperationStatus::Interrupted {
            return Err(Error::NotResumable {
                id: id.to_owned(),
                status: operation.status.to_string(),
            });
        }
        let mut consequences = vec![format!(
            "Reconcile deployment {} against Azure",
            operation.deployment_name.as_deref().unwrap_or("(unknown)")
        )];
        if let Some(step) = operation
            .steps
            .iter()
            .find(|step| step.status == crate::model::StepStatus::Failed)
        {
            consequences.push(format!(
                "Retry failed step: {} ({})",
                step.label, step.detail
            ));
        }
        let target = operation.target.clone().unwrap_or_default();
        let outcome = Outcome::new(mode, "operations resume", id)
            .consequences(consequences)
            .detail("target", target);
        if !mode.is_dry_run() {
            self.operations[index].begin();
        }
        Ok(outcome.detail("operationId", id))
    }

    /// True while any simulated operation is still progressing.
    pub fn has_running_operations(&self) -> bool {
        self.operations
            .iter()
            .any(|operation| operation.status == OperationStatus::Running)
    }

    /// Advances simulated operations one step. Returns true when anything changed.
    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        let mut completed = Vec::new();
        for operation in &mut self.operations {
            if operation.advance(PROGRESS_PER_TICK) {
                changed = true;
                if operation.status == OperationStatus::Succeeded
                    && let Some(request) = operation.request.clone()
                {
                    completed.push(request);
                }
            }
        }
        for request in completed {
            self.materialize(&request);
        }
        changed
    }

    fn materialize(&mut self, request: &ResolvedCreate) {
        let Some(context) = self
            .contexts
            .iter()
            .find(|context| context.name == request.context)
            .cloned()
        else {
            return;
        };
        let created_at = now();
        if self.name_in_scope(&request.name, &context) {
            return;
        }
        self.environments.push(Environment {
            id: fixtures::vm_id(
                &context.subscription_id,
                &context.resource_group,
                &request.name,
            ),
            name: request.name.clone(),
            context: Some(context.name.clone()),
            resource_group: context.resource_group.clone(),
            region: request.region.clone(),
            recipe: Some(request.recipe.clone()),
            vm_size: request.vm_size.clone(),
            power_state: PowerState::Running,
            created_at,
            expires_at: Some(created_at + Duration::days(30)),
            owner: DEMO_USER.to_owned(),
        });
    }

    fn name_in_scope(&self, name: &str, context: &Context) -> bool {
        self.environments.iter().any(|environment| {
            in_scope(environment, context) && environment.name.eq_ignore_ascii_case(name)
        })
    }

    fn next_operation_id(&mut self, command: &str) -> String {
        let id = format!("op-{}-{}", command.replace(' ', "-"), self.next_operation);
        self.next_operation += 1;
        id
    }

    /// Adds a completed operation to the history so `operations list` reflects what happened.
    fn record_operation(&mut self, command: &str, target: &str, detail: String) -> String {
        let id = self.next_operation_id(command);
        self.operations.push(Operation {
            id: id.clone(),
            command: command.to_owned(),
            target: Some(target.to_owned()),
            status: OperationStatus::Succeeded,
            started_at: now(),
            detail,
            progress: None,
            current_step: None,
            deployment_name: None,
            deployment_id: None,
            steps: Vec::new(),
            request: None,
        });
        id
    }
}

fn in_scope(environment: &Environment, context: &Context) -> bool {
    environment.context.as_deref() == Some(context.name.as_str())
        && environment.resource_group == context.resource_group
        && environment
            .subscription_id()
            .eq_ignore_ascii_case(&context.subscription_id)
}

fn validate_name(name: &str) -> Result<()> {
    let valid = (3..=40).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && !name.ends_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if valid {
        Ok(())
    } else {
        Err(Error::Invalid(
            "Environment names must be 3-40 characters of lowercase letters, digits, or hyphens, \
             starting with a letter."
                .into(),
        ))
    }
}

fn looks_like_guid(value: &str) -> bool {
    value.len() == 36
        && value.char_indices().all(|(index, c)| match index {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}
