//! Maps parsed commands onto the service and decides how to present the result.

use std::io::Write;

use anyhow::{Result, bail};
use clap::CommandFactory;
use serde::Serialize;
use serde_json::Value;
use tuxlet_core::{
    ConfigureRequest, ConnectOptions, CreateRequest, ListScope, MockService, Mode, NoticeScenario,
    NoticeTarget, Outcome, OutcomeStatus, now,
};

use crate::banner;
use crate::cli::{
    AuthCommand, CatalogCommand, Cli, Command, ConnectionsCommand, ContextCommand, NoticesCommand,
    OperationsCommand, OptionsCommand,
};
use crate::interact;
use crate::render::{self, Reply, View};
use crate::terminal::Terminal;

pub fn run(cli: &Cli, term: &mut Terminal) -> Result<()> {
    let Some(command) = &cli.command else {
        writeln!(term.out, "{}", Cli::command().render_help().ansi())?;
        return Ok(());
    };
    match command {
        Command::Completions { shell } => {
            clap_complete::generate(*shell, &mut Cli::command(), "tux", &mut term.out);
            return Ok(());
        }
        Command::Tui => return run_tui(term, cli.global.scenario),
        _ => {}
    }

    let scenario = cli.global.scenario;
    let mut service = MockService::new();
    let banner = if term.shows_banners() {
        banner::feed_for(&service, command, scenario)
    } else {
        None
    };
    let reply = dispatch(&mut service, command, term, scenario)?;

    if let Some(feed) = &banner {
        banner::write(&mut term.err, feed)?;
    }
    if term.can_animate()
        && let Some(id) = operation_to_follow(command, &reply)
    {
        interact::follow_operation(&mut service, &id)?;
    }
    let width = term.width();
    render::write_reply(&mut term.out, term.format, &reply, width)?;
    Ok(())
}

fn run_tui(term: &Terminal, scenario: NoticeScenario) -> Result<()> {
    if !term.has_tty() {
        bail!("`tux tui` needs an interactive terminal; run it directly in a terminal window.");
    }
    tux_tui::run(MockService::new(), scenario)
}

/// Create and resume start background deployments, which are worth watching.
fn operation_to_follow(command: &Command, reply: &Reply) -> Option<String> {
    let started = matches!(
        command,
        Command::Create(_) | Command::Operations(OperationsCommand::Resume { .. })
    );
    let executed = reply.value.get("status").and_then(Value::as_str) == Some("simulated");
    if !(started && executed) {
        return None;
    }
    reply
        .value
        .get("operationId")
        .and_then(Value::as_str)
        .map(str::to_owned)
}

fn reply(view: View, value: &(impl Serialize + ?Sized)) -> Result<Reply> {
    Ok(Reply {
        value: serde_json::to_value(value)?,
        view,
    })
}

fn outcome(outcome: &Outcome) -> Result<Reply> {
    reply(View::Outcome, outcome)
}

