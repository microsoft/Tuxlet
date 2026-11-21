use std::{
    fs::File,
    io::Write,
    process::{Command as Process, Stdio},
    time::Duration,
};

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use tuxlet_core::{
    azure::{Azure, AzureCli, ContextRecord, Runtime},
    bootstrap,
    config::{self, Config},
    enterprise, policy, sessions,
    store::Store,
    string, templates,
};

use crate::{
    cli::*,
    interact::Steps,
    render::{self, Reply, View},
    terminal::Terminal,
};

type Live = Runtime<AzureCli>;

/// Long enough for another preparation (Run Command plus tunnel start) to finish.
const CONNECT_WAIT: Duration = Duration::from_secs(5 * 60);

/// Slow Azure work locks only its own resource, so commands for other resources keep running.
fn exclusive(runtime: &Live, key: &str, what: &str) -> Result<File> {
    runtime
        .store
        .lock_resource(key, Duration::ZERO)?
        .with_context(|| {
            format!(
                "Another Tuxlet command is already changing {what}; wait for it to finish. `tux operations list` shows work in flight."
            )
        })
}

fn vm_label(vm: &Value) -> String {
    format!("VM {}", vm["name"].as_str().unwrap_or("(unnamed)"))
}

/// Connection preparation takes a minute or more; show each stage so it never looks stuck.
/// A second caller for the same VM waits, then reuses the connection the first one opened.
fn prepare(
    runtime: &Live,
    term: &Terminal,
    vm: &Value,
    kind: &str,
    bus_id: Option<&str>,
) -> Result<sessions::Session> {
    let mut steps = Steps::new(term);
    let key = format!("connect:{}", string(vm, "id")?);
    let _preparing = match runtime.store.lock_resource(&key, Duration::ZERO)? {
        Some(lock) => lock,
        None => {
            steps.step("Waiting for another Tuxlet command preparing a connection to this VM");
            runtime
                .store
                .lock_resource(&key, CONNECT_WAIT)?
                .context("Another Tuxlet command is still preparing a connection to this VM; retry when it finishes.")?
        }
    };
    let session = runtime.prepare(vm, kind, bus_id, &mut |stage| steps.step(stage))?;
    steps.done();
    Ok(session)
}

pub fn run(cli: &Cli, command: &Command, term: &mut Terminal) -> Result<()> {
    if matches!(command, Command::Version) {
        return print(
            term,
            View::Details,
            json!({
                "cli":env!("CARGO_PKG_VERSION"),"core":env!("CARGO_PKG_VERSION"),"protocol":"2","mode":"azure",
                "capabilities":{"ssh":true,"rdp":true,"yubikeyHosts":["windows"],"aiDoctor":false,"progressEvents":true,
                    "standalone":true,"administration":"optional vm-limits+apt-maintenance; Azure RBAC authorizes resource operations","enterprise":"optional"}
            }),
        );
    }
    let root = config::data_root()?;
    let path = cli
        .global
        .config
        .clone()
        .unwrap_or_else(|| root.join("config.json"));
    let config = Config::load(&path)?;
    let runtime = Live {
        az: AzureCli {
            subscription: config.subscription_id.clone(),
        },
        config,
        store: Store::new(root),
    };
    if term.format.is_human()
        && !matches!(command, Command::Notices(_))
        && runtime.config.enterprise.notices_url.is_some()
    {
        let cached = (|| -> Result<Value> {
            let context = runtime.contexts()?.into_iter().find(|c| c.active);
            enterprise::cached_notices(
                &runtime.config.enterprise,
                &runtime.store,
                &runtime.config.subscription_id,
                context.as_ref().map(|c| c.name.as_str()),
                &runtime.config.region,
            )
        })();
        match cached {
            Ok(feed) => {
                if feed["state"] == "unavailable" {
                    eprintln!(
                        "notice status unavailable: run `tux notices list` to refresh the optional provider."
                    );
                }
                for notice in feed["notices"].as_array().into_iter().flatten().take(3) {
                    eprintln!(
                        "cached notice [{}]: {} - {}",
                        notice["severity"].as_str().unwrap_or("info"),
                        notice["title"].as_str().unwrap_or(""),
                        notice["message"].as_str().unwrap_or("")
                    );
                }
            }
            Err(error) => eprintln!("warning: cached notices unavailable: {error:#}"),
        }
    }
    let result = dispatch(&runtime, cli, command, term);
    if let Err(error) = enterprise::telemetry(
        &runtime.config.enterprise,
        command_name(command),
        result.is_ok(),
    ) {
        eprintln!("warning: telemetry provider degraded: {error:#}");
    }
    result
}

fn print(term: &mut Terminal, view: View, value: Value) -> Result<()> {
    let width = term.width();
    render::write_reply(&mut term.out, term.format, &Reply { value, view }, width)?;
    Ok(())
}

fn outcome(command: &str, dry: bool, message: &str, consequences: Value) -> Value {
    json!({"command":command,"status":if dry {"dry-run"} else {"succeeded"},"message":message,"consequences":consequences})
}

fn dispatch(runtime: &Live, cli: &Cli, command: &Command, term: &mut Terminal) -> Result<()> {
    if runtime.config.standalone
        && matches!(
            command,
            Command::Bootstrap(_) | Command::Limits(_) | Command::Maintenance(_)
        )
    {
        bail!(
            "This command is unavailable in standalone mode: the administration API, VM limits, and scheduled apt maintenance are disabled. Set standalone=false in the runtime configuration before configuring administration."
        );
    }
    let (view, value) = match command {
        Command::Bootstrap(args) => {
            let plan = bootstrap::plan(runtime, &args.api_client_id, &args.source)?;
            if args.preview.dry_run {
                (View::Outcome, plan)
            } else {
                confirm(
                    term,
                    args.yes,
                    "Create bootstrap resources and upload the service source to ACR?",
                    &plan,
                )?;
                let _lock = exclusive(runtime, "bootstrap", "the bootstrap deployment")?;
                let result = runtime.tracked(
                    "bootstrap",
                    Some(
                        &runtime
                            .config
                            .group_id(&runtime.config.bootstrap_resource_group),
                    ),
                    plan.clone(),
                    || bootstrap::execute(runtime, &args.api_client_id, &args.source),
                )?;
                let path = cli
                    .global
                    .config
                    .clone()
                    .unwrap_or_else(|| runtime.store.root.join("config.json"));
                let mut config = runtime.config.clone();
                config.admin = Some(config::Admin {
                    url: string(&result, "adminUrl")?.into(),
                    audience: format!("api://{}", args.api_client_id),
                    principal_id: Some(string(&result, "apiPrincipalId")?.into()),
                });
                tuxlet_core::store::atomic_write(&path, &serde_json::to_vec_pretty(&config)?)
                    .context("Bootstrap deployed but saving admin config failed; use the deployment outputs to configure admin.url, admin.audience, and admin.principalId")?;
                (View::Outcome, result)
            }
        }
        Command::Auth(AuthCommand::Login(preview)) => {
            if preview.dry_run {
                (
                    View::Outcome,
                    outcome(
                        "auth login",
                        true,
                        "Sign in to the configured tenant.",
                        json!([]),
                    ),
                )
            } else {
                if cli.global.non_interactive {
                    bail!("auth login needs user interaction; remove --non-interactive.");
                }
                let status = tuxlet_core::azure::command()
                    .args([
                        "login",
                        "--tenant",
                        &runtime.config.tenant_id,
                        "--output",
                        "none",
                    ])
                    .stdout(Stdio::from(std::io::stderr()))
                    .status()
                    .context("Start Azure CLI login")?;
                if !status.success() {
                    bail!("Azure CLI login failed.");
                }
                (View::Details, runtime.identity()?)
            }
        }
        Command::Auth(AuthCommand::Status) => (View::Details, runtime.identity()?),
        Command::Doctor => {
            let mut checks = Vec::new();
            for (name, program, args) in [
                (
                    "Azure CLI",
                    if cfg!(windows) { "az.cmd" } else { "az" },
                    vec!["version"],
                ),
                ("OpenSSH", "ssh", vec!["-V"]),
            ] {
                let result = Process::new(program)
                    .args(args)
                    .stdin(Stdio::null())
                    .output();
                let (ok, detail) = match result {
                    Ok(output) => (
                        output.status.success(),
                        format!("Exit status: {}", output.status),
                    ),
                    Err(error) => (false, error.to_string()),
                };
                checks
                    .push(json!({"name":name,"status":if ok {"ok"} else {"fail"},"detail":detail}));
            }
            match runtime.identity() {
                Ok(user) => checks.push(
                    json!({"name":"Azure identity","status":"ok","detail":string(&user,"id")?}),
                ),
                Err(error) => checks.push(
                    json!({"name":"Azure identity","status":"fail","detail":format!("{error:#}")}),
                ),
            }
            checks.push(json!({"name":"Administration API","status":if runtime.config.standalone || runtime.config.admin.is_some() {"ok"} else {"warn"},
                "detail":if runtime.config.standalone {
                    "Disabled explicitly in standalone mode. VM limits and scheduled apt maintenance are unavailable; Azure RBAC still authorizes every resource operation."
                } else {
                    "Configuration only. The API admits VM creates against administrator limits and runs scheduled apt maintenance; Azure RBAC authorizes every resource operation."
                }}));
            checks.push(json!({"name":"Connection capabilities","status":"warn",
                "detail":"Bastion and guest readiness are checked during connection. YubiKey passthrough requires Windows, usbipd-win, guest USB/IP tools and hardware; not inferred from compilation."}));
            let failed = checks.iter().any(|c| c["status"] == "fail");
            let report = json!({"overall":if failed {"fail"} else {"warn"},"checks":checks});
            print(term, View::Doctor, report)?;
            if failed {
                bail!("Prerequisite checks failed.");
            }
            return Ok(());
        }
        Command::Configure(args) => {
            tuxlet_core::name(&args.context)?;
            if args
                .subscription
                .as_deref()
                .is_some_and(|s| !s.eq_ignore_ascii_case(&runtime.config.subscription_id))
                || args
                    .region
                    .as_deref()
                    .is_some_and(|s| s != runtime.config.region)
            {
                bail!("This PoC context must use the configured central subscription and region.");
            }
            let group = args
                .resource_group
                .as_deref()
                .context("--resource-group is required in Azure mode")?;
            tuxlet_core::name(group)?;
            let user = runtime.identity()?;
            let actual = runtime.az.json(&["group", "show", "--name", group])?;
            if actual["tags"]["TuxletOwner"] != user["id"]
                || actual["tags"]["TuxletDeployment"] != runtime.config.shared_resource_group
                || actual["tags"]["TuxletContext"] != args.context
            {
                bail!(
                    "Context must point to your onboarded resource group with matching deployment/context metadata."
                );
            }
            if !args.preview.dry_run {
                let _lock = runtime.store.lock()?;
                let mut contexts = runtime.contexts()?;
                contexts.retain(|c| c.name != args.context);
                for context in &mut contexts {
                    context.active = false;
                }
                contexts.push(ContextRecord {
                    name: args.context.clone(),
                    subscription_id: runtime.config.subscription_id.clone(),
                    subscription_name: args
                        .subscription_name
                        .clone()
                        .unwrap_or_else(|| "Central subscription".into()),
                    resource_group: group.into(),
                    region: runtime.config.region.clone(),
                    active: true,
                    provisioned: true,
                });
                runtime.store.write("contexts.json", &contexts)?;
            }
            (
                View::Outcome,
                outcome(
                    "configure",
                    args.preview.dry_run,
                    "Context validated against your onboarded resource group.",
                    json!([group]),
                ),
            )
        }
        Command::Context(ContextCommand::List) => {
            (View::Table(render::CONTEXTS), json!(runtime.contexts()?))
        }
        Command::Context(ContextCommand::Use { name, preview }) => {
            let selected = runtime.context(Some(name))?;
            if !preview.dry_run {
                let _lock = runtime.store.lock()?;
                let mut contexts = runtime.contexts()?;
                for context in &mut contexts {
                    context.active = context.name == selected.name;
                }
                runtime.store.write("contexts.json", &contexts)?;
            }
            (
                View::Outcome,
                outcome(
                    "context use",
                    preview.dry_run,
                    "Select context.",
                    json!([name]),
                ),
            )
        }
        Command::Catalog(CatalogCommand::List) => (
            View::Table(render::RECIPES),
            json!(config::catalog(cli.global.catalog.as_deref())?),
        ),
        Command::Catalog(CatalogCommand::Show { recipe }) => (
            View::Details,
            json!(
                config::catalog(cli.global.catalog.as_deref())?
                    .into_iter()
                    .find(|r| r.id == *recipe)
                    .context("Recipe not found")?
            ),
        ),
        Command::Options(OptionsCommand::Admin) => (
            View::Details,
            json!({"admin":runtime.administrator()?,"standalone":runtime.config.standalone,
                "message":"Hint only: Azure RBAC authorizes each administrative operation when it runs."}),
        ),
        Command::Options(OptionsCommand::Yubikeys) => (
            View::Details,
            json!({"busIds":sessions::windows_yubikey_buses(None)?}),
        ),
        Command::Options(OptionsCommand::Create { context }) => {
            let context = runtime.context(context.as_deref())?;
            (
                View::Details,
                json!({"context":context,"recipes":config::catalog(cli.global.catalog.as_deref())?,
                "standalone":runtime.config.standalone,
                "defaults":{"region":runtime.config.region},"policies":["Azure validates SKU availability and quota at execution.","Only the public Ubuntu 24.04 image is supported.",
                    if runtime.config.standalone {
                        "Standalone mode: VM limits and scheduled apt maintenance are disabled."
                    } else {
                        "VM creation requires administration API admission, including when no VM limit is set."
                    }]}),
            )
        }
        Command::Provision(args) => {
            runtime.identity()?;
            let context = args.context.as_deref().unwrap_or("poc");
            tuxlet_core::name(context)?;
            let mut template = templates::network(&runtime.config);
            for resource in template["resources"].as_array_mut().unwrap() {
                resource["tags"]["TuxletContext"] = json!(context);
            }
            if args.preview.dry_run {
                (
                    View::Details,
                    json!({"status":"dry-run","command":"provision","resourceGroup":runtime.config.shared_resource_group,"template":template}),
                )
            } else {
                let group = &runtime.config.shared_resource_group;
                let _lock = exclusive(
                    runtime,
                    &format!("group:{group}"),
                    &format!("resource group {group}"),
                )?;
                (
                    View::Outcome,
                    runtime.deploy(
                        "provision",
                        &runtime.config.shared_resource_group,
                        &template,
                    )?,
                )
            }
        }
        Command::OnboardUser(args) => (View::Outcome, onboard(runtime, args)?),
        Command::List(args) => {
            let (group, columns) = if let Some(sub) = &args.subscription {
                if !sub.eq_ignore_ascii_case(&runtime.config.subscription_id) {
                    bail!("Subscription is outside this deployment.");
                }
                (None, render::INVENTORY)
            } else {
                (
                    Some(runtime.context(args.context.as_deref())?.resource_group),
                    render::ENVIRONMENTS,
                )
            };
            (View::Table(columns), json!(runtime.list(group.as_deref())?))
        }
        Command::Show(args) => (
            View::Details,
            runtime.environment(&runtime.vm(&args.environment, None)?)?,
        ),
        Command::Create(args) => (View::Outcome, create(runtime, cli, args, term)?),
        Command::Start(args) | Command::Stop(args) | Command::Restart(args) => {
            let vm = runtime.vm(&args.target.environment, None)?;
            let verb = match command {
                Command::Start(_) => "start",
                Command::Stop(_) => "deallocate",
                _ => "restart",
            };
            let id = string(&vm, "id")?;
            let result = outcome(
                command_name(command),
                args.preview.dry_run,
                if args.preview.dry_run {
                    "Preview only; no VM state changed."
                } else {
                    "Azure CLI confirmed the VM operation completed."
                },
                json!([id]),
            );
            if args.preview.dry_run {
                (View::Outcome, result)
            } else {
                let _lock = exclusive(runtime, &format!("vm:{id}"), &vm_label(&vm))?;
                let mut steps = Steps::new(term);
                steps.step(&format!(
                    "Waiting for Azure to {} {} (often 1-3 minutes)",
                    if verb == "deallocate" {
                        "stop (deallocate)"
                    } else {
                        verb
                    },
                    vm_label(&vm)
                ));
                let value = runtime.tracked(
                    command_name(command),
                    Some(id),
                    json!({"action":verb}),
                    || {
                        runtime.az.json(&["vm", verb, "--ids", id])?;
                        Ok(result)
                    },
                )?;
                steps.done();
                (View::Outcome, value)
            }
        }
        Command::Delete(args) => {
            let vm = runtime.vm(&args.target.environment, None)?;
            let id = string(&vm, "id")?;
            let consequences = json!([
                format!("Delete VM {id}"),
                format!(
                    "OS disk deleteOption: {}",
                    vm["storageProfile"]["osDisk"]["deleteOption"]
                ),
                format!(
                    "NIC policies: {}",
                    vm["networkProfile"]["networkInterfaces"]
                ),
                format!(
                    "Data disk policies (retain unless Azure marks Delete): {}",
                    vm["storageProfile"]["dataDisks"]
                )
            ]);
            if !args.preview.dry_run {
                confirm(
                    term,
                    args.yes,
                    "Delete this exact VM and resources marked Delete by Azure?",
                    &consequences,
                )?;
                let _lock = exclusive(runtime, &format!("vm:{id}"), &vm_label(&vm))?;
                let mut steps = Steps::new(term);
                steps.step(&format!(
                    "Waiting for Azure to delete {} (often 1-3 minutes)",
                    vm_label(&vm)
                ));
                let result = runtime.tracked(
                    "delete",
                    Some(id),
                    json!({"consequences":consequences}),
                    || {
                        runtime.az.json(&["vm", "delete", "--ids", id, "--yes"])?;
                        Ok(outcome(
                            "delete",
                            false,
                            "Azure confirmed VM deletion using its disk/NIC delete policies.",
                            consequences.clone(),
                        ))
                    },
                )?;
                steps.done();
                return print(term, View::Outcome, result);
            }
            (
                View::Outcome,
                outcome(
                    "delete",
                    args.preview.dry_run,
                    "VM deletion uses its actual Azure disk/NIC delete policies.",
                    consequences,
                ),
            )
        }
        Command::Unprovision(args) => (View::Outcome, unprovision(runtime, args, term)?),
        Command::Limits(LimitsCommand::Show) => (View::Details, runtime.limits()?),
        Command::Limits(LimitsCommand::List) => (
            View::Details,
            policy::limits(&runtime.policy_group()?["tags"]),
        ),
        Command::Limits(LimitsCommand::Set { user, max, preview }) => {
            policy::check_limit(*max)?;
            let key = policy::limit_tag(user)?;
            if key != policy::VM_LIMIT_TAG {
                let entra = runtime.az.json(&["ad", "user", "show", "--id", user])?;
                if !string(&entra, "id")?.eq_ignore_ascii_case(user) {
                    bail!("Entra user ID did not resolve exactly.");
                }
            }
            runtime.policy_group()?;
            if !preview.dry_run {
                runtime.set_policy_tag(&key, &max.to_string())?;
            }
            (
                View::Outcome,
                outcome(
                    "limits set",
                    preview.dry_run,
                    "VM limits apply to new Tuxlet creates and count stopped VMs. Lowering a limit never deletes VMs.",
                    json!([format!(
                        "Set tag {key}={max} on resource group {}",
                        runtime.config.bootstrap_resource_group
                    )]),
                ),
            )
        }
        Command::Limits(LimitsCommand::Clear { user, preview }) => {
            let key = policy::limit_tag(user)?;
            let set = clear_policy(runtime, &key, preview.dry_run)?;
            (
                View::Outcome,
                outcome(
                    "limits clear",
                    preview.dry_run,
                    if set {
                        "Users without a per-user override fall back to the default limit; with no default they are unlimited."
                    } else {
                        "No such limit was set; nothing changed."
                    },
                    json!(if set {
                        vec![format!(
                            "Remove tag {key} from resource group {}",
                            runtime.config.bootstrap_resource_group
                        )]
                    } else {
                        vec![]
                    }),
                ),
            )
        }
        Command::Maintenance(MaintenanceCommand::Show) => (View::Details, runtime.maintenance()?),
        Command::Maintenance(MaintenanceCommand::Set {
            apt_update_hours,
            preview,
        }) => {
            policy::check_apt_update_hours(*apt_update_hours)?;
            runtime.policy_group()?;
            if !preview.dry_run {
                runtime.set_policy_tag(policy::APT_UPDATE_TAG, &apt_update_hours.to_string())?;
            }
            (
                View::Outcome,
                outcome(
                    "maintenance set",
                    preview.dry_run,
                    "The administration API runs `apt-get update` (package indexes only, no upgrades) on running Tuxlet VMs at this interval. Stopped VMs are skipped, never started.",
                    json!([format!(
                        "Set tag {}={apt_update_hours} on resource group {}",
                        policy::APT_UPDATE_TAG,
                        runtime.config.bootstrap_resource_group
                    )]),
                ),
            )
        }
        Command::Maintenance(MaintenanceCommand::Disable(preview)) => {
            let set = clear_policy(runtime, policy::APT_UPDATE_TAG, preview.dry_run)?;
            (
                View::Outcome,
                outcome(
                    "maintenance disable",
                    preview.dry_run,
                    if set {
                        "Scheduled apt maintenance stops after the administration API next reads policy. A run already in progress finishes."
                    } else {
                        "Scheduled apt maintenance was already disabled; nothing changed."
                    },
                    json!(if set {
                        vec![format!(
                            "Remove tag {} from resource group {}",
                            policy::APT_UPDATE_TAG,
                            runtime.config.bootstrap_resource_group
                        )]
                    } else {
                        vec![]
                    }),
                ),
            )
        }
        Command::Connect(args) => {
            if !args.preview.dry_run && !args.prepare && args.editor.is_none() {
                if cli.global.non_interactive {
                    bail!("Use connect --prepare for non-interactive callers.");
                }
                interactive(term)?;
            }
            let vm = runtime.vm(&args.target.environment, None)?;
            if args.preview.dry_run {
                (View::Outcome, connection_preview(runtime, &vm, "connect")?)
            } else {
                let session = prepare(runtime, term, &vm, "ssh", None)?;
                if args.editor.is_some() {
                    let _lock = runtime.store.lock()?;
                    sessions::install_editor_alias(&session)?;
                }
                if !args.prepare {
                    if args.editor.is_some() {
                        if !Process::new(if cfg!(windows) { "code.cmd" } else { "code" })
                            .args(["--remote", &format!("ssh-remote+{}", session.ssh_host)])
                            .stdout(Stdio::from(std::io::stderr()))
                            .status()?
                            .success()
                        {
                            bail!(
                                "VS Code could not be launched; the prepared connection remains available."
                            );
                        }
                    } else {
                        sessions::ssh_run(&session, &[], true)?;
                    }
                }
                (View::Details, session.public())
            }
        }
        Command::Ssh(args) => {
            let vm = runtime.vm(&args.target.environment, None)?;
            if args.preview.dry_run {
                (View::Outcome, connection_preview(runtime, &vm, "ssh")?)
            } else {
                interactive(term)?;
                if cli.global.non_interactive && args.command.is_empty() {
                    bail!("Non-interactive SSH requires a remote command.");
                }
                let session = prepare(runtime, term, &vm, "ssh", None)?;
                sessions::ssh_run(&session, &args.command, !cli.global.non_interactive)?;
                return Ok(());
            }
        }
        Command::Rdp(args) => {
            let vm = runtime.vm(&args.target.environment, None)?;
            if args.preview.dry_run {
                let preview = if args.yubikey {
                    let mut preview = yubikey_preview(runtime, &vm, args.bus_id.as_deref(), false)?;
                    preview["command"] = json!("rdp");
                    preview["consequences"].as_array_mut().unwrap().push(json!(
                        "Prepare RDP through SSH/Bastion after YubiKey forwarding is ready"
                    ));
                    preview
                } else {
                    connection_preview(runtime, &vm, "rdp")?
                };
                (View::Outcome, preview)
            } else if args.setup {
                let session = prepare(runtime, term, &vm, "ssh", None)?;
                let _lock = exclusive(
                    runtime,
                    &format!("setup:{}", string(&vm, "id")?),
                    &format!("guest setup on {}", vm_label(&vm)),
                )?;
                let result = runtime.tracked("rdp-setup",Some(string(&vm,"id")?),json!({"desktop":"xfce4/xrdp"}),|| {
                    sessions::ssh_script(&session,include_str!("../../../scripts/rdp-guest.sh"))?;
                    Ok(outcome(
                        "rdp setup",
                        false,
                        "Desktop installed. Set your guest password with `tux ssh VM -- sudo passwd GUEST_USER` before opening RDP.",
                        json!([]),
                    ))
                })?;
                (View::Outcome, result)
            } else {
                let yubikey = if args.yubikey {
                    Some(prepare_yubikey(
                        runtime,
                        term,
                        &vm,
                        args.bus_id.as_deref(),
                        false,
                    )?)
                } else {
                    None
                };
                let session = prepare(runtime, term, &vm, "rdp", None)?;
                if cfg!(windows) && !args.prepare && !cli.global.non_interactive {
                    Process::new("mstsc.exe")
                        .arg(format!("/v:127.0.0.1:{}", session.forwarded_port.unwrap()))
                        .spawn()?;
                }
                let mut result = session.public();
                if let Some(yubikey) = yubikey {
                    result["yubikey"] = yubikey;
                }
                (View::Details, result)
            }
        }
        Command::Yubikey(args) => {
            let vm = runtime.vm(&args.target.environment, None)?;
            if args.preview.dry_run {
                (
                    View::Outcome,
                    yubikey_preview(runtime, &vm, args.bus_id.as_deref(), args.setup)?,
                )
            } else {
                (
                    if args.setup {
                        View::Outcome
                    } else {
                        View::Details
                    },
                    prepare_yubikey(runtime, term, &vm, args.bus_id.as_deref(), args.setup)?,
                )
            }
        }
        Command::Connections(ConnectionsCommand::List { all }) => {
            let values: Vec<_> = sessions::records(&runtime.store)?
                .iter()
                .map(sessions::inspect)
                .filter(|value| *all || value["status"] != "closed")
                .collect();
            (View::Table(render::CONNECTIONS), json!(values))
        }
        Command::Connections(ConnectionsCommand::Show { id }) => {
            let session = sessions::records(&runtime.store)?
                .into_iter()
                .find(|s| s.id == *id)
                .context("Connection not found")?;
            (View::Details, sessions::inspect(&session))
        }
        Command::Connections(ConnectionsCommand::Close { id, preview }) => {
            let session = sessions::records(&runtime.store)?
                .into_iter()
                .find(|s| s.id == *id)
                .context("Connection not found")?;
            if !preview.dry_run && session.status != "closed" {
                sessions::close(&runtime.store, &session)?;
            }
            (
                View::Outcome,
                outcome(
                    "connections close",
                    preview.dry_run,
                    "Close the selected owned session (all of its consumers disconnect).",
                    json!([id]),
                ),
            )
        }
        Command::Connections(ConnectionsCommand::Prune { preview }) => {
            let _lock = if preview.dry_run {
                None
            } else {
                Some(runtime.store.lock()?)
            };
            let removed: Vec<_> = sessions::prune(&runtime.store, preview.dry_run)?
                .iter()
                .map(|value| {
                    format!(
                        "Remove the {} {} connection {} to {}",
                        value["status"].as_str().unwrap_or("stale"),
                        value["kind"].as_str().unwrap_or("unknown"),
                        value["id"].as_str().unwrap_or_default(),
                        value["environment"].as_str().unwrap_or("unknown")
                    )
                })
                .collect();
            let message = if removed.is_empty() {
                "No closed, failed, unreachable, or abandoned connections to remove. Nothing to do."
            } else {
                "Remove connection records whose worker is gone, with their logs and SSH files. No process is stopped; per-VM keys stay."
            };
            (
                View::Outcome,
                outcome(
                    "connections prune",
                    preview.dry_run,
                    message,
                    json!(removed),
                ),
            )
        }
        Command::Operations(OperationsCommand::List) => (
            View::Table(render::OPERATIONS),
            json!(runtime.operations()?),
        ),
        Command::Operations(OperationsCommand::Show { id }) => {
            (View::Details, json!(runtime.operation(id, true)?))
        }
        Command::Operations(OperationsCommand::Resume { id, preview }) => {
            let operation = runtime.operation(id, !preview.dry_run)?;
            (View::Details, json!(operation))
        }
        Command::Notices(NoticesCommand::List(args)) => {
            if args
                .subscription
                .as_deref()
                .is_some_and(|id| !id.eq_ignore_ascii_case(&runtime.config.subscription_id))
            {
                bail!("Notice scope outside deployment.");
            }
            let context = if let Some(id) = &args.id {
                let vm = runtime.vm(id, None)?;
                vm["tags"]["TuxletContext"].as_str().map(str::to_owned)
            } else if args.subscription.is_some() {
                None
            } else {
                match &args.context {
                    Some(name) => Some(runtime.context(Some(name))?.name),
                    None => runtime
                        .contexts()?
                        .into_iter()
                        .find(|c| c.active)
                        .map(|c| c.name),
                }
            };
            (
                View::Notices,
                enterprise::notices(
                    &runtime.config.enterprise,
                    &runtime.store,
                    &runtime.config.subscription_id,
                    context.as_deref(),
                    &runtime.config.region,
                )?,
            )
        }
        Command::Notices(NoticesCommand::Dismiss {
            id,
            revision,
            preview,
        }) => {
            enterprise::dismiss(
                &runtime.config.enterprise,
                &runtime.store,
                Some((id, *revision)),
                preview.dry_run,
            )?;
            (
                View::Outcome,
                outcome(
                    "notices dismiss",
                    preview.dry_run,
                    "Dismiss this notice revision locally.",
                    json!([id]),
                ),
            )
        }
        Command::Notices(NoticesCommand::Reset { preview }) => {
            enterprise::dismiss(
                &runtime.config.enterprise,
                &runtime.store,
                None,
                preview.dry_run,
            )?;
            (
                View::Outcome,
                outcome(
                    "notices reset",
                    preview.dry_run,
                    "Restore dismissed notice revisions locally.",
                    json!([]),
                ),
            )
        }
        Command::Version | Command::Completions { .. } | Command::SessionWorker { .. } => {
            unreachable!("handled before dispatch")
        }
    };
    print(term, view, value)
}