fn dispatch(
    service: &mut MockService,
    command: &Command,
    term: &mut Terminal,
    scenario: NoticeScenario,
) -> Result<Reply> {
    match command {
        Command::Version => reply(View::Details, &service.version()),
        Command::Doctor => reply(View::Doctor, &service.doctor()),
        Command::Auth(AuthCommand::Status) => reply(View::Details, &service.auth_status()),
        Command::Auth(AuthCommand::Login(preview)) => outcome(&service.auth_login(preview.mode())),
        Command::Configure(args) => outcome(&service.configure(
            &ConfigureRequest {
                name: args.context.clone(),
                subscription_id: args.subscription.clone(),
                subscription_name: args.subscription_name.clone(),
                resource_group: args.resource_group.clone(),
                region: args.region.clone(),
            },
            args.preview.mode(),
        )?),
        Command::Context(ContextCommand::List) => {
            reply(View::Table(render::CONTEXTS), service.contexts())
        }
        Command::Context(ContextCommand::Use { name, preview }) => {
            outcome(&service.use_context(name, preview.mode())?)
        }

        Command::Provision(args) => {
            outcome(&service.provision(args.context.as_deref(), args.preview.mode())?)
        }
        Command::OnboardUser(args) => outcome(&service.onboard_user(
            &args.alias,
            args.context.as_deref(),
            args.preview.mode(),
        )?),
        Command::Unprovision(args) => {
            let context = args.context.as_str();
            let direct = args.preview.dry_run || args.yes || !term.can_prompt();
            if direct {
                return outcome(&service.unprovision(
                    context,
                    args.include_vms,
                    args.yes,
                    args.preview.mode(),
                )?);
            }
            let plan = service.unprovision(context, args.include_vms, false, Mode::DryRun)?;
            let blocked =
                plan.details.get("canUnprovision").and_then(Value::as_bool) == Some(false);
            if blocked {
                // Surfaces the "dependent VMs" error instead of asking about something that cannot happen.
                return outcome(&service.unprovision(
                    context,
                    args.include_vms,
                    true,
                    Mode::Execute,
                )?);
            }
            confirm_then(term, &format!("Unprovision {context}?"), &plan)?;
            outcome(&service.unprovision(context, args.include_vms, true, Mode::Execute)?)
        }

        Command::List(args) => {
            let (scope, columns) = match &args.subscription {
                Some(id) => (ListScope::Subscription(id), render::INVENTORY),
                None => (
                    ListScope::Context(args.context.as_deref()),
                    render::ENVIRONMENTS,
                ),
            };
            reply(View::Table(columns), &service.environments(scope)?)
        }
        Command::Show(args) => reply(View::Details, service.environment(&args.environment)?),
        Command::Catalog(CatalogCommand::List) => {
            reply(View::Table(render::RECIPES), service.recipes())
        }
        Command::Catalog(CatalogCommand::Show { recipe }) => {
            reply(View::Details, service.recipe(recipe)?)
        }
        Command::Options(OptionsCommand::Create { context }) => {
            reply(View::Details, &service.create_options(context.as_deref())?)
        }

        Command::Create(args) => outcome(&service.create(
            &CreateRequest {
                name: args.name.clone(),
                recipe: args.recipe.clone(),
                context: args.context.clone(),
                region: args.region.clone(),
                vm_size: args.size.clone(),
            },
            args.preview.mode(),
        )?),
        Command::Start(args) => {
            outcome(&service.start(&args.target.environment, args.preview.mode())?)
        }
        Command::Stop(args) => {
            outcome(&service.stop(&args.target.environment, args.preview.mode())?)
        }
        Command::Restart(args) => {
            outcome(&service.restart(&args.target.environment, args.preview.mode())?)
        }
        Command::Delete(args) => {
            let selector = args.target.environment.as_str();
            if args.preview.dry_run || args.yes || !term.can_prompt() {
                return outcome(&service.delete(selector, args.yes, args.preview.mode())?);
            }
            let plan = service.delete(selector, false, Mode::DryRun)?;
            confirm_then(term, &format!("Delete {}?", plan.target), &plan)?;
            outcome(&service.delete(selector, true, Mode::Execute)?)
        }

        Command::Connect(args) => {
            let options = ConnectOptions {
                prepare: args.prepare,
                editor: args.editor.map(Into::into),
            };
            outcome(&service.connect(&args.target.environment, options, args.preview.mode())?)
        }
        Command::Ssh(args) => {
            outcome(&service.ssh(&args.target.environment, &args.command, args.preview.mode())?)
        }
        Command::Rdp(args) => outcome(&service.rdp(&args.target.environment, args.preview.mode())?),
        Command::Yubikey(args) => {
            outcome(&service.yubikey(&args.target.environment, args.preview.mode())?)
        }
        Command::Connections(ConnectionsCommand::List) => {
            reply(View::Table(render::CONNECTIONS), service.connections())
        }
        Command::Connections(ConnectionsCommand::Show { id }) => {
            reply(View::Details, service.connection(id)?)
        }
        Command::Connections(ConnectionsCommand::Close { id, preview }) => {
            outcome(&service.close_connection(id, preview.mode())?)
        }

        Command::Operations(OperationsCommand::List) => {
            reply(View::Table(render::OPERATIONS), service.operations())
        }
        Command::Operations(OperationsCommand::Show { id }) => {
            reply(View::Details, service.operation(id)?)
        }
        Command::Operations(OperationsCommand::Resume { id, preview }) => {
            outcome(&service.resume_operation(id, preview.mode())?)
        }
        Command::Notices(NoticesCommand::List(args)) => {
            let target = match (&args.id, &args.subscription) {
                (Some(id), _) => NoticeTarget::Environment(id),
                (None, Some(subscription)) => NoticeTarget::Subscription(subscription),
                (None, None) => NoticeTarget::Context(args.context.as_deref()),
            };
            reply(View::Notices, &service.notices(target, scenario, now())?)
        }

        Command::Tui | Command::Completions { .. } => unreachable!("handled before dispatch"),
    }
}

/// Shows the plan on stderr and asks before applying it.
fn confirm_then(term: &mut Terminal, question: &str, plan: &Outcome) -> Result<()> {
    debug_assert_eq!(plan.status, OutcomeStatus::DryRun);
    let width = term.width();
    let preview = Reply {
        value: serde_json::to_value(plan)?,
        view: View::Outcome,
    };
    render::write_reply(
        &mut term.err,
        crate::cli::OutputFormat::Table,
        &preview,
        width,
    )?;
    writeln!(term.err)?;
    if !interact::confirm(term, question)? {
        bail!("Cancelled. Nothing was changed.");
    }
    Ok(())
}