/// Removes a policy tag unless previewing. Returns whether the tag was set.
fn clear_policy(runtime: &Live, key: &str, dry_run: bool) -> Result<bool> {
    let group = runtime.policy_group()?;
    if dry_run {
        return Ok(policy::current(&group["tags"], key).is_some());
    }
    runtime.remove_policy_tag(&group, key)
}

fn interactive(term: &Terminal) -> Result<()> {
    if !term.format.is_human() {
        bail!(
            "Interactive SSH has terminal output, not JSON. Use connect --prepare to get structured connection metadata."
        );
    }
    Ok(())
}

fn connection_preview(runtime: &Live, vm: &Value, command: &str) -> Result<Value> {
    runtime.owner(vm)?;
    Ok(outcome(
        command,
        true,
        "Enroll a local public key through owner-authorized Azure Run Command, pin the guest host key, and open Bastion/SSH. No keys, files, guest changes or tunnels were created.",
        json!([string(vm, "id")?]),
    ))
}

fn yubikey_preview(
    runtime: &Live,
    vm: &Value,
    bus_id: Option<&str>,
    setup_only: bool,
) -> Result<Value> {
    let mut preview = connection_preview(runtime, vm, "yubikey")?;
    preview["consequences"] = json!([
        string(vm, "id")?,
        "Install Ubuntu USB/IP/FIDO2/ACL and matching kernel tools/modules over owner SSH",
        "Configure Microsoft's signed Ubuntu repository and install microsoft-identity-broker=3.0.3-noble",
        if setup_only {
            "Setup only: no USB attachment"
        } else if bus_id.is_some() {
            "Forward only the explicitly selected Windows YubiKey"
        } else {
            "Auto-select one eligible Windows YubiKey, or prompt when multiple keys are available"
        }
    ]);
    Ok(preview)
}

fn prepare_yubikey(
    runtime: &Live,
    term: &mut Terminal,
    vm: &Value,
    bus_id: Option<&str>,
    setup_only: bool,
) -> Result<Value> {
    let bus = if setup_only {
        None
    } else {
        let buses = sessions::windows_yubikey_buses(bus_id)?;
        Some(crate::interact::select_yubikey(
            &buses,
            term.can_prompt() && term.format.is_human(),
            std::io::stdin().lock(),
            &mut term.err,
        )?)
    };
    let ssh = prepare(runtime, term, vm, "ssh", None)?;
    let _lock = exclusive(
        runtime,
        &format!("setup:{}", string(vm, "id")?),
        &format!("guest setup on {}", vm_label(vm)),
    )?;
    let setup = runtime.tracked("yubikey-setup", Some(string(vm, "id")?), json!({"brokerVersion":"3.0.3-noble"}), || {
        sessions::ssh_script(&ssh, include_str!("../../../scripts/yubikey-setup.sh"))?;
        Ok(outcome("yubikey setup", false, "Guest dependencies installed; no hardware or application sign-in has been verified.", json!([])))
    })?;
    if setup_only {
        return Ok(setup);
    }
    Ok(prepare(runtime, term, vm, "yubikey", bus.as_deref())?.public())
}

fn confirm(term: &mut Terminal, yes: bool, message: &str, consequences: &Value) -> Result<()> {
    if yes {
        return Ok(());
    }
    if !term.can_prompt() {
        bail!("This action requires --yes; inspect --dry-run first.");
    }
    writeln!(term.err, "{consequences}")?;
    if !crate::interact::confirm(term, message)? {
        bail!("Cancelled. Nothing was changed.");
    }
    Ok(())
}

fn create(runtime: &Live, cli: &Cli, args: &CreateArgs, term: &Terminal) -> Result<Value> {
    let context = runtime.context(args.context.as_deref())?;
    let mut steps = Steps::new(term);
    steps.step("Checking your Azure identity and onboarded resource group");
    let user = runtime.identity()?;
    let owner = string(&user, "id")?;
    let group = runtime
        .az
        .json(&["group", "show", "--name", &context.resource_group])?;
    if group["tags"]["TuxletOwner"] != owner
        || group["tags"]["TuxletDeployment"] != runtime.config.shared_resource_group
    {
        bail!("Creation requires your onboarded resource group.");
    }
    let mut recipe = config::catalog(cli.global.catalog.as_deref())?
        .into_iter()
        .find(|r| r.id == args.recipe)
        .context("Recipe not found")?;
    let region = args.region.as_deref().unwrap_or(&context.region);
    if region != runtime.config.region || !recipe.regions.iter().any(|r| r == region) {
        bail!("Region is outside this configured deployment/recipe.");
    }
    let size = args.size.as_deref().unwrap_or(&recipe.default_size);
    if !recipe.sizes.iter().any(|s| s == size) {
        bail!("VM size is not in the local recipe.");
    }
    let name = args
        .name
        .clone()
        .unwrap_or_else(|| format!("tux-{}", chrono::Utc::now().format("%Y%m%d%H%M%S")));
    tuxlet_core::name(&name)?;
    steps.step(&format!("Checking that VM name {name} is free"));
    let existing = runtime
        .az
        .json(&["vm", "list", "--resource-group", &context.resource_group])?;
    if existing
        .as_array()
        .context("Invalid inventory")?
        .iter()
        .any(|v| {
            v["name"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(&name))
        })
    {
        bail!("A VM with this name already exists. Inspect it rather than overwriting it.");
    }
    steps.step(&format!(
        "Checking {size} availability in {region} (can take 30s)"
    ));
    let skus = runtime.az.json(&[
        "vm",
        "list-skus",
        "--location",
        region,
        "--size",
        size,
        "--all",
    ])?;
    // The VM template does not select a zone, so zone-only restrictions do not apply.
    if !skus
        .as_array()
        .context("Invalid SKU list")?
        .iter()
        .any(|s| {
            s["name"] == size
                && s["resourceType"] == "virtualMachines"
                && s["restrictions"]
                    .as_array()
                    .is_some_and(|restrictions| restrictions.iter().all(|r| r["type"] == "Zone"))
        })
    {
        bail!("VM SKU is restricted or unavailable in this region/subscription.");
    }
    let urn = format!(
        "{}:{}:{}:{}",
        recipe.image.publisher, recipe.image.offer, recipe.image.sku, recipe.image.version
    );
    steps.step("Resolving the Ubuntu image version");
    let image = runtime
        .az
        .json(&["vm", "image", "show", "--urn", &urn, "--location", region])?;
    recipe.image.version = string(&image, "name")?.into();
    if recipe.image.version == "latest" {
        bail!("Azure did not resolve an immutable image version.");
    }
    let id = format!(
        "{}/providers/Microsoft.Compute/virtualMachines/{name}",
        runtime.config.group_id(&context.resource_group)
    );
    if args.preview.dry_run {
        let vm_limit = if runtime.config.standalone {
            json!({"enabled":false})
        } else {
            steps.step("Checking your VM limit");
            let limits = runtime.limits()?;
            if limits["remaining"] == 0 {
                bail!(
                    "VM limit reached ({} of {} used). Delete a VM or ask an administrator to raise your limit; no VM was created.",
                    limits["used"],
                    limits["limit"]
                );
            }
            json!({"enabled":true,"limit":limits["limit"],"used":limits["used"],"remaining":limits["remaining"]})
        };
        steps.done();
        return Ok(
            json!({"command":"create","status":"dry-run","target":name,"resourceId":id,"image":recipe.image,"vmSize":size,
            "standalone":runtime.config.standalone,"vmLimit":vm_limit,
            "message":if runtime.config.standalone {
                "Validated Azure identity, region, SKU, and image. Standalone mode: VM limits and scheduled apt maintenance are disabled. Azure still enforces permissions, quota, and availability at deployment. No key or cloud resource was created."
            } else {
                "Validated Azure identity, region, SKU, image, and your VM limit. Quota/availability are finally enforced by Azure at deployment, and the limit is re-checked atomically when you create. No key or cloud resource was created."
            }}),
        );
    }
    let _lock = exclusive(runtime, &format!("vm:{id}"), &format!("VM {name}"))?;
    let vm_limit = if runtime.config.standalone {
        json!({"enabled":false})
    } else {
        steps.step("Requesting VM admission from the administration API");
        let admission = runtime.admit(&name, &context.resource_group)?;
        json!({"enabled":true,"limit":admission["limit"],"used":admission["used"],"remaining":admission["remaining"]})
    };
    steps.step("Preparing this VM's local SSH key");
    let public = sessions::public_key(&runtime.store.root, &id)?;
    let template = templates::vm(
        &runtime.config,
        templates::Vm {
            name: &name,
            owner,
            context: &context.name,
            recipe: &recipe.id,
            size,
            image: &recipe.image,
            public_key: &public,
        },
    );
    steps.step("Submitting the Azure deployment");
    let mut result = runtime.deploy("create", &context.resource_group, &template)?;
    steps.done();
    result["standalone"] = json!(runtime.config.standalone);
    result["vmLimit"] = vm_limit;
    if runtime.config.standalone {
        result["message"] = json!(
            "Azure deployment submitted; completion has not been claimed. Standalone mode: VM limits and scheduled apt maintenance are disabled."
        );
    }
    Ok(result)
}

const VM_CONTRIBUTOR: &str = "9980e02c-c2be-4d73-94e8-173b1dc7cf3c";
const READER: &str = "acdd72a7-3385-48ef-bd42-f606fba81ae7";

const API_ACTIONS: [&str; 4] = [
    "Microsoft.Resources/subscriptions/resourceGroups/read",
    "Microsoft.Compute/virtualMachines/read",
    "Microsoft.Compute/virtualMachines/runCommands/read",
    "Microsoft.Compute/virtualMachines/runCommands/write",
];

/// Reuses an exact custom role or creates it; never expands an existing role.
fn custom_role(runtime: &Live, name: &str, description: &str, actions: &[&str]) -> Result<Value> {
    let roles = runtime
        .az
        .json(&["role", "definition", "list", "--name", name])?;
    if let Some(role) = roles
        .as_array()
        .context("Invalid role definition list")?
        .first()
    {
        let granted = role["permissions"][0]["actions"]
            .as_array()
            .context("Invalid custom role")?;
        if granted.len() != actions.len()
            || !actions.iter().all(|a| granted.contains(&json!(a)))
            || role["permissions"].as_array().is_none_or(|p| p.len() != 1)
            || ["notActions", "dataActions", "notDataActions"]
                .iter()
                .any(|key| {
                    role["permissions"][0]
                        .get(key)
                        .is_some_and(|v| v.as_array().is_none_or(|a| !a.is_empty()))
                })
        {
            bail!(
                "Existing role `{name}` has unexpected permissions; refusing to reuse or expand it."
            );
        }
        return Ok(role.clone());
    }
    let definition = json!({"Name":name,"IsCustom":true,"Description":description,
        "Actions":actions,"NotActions":[],"DataActions":[],"NotDataActions":[],
        "AssignableScopes":[format!("/subscriptions/{}",runtime.config.subscription_id)]});
    let path = runtime.store.root.join("custom-role.json");
    tuxlet_core::store::atomic_write(&path, &serde_json::to_vec(&definition)?)?;
    runtime.az.json(&[
        "role",
        "definition",
        "create",
        "--role-definition",
        tuxlet_core::azure::path_text(&path)?,
    ])
}

fn onboard(runtime: &Live, args: &OnboardArgs) -> Result<Value> {
    tuxlet_core::name(&args.alias)?;
    let api = if runtime.config.standalone {
        None
    } else {
        Some(
            runtime
                .config
                .admin
                .as_ref()
                .and_then(|a| a.principal_id.as_deref())
                .context("Onboarding needs the administration API identity (admin.principalId); run `tux bootstrap` first, or explicitly set standalone=true and admin=null for an API-free PoC.")?,
        )
    };
    runtime.identity()?;
    let oid = args.object_id.as_deref().context(
        "--object-id is required; supply the Entra user object ID, not an ambiguous alias.",
    )?;
    let user = runtime.az.json(&["ad", "user", "show", "--id", oid])?;
    if string(&user, "id")? != oid {
        bail!("Entra user ID did not resolve exactly.");
    }
    let context = args.context.as_deref().unwrap_or("poc");
    tuxlet_core::name(context)?;
    let group = format!("tuxlet-{}", args.alias);
    tuxlet_core::name(&group)?;
    let mut consequences = vec![
        format!("Create/reconcile {group} for {oid}"),
        "VM Contributor on only that user RG".into(),
        "Reader on shared Bastion/VNet; built-in VM Contributor on only the developer subnet (subnet join); no custom or subscription-wide developer role"
            .into(),
    ];
    consequences.push(match api {
        Some(api) => format!(
            "Administration API identity {api}: VM read and run-command rights on only that user RG (VM limits and apt maintenance)"
        ),
        None => "Standalone mode: no administration API identity grant, VM limits, or scheduled apt maintenance.".into(),
    });
    let plan = json!(consequences);
    let mut result = if !args.preview.dry_run {
        let _lock = exclusive(
            runtime,
            &format!("group:{group}"),
            &format!("resource group {group}"),
        )?;
        runtime.tracked(
            "onboard-user",
            Some(&runtime.config.group_id(&group)),
            json!({"alias":args.alias,"objectId":oid,"context":context,"standalone":runtime.config.standalone}),
            || {
                runtime.ensure_group(&group, Some(oid), Some(context))?;
                let sub = &runtime.config.subscription_id[..8];
                let api_role = if let Some(api) = api {
                    Some((
                        api,
                        custom_role(
                            runtime,
                            &format!("Tuxlet admin API {sub}"),
                            "Count VMs and run scheduled apt maintenance in Tuxlet user resource groups.",
                            &API_ACTIONS,
                        )?,
                    ))
                } else {
                    None
                };
                let group_id = runtime.config.group_id(&group);
                grant(runtime, oid, "User", &group_id, VM_CONTRIBUTOR)?;
                if let Some((api, api_role)) = api_role {
                    grant(
                        runtime,
                        api,
                        "ServicePrincipal",
                        &group_id,
                        string(&api_role, "id")?,
                    )?;
                }
                // Custom roles count against a tenant-wide limit. At subnet scope, the
                // built-in VM Contributor role's only applicable action is subnet join;
                // subnet read comes from Reader on the VNet below.
                grant(
                    runtime,
                    oid,
                    "User",
                    &runtime.config.subnet_id(),
                    VM_CONTRIBUTOR,
                )?;
                for resource in [
                    format!(
                        "{}/providers/Microsoft.Network/bastionHosts/{}",
                        runtime
                            .config
                            .group_id(&runtime.config.shared_resource_group),
                        runtime.config.bastion
                    ),
                    format!(
                        "{}/providers/Microsoft.Network/virtualNetworks/{}",
                        runtime
                            .config
                            .group_id(&runtime.config.shared_resource_group),
                        runtime.config.virtual_network
                    ),
                ] {
                    grant(runtime, oid, "User", &resource, READER)?;
                }
                Ok(outcome(
                    "onboard-user",
                    false,
                    "Onboarding completed; Azure role propagation may take several minutes.",
                    plan.clone(),
                ))
            },
        )?
    } else {
        outcome(
            "onboard-user",
            true,
            "Onboarding is idempotent; Azure role propagation may take several minutes.",
            plan,
        )
    };
    result["standalone"] = json!(runtime.config.standalone);
    Ok(result)
}

fn grant(runtime: &Live, oid: &str, kind: &str, scope: &str, role: &str) -> Result<()> {
    let assignments = runtime
        .az
        .json(&["role", "assignment", "list", "--scope", scope])?;
    if assignments
        .as_array()
        .context("Invalid assignment list")?
        .iter()
        .any(|a| {
            a["principalId"]
                .as_str()
                .is_some_and(|p| p.eq_ignore_ascii_case(oid))
                && a["scope"]
                    .as_str()
                    .is_some_and(|s| s.eq_ignore_ascii_case(scope))
                && a["roleDefinitionId"]
                    .as_str()
                    .is_some_and(|s| s.rsplit('/').next() == role.rsplit('/').next())
        })
    {
        return Ok(());
    }
    let result = runtime.az.json(&[
        "role",
        "assignment",
        "create",
        "--assignee-object-id",
        oid,
        "--assignee-principal-type",
        kind,
        "--role",
        role,
        "--scope",
        scope,
    ])?;
    let _lock = runtime.store.lock()?;
    let mut owned: Vec<Value> = runtime
        .store
        .read("role-bindings.json")?
        .unwrap_or_default();
    owned.push(json!({"id":string(&result,"id")?,"scope":scope,"principalId":oid,"roleDefinitionId":string(&result,"roleDefinitionId")?}));
    runtime.store.write("role-bindings.json", &owned)?;
    Ok(())
}

fn unprovision(runtime: &Live, args: &UnprovisionArgs, term: &mut Terminal) -> Result<Value> {
    runtime.identity()?;
    let context = runtime.context(Some(&args.context))?;
    let all = runtime.az.json(&["resource", "list"])?;
    let vms = runtime.az.json(&["vm", "list"])?;
    let vm_values = vms.as_array().context("Invalid VM inventory")?;
    let mut owned = templates::teardown_resources(
        &runtime.config,
        &context.name,
        all.as_array().context("Invalid resource list")?,
        vm_values,
        args.include_vms,
    );
    let mut blockers = Vec::new();
    let mut unmanaged = false;
    for vm in vms.as_array().context("Invalid VM inventory")? {
        let mut dependent = false;
        for nic in vm["networkProfile"]["networkInterfaces"]
            .as_array()
            .context("VM NICs unavailable; cannot prove teardown safety")?
        {
            let nic = runtime
                .az
                .json(&["network", "nic", "show", "--ids", string(nic, "id")?])?;
            if nic["ipConfigurations"]
                .as_array()
                .context("NIC subnet information unavailable")?
                .iter()
                .any(|ip| {
                    ip["subnet"]["id"]
                        .as_str()
                        .is_some_and(|id| id.eq_ignore_ascii_case(&runtime.config.subnet_id()))
                })
            {
                dependent = true;
            }
        }
        if dependent {
            blockers.push(string(vm, "id")?.to_owned());
            if vm["tags"]["TuxletDeployment"] != runtime.config.shared_resource_group
                || vm["tags"]["TuxletContext"] != context.name
            {
                unmanaged = true;
            }
        }
    }
    let can = !unmanaged && (args.include_vms || blockers.is_empty());
    let order = |resource: &Value| match resource["type"]
        .as_str()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "microsoft.compute/virtualmachines" => 0,
        "microsoft.network/networkinterfaces" => 1,
        "microsoft.network/bastionhosts" => 2,
        "microsoft.network/virtualnetworks" => 3,
        "microsoft.network/natgateways" => 4,
        "microsoft.network/publicipaddresses" => 5,
        _ => 6,
    };
    owned.sort_by_key(order);
    let removed: Vec<String> = owned
        .iter()
        .map(|r| string(r, "id").map(str::to_owned))
        .collect::<Result<_>>()?;
    let retained = json!([
        "Bootstrap/API resource group",
        "Resource groups and unrelated resources",
        "Data disks not marked Delete by Azure",
        "Pre-existing or unrecorded role assignments",
        "Subscription-level administration API role definition"
    ]);
    let policies: Vec<_> = vm_values.iter().filter(|vm| removed.iter().any(|id| vm["id"].as_str().is_some_and(|vm_id| id.eq_ignore_ascii_case(vm_id))))
        .map(|vm| json!({"vm":vm["id"],"osDisk":vm["storageProfile"]["osDisk"],"dataDisks":vm["storageProfile"]["dataDisks"],"networkInterfaces":vm["networkProfile"]["networkInterfaces"]})).collect();
    let plan = json!({"command":"unprovision","status":"dry-run","context":context,"scope":if args.include_vms {"context including VMs"} else {"infrastructure only"},
        "vmDeletePolicies":policies,
        "consequences":removed,"retained":retained,"blockingVms":blockers,"canUnprovision":can,
        "message":if can {"Preview the owned resources carefully; VM disk/NIC delete policies also apply."} else {"Dependent VMs block teardown. Unmanaged or other-context dependencies are never swept by --include-vms."}});
    if args.preview.dry_run {
        return Ok(plan);
    }
    if !can {
        bail!("Teardown blocked by dependent VMs; inspect --dry-run.");
    }
    confirm(
        term,
        args.yes,
        "Delete the listed context resources?",
        &plan,
    )?;
    let group = &runtime.config.shared_resource_group;
    let _lock = exclusive(
        runtime,
        &format!("group:{group}"),
        &format!("resource group {group}"),
    )?;
    let mut steps = Steps::new(term);
    let result = runtime.tracked("unprovision",None,json!({"context":context.name,"removed":removed,"includeVms":args.include_vms}),|| {
    for id in &removed {
        steps.step(&format!("Deleting {}", id.rsplit('/').next().unwrap_or(id)));
        // Verify current ownership immediately before each individual deletion.
        let current = runtime.az.json(&["resource", "show", "--ids", id])?;
        if current["tags"]["TuxletDeployment"] != runtime.config.shared_resource_group
            || current["tags"]["TuxletContext"] != context.name
        {
            bail!("Ownership changed; teardown stopped before deleting {id}.");
        }
        if id
            .to_ascii_lowercase()
            .contains("/providers/microsoft.compute/virtualmachines/")
        {
            runtime.az.json(&["vm", "delete", "--ids", id, "--yes"])?;
        } else {
            runtime.az.json(&["resource", "delete", "--ids", id])?;
        }
    }
    let bindings: Vec<Value> = runtime
        .store
        .read("role-bindings.json")?
        .unwrap_or_default();
    let mut dropped = Vec::new();
    let assignments = runtime.az.json(&["role","assignment","list","--all"])?;
    let assignments = assignments.as_array().context("Invalid role inventory; no grants were removed")?;
    for binding in bindings {
        let scope = string(&binding, "scope")?;
        if scope.eq_ignore_ascii_case(&runtime.config.group_id(&context.resource_group))
            || scope.starts_with(&format!(
                "{}/",
                runtime
                    .config
                    .group_id(&runtime.config.shared_resource_group)
            ))
        {
            let id = string(&binding,"id")?;
            steps.step(&format!("Removing role assignment {id}"));
            if let Some(current) = assignments.iter().find(|a| a["id"].as_str().is_some_and(|value| value.eq_ignore_ascii_case(id))) {
                for field in ["scope","principalId","roleDefinitionId"] {
                    if !string(current,field)?.eq_ignore_ascii_case(string(&binding,field)?) {
                        bail!("Recorded role assignment changed; refusing to remove {id}.");
                    }
                }
                runtime.az.json(&[
                "role",
                "assignment",
                "delete",
                "--ids",
                id,
            ])?;
            }
            dropped.push(id.to_ascii_lowercase());
        }
    }
    // Other commands may have recorded grants meanwhile; remove only the ones handled here.
    let _lock = runtime.store.lock()?;
    let mut retained_bindings: Vec<Value> = runtime
        .store
        .read("role-bindings.json")?
        .unwrap_or_default();
    retained_bindings.retain(|binding| {
        binding["id"]
            .as_str()
            .is_none_or(|id| !dropped.contains(&id.to_ascii_lowercase()))
    });
    runtime
        .store
        .write("role-bindings.json", &retained_bindings)?;
    let mut result = plan;
    result["status"] = json!("succeeded");
    result["message"] = json!(
        "Listed resource deletions completed. Groups/bootstrap and unowned resources were preserved."
    );
    Ok(result)
    })?;
    steps.done();
    Ok(result)
}

fn command_name(command: &Command) -> &'static str {
    match command {
        Command::Version => "version",
        Command::Doctor => "doctor",
        Command::Auth(_) => "auth",
        Command::Configure(_) => "configure",
        Command::Context(_) => "context",
        Command::Provision(_) => "provision",
        Command::Bootstrap(_) => "bootstrap",
        Command::OnboardUser(_) => "onboard-user",
        Command::Unprovision(_) => "unprovision",
        Command::Limits(_) => "limits",
        Command::Maintenance(_) => "maintenance",
        Command::List(_) => "list",
        Command::Show(_) => "show",
        Command::Catalog(_) => "catalog",
        Command::Options(_) => "options",
        Command::Create(_) => "create",
        Command::Start(_) => "start",
        Command::Stop(_) => "stop",
        Command::Restart(_) => "restart",
        Command::Delete(_) => "delete",
        Command::Connect(_) => "connect",
        Command::Ssh(_) => "ssh",
        Command::Rdp(_) => "rdp",
        Command::Yubikey(_) => "yubikey",
        Command::Connections(_) => "connections",
        Command::Operations(_) => "operations",
        Command::Notices(_) => "notices",
        Command::Completions { .. } => "completions",
        Command::SessionWorker { .. } => "worker",
    }
}
