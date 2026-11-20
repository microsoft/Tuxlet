use std::{
    path::Path,
    process::{Command, Stdio},
    time::Duration,
};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{config::Config, store::Store, string, templates};

pub trait Azure {
    fn json(&self, arguments: &[&str]) -> Result<Value>;
}

pub struct AzureCli {
    pub subscription: String,
}

pub fn command() -> Command {
    let mut command = Command::new(std::env::var_os("TUX_POC_AZ").unwrap_or_else(|| {
        if cfg!(windows) {
            "az.cmd".into()
        } else {
            "az".into()
        }
    }));
    command.env("AZURE_EXTENSION_USE_DYNAMIC_INSTALL", "no");
    command
}

/// Entra (`az ad`) commands are tenant-scoped and reject `--subscription`.
fn subscription_scoped(arguments: &[&str]) -> bool {
    arguments.first() != Some(&"ad")
}

impl Azure for AzureCli {
    fn json(&self, arguments: &[&str]) -> Result<Value> {
        let mut command = command();
        command.args(arguments);
        if subscription_scoped(arguments) {
            command.args(["--subscription", &self.subscription]);
        }
        let output = command
            .args(["--output", "json", "--only-show-errors"])
            .stdin(Stdio::null())
            .output()
            .context("Start Azure CLI. Install az and sign in with `tux auth login`.")?;
        if !output.status.success() {
            bail!(
                "Azure CLI failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }
        if output.stdout.iter().all(u8::is_ascii_whitespace) {
            return Ok(Value::Null);
        }
        serde_json::from_slice(&output.stdout).context("Azure CLI did not return valid JSON")
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextRecord {
    pub name: String,
    pub subscription_id: String,
    pub subscription_name: String,
    pub resource_group: String,
    pub region: String,
    pub active: bool,
    pub provisioned: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Operation {
    pub id: String,
    pub subscription_id: String,
    pub command: String,
    pub resource_group: String,
    pub deployment_name: String,
    pub deployment_id: String,
    pub started_at: String,
    pub status: String,
    pub detail: String,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub inputs: Value,
}

pub struct Runtime<A: Azure> {
    pub config: Config,
    pub store: Store,
    pub az: A,
}

impl<A: Azure> Runtime<A> {
    pub fn identity(&self) -> Result<Value> {
        let account = self.az.json(&["account", "show"])?;
        if !string(&account, "tenantId")?.eq_ignore_ascii_case(&self.config.tenant_id)
            || !string(&account, "id")?.eq_ignore_ascii_case(&self.config.subscription_id)
            || account["user"]["type"] != "user"
        {
            bail!("Azure CLI must be signed in as a user in the configured tenant/subscription.");
        }
        let user = self.az.json(&["ad", "signed-in-user", "show"])?;
        Uuid::parse_str(string(&user, "id")?).context("Invalid signed-in user object ID")?;
        Ok(user)
    }

    fn admin_api(&self) -> Result<&crate::config::Admin> {
        self.config.admin.as_ref().context(
            "The administration API is not configured. An administrator must run `tux bootstrap` (or set admin.url and admin.audience). For an API-free PoC, explicitly set standalone=true and admin=null in the runtime configuration; VM limits and scheduled maintenance will be unavailable.",
        )
    }

    /// Calls the administration API as the signed-in user. The API never receives an ARM token.
    pub fn api(&self, method: reqwest::Method, path: &str, body: Option<&Value>) -> Result<Value> {
        let admin = self.admin_api()?;
        let url = crate::config::admin_url(&format!("{}{path}", admin.url.trim_end_matches('/')))?;
        let token =
            self.az
                .json(&["account", "get-access-token", "--resource", &admin.audience])?;
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        let mut request = client
            .request(method, url)
            .bearer_auth(string(&token, "accessToken")?);
        if let Some(body) = body {
            request = request.json(body);
        }
        let response = request.send().context("Administration API unavailable")?;
        let status = response.status();
        let value: Value = response.json().unwrap_or(Value::Null);
        if !status.is_success() {
            bail!(
                "Administration API returned {status}: {}",
                value["error"].as_str().unwrap_or("no detail")
            );
        }
        Ok(value)
    }

    /// The caller's effective VM limit and usage, as enforced by the administration API.
    pub fn limits(&self) -> Result<Value> {
        self.admin_api()?;
        let user = self.identity()?;
        let value = self.api(reqwest::Method::GET, "/v1/limits/me", None)?;
        if value["principalId"]
            .as_str()
            .is_none_or(|id| !id.eq_ignore_ascii_case(string(&user, "id").unwrap_or_default()))
            || value["subscriptionId"]
                .as_str()
                .is_none_or(|id| !id.eq_ignore_ascii_case(&self.config.subscription_id))
        {
            bail!("Administration API answered for a different user or deployment.");
        }
        Ok(value)
    }

    /// Scheduled apt maintenance status (counts only) from the administration API.
    pub fn maintenance(&self) -> Result<Value> {
        self.api(reqwest::Method::GET, "/v1/maintenance", None)
    }

    /// Reserves one VM slot before deployment. Any refusal or API failure blocks creation.
    pub fn admit(&self, vm: &str, group: &str) -> Result<Value> {
        let value = self
            .api(
                reqwest::Method::POST,
                "/v1/vm-admissions",
                Some(&json!({"vmName":vm,"resourceGroup":group})),
            )
            .context("VM admission was not granted; no VM was created")?;
        if value["admitted"] != true
            || value["vmName"]
                .as_str()
                .is_none_or(|n| !n.eq_ignore_ascii_case(vm))
        {
            bail!("Administration API did not admit this VM; no VM was created.");
        }
        Ok(value)
    }

    /// A UI hint only: whether Azure would let the caller administer the subscription.
    /// Azure still authorizes every operation.
    pub fn administrator(&self) -> Result<bool> {
        self.identity()?;
        let document = self.az.json(&["rest", "--method", "get", "--url", &format!(
            "https://management.azure.com/subscriptions/{}/providers/Microsoft.Authorization/permissions?api-version=2022-04-01",
            self.config.subscription_id)])?;
        Ok(
            crate::bootstrap::allows(&document, "Microsoft.Authorization/roleAssignments/write")?
                && crate::bootstrap::allows(&document, "Microsoft.Resources/tags/write")?,
        )
    }

    /// The bootstrap resource group that stores administrator policy tags.
    pub fn policy_group(&self) -> Result<Value> {
        self.identity()?;
        let group = self.az.json(&[
            "group",
            "show",
            "--name",
            &self.config.bootstrap_resource_group,
        ])?;
        if group["tags"]["TuxletDeployment"] != self.config.shared_resource_group {
            bail!(
                "The bootstrap resource group is not owned by this deployment; run `tux bootstrap` first."
            );
        }
        Ok(group)
    }

    /// Merges one policy tag as the caller; Azure authorizes the write.
    pub fn set_policy_tag(&self, key: &str, value: &str) -> Result<()> {
        let group = self.config.group_id(&self.config.bootstrap_resource_group);
        let tag = format!("{key}={value}");
        self.az.json(&[
            "tag",
            "update",
            "--resource-id",
            &group,
            "--operation",
            "Merge",
            "--tags",
            &tag,
        ])?;
        Ok(())
    }

    /// Removes one policy tag from a `policy_group` result as the caller. Returns false when unset.
    pub fn remove_policy_tag(&self, group: &Value, key: &str) -> Result<bool> {
        let Some((name, value)) = group["tags"]
            .as_object()
            .and_then(|tags| tags.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)))
        else {
            return Ok(false);
        };
        let group = self.config.group_id(&self.config.bootstrap_resource_group);
        let tag = format!("{name}={}", value.as_str().unwrap_or_default());
        self.az.json(&[
            "tag",
            "update",
            "--resource-id",
            &group,
            "--operation",
            "Delete",
            "--tags",
            &tag,
        ])?;
        Ok(true)
    }

    pub fn contexts(&self) -> Result<Vec<ContextRecord>> {
        let contexts: Vec<ContextRecord> = self.store.read("contexts.json")?.unwrap_or_default();
        for context in &contexts {
            if !context
                .subscription_id
                .eq_ignore_ascii_case(&self.config.subscription_id)
            {
                bail!(
                    "Stored contexts belong to a different deployment. Use a separate TUX_POC_DATA_DIR."
                );
            }
        }
        Ok(contexts)
    }

    pub fn context(&self, name: Option<&str>) -> Result<ContextRecord> {
        self.contexts()?
            .into_iter()
            .find(|c| name.map_or(c.active, |name| name == c.name))
            .context("Context not found. Onboard your user, then run `tux configure`.")
    }

    pub fn list(&self, group: Option<&str>) -> Result<Vec<Value>> {
        self.identity()?;
        let args = match group {
            Some(group) => vec!["vm", "list", "--show-details", "--resource-group", group],
            None => vec!["vm", "list", "--show-details"],
        };
        let raw = self.az.json(&args)?;
        raw.as_array()
            .context("Expected an Azure VM array")?
            .iter()
            .map(|vm| self.environment(vm))
            .collect()
    }

    pub fn environment(&self, vm: &Value) -> Result<Value> {
        let id = string(vm, "id")?;
        self.config.validate_vm_id(id)?;
        let state = vm
            .get("powerState")
            .and_then(Value::as_str)
            .or_else(|| {
                vm["instanceView"]["statuses"]
                    .as_array()
                    .and_then(|values| {
                        values.iter().find_map(|s| {
                            s["code"].as_str().filter(|s| s.starts_with("PowerState/"))
                        })
                    })
            })
            .unwrap_or("unknown")
            .trim_start_matches("VM ")
            .trim_start_matches("PowerState/")
            .to_lowercase();
        Ok(json!({
            "id":id,"name":string(vm,"name")?,"resourceGroup":id.split('/').nth(4),
            "region":vm["location"],"context":vm["tags"]["TuxletContext"],"recipe":vm["tags"]["TuxletRecipe"],
            "vmSize":vm["hardwareProfile"]["vmSize"],"powerState":state,"owner":vm["tags"]["TuxletOwner"],
            "createdAt":vm["timeCreated"],"expiresAt":null,"provisioningState":vm["provisioningState"]
        }))
    }

    pub fn vm(&self, selector: &str, context: Option<&str>) -> Result<Value> {
        self.identity()?;
        let id = if selector.starts_with('/') {
            self.config.validate_vm_id(selector)?;
            selector.to_owned()
        } else {
            crate::name(selector)?;
            let context = self.context(context)?;
            format!(
                "{}/providers/Microsoft.Compute/virtualMachines/{selector}",
                self.config.group_id(&context.resource_group)
            )
        };
        let vm = self
            .az
            .json(&["vm", "show", "--ids", &id, "--show-details"])?;
        self.config.validate_vm_id(string(&vm, "id")?)?;
        Ok(vm)
    }

    pub fn owner(&self, vm: &Value) -> Result<String> {
        let user = self.identity()?;
        let oid = string(&user, "id")?;
        if vm["tags"]["TuxletOwner"]
            .as_str()
            .is_none_or(|owner| !owner.eq_ignore_ascii_case(oid))
            || vm["tags"]["TuxletDeployment"] != self.config.shared_resource_group
        {
            bail!(
                "Guest access is restricted to the owning Tuxlet user. Azure administrators retain their separate control-plane rights."
            );
        }
        Ok(oid.into())
    }

    pub fn ensure_group(
        &self,
        group: &str,
        owner: Option<&str>,
        context: Option<&str>,
    ) -> Result<()> {
        crate::name(group)?;
        if group.eq_ignore_ascii_case(&self.config.bootstrap_resource_group) {
            bail!("Bootstrap/API resources are protected.");
        }
        let exists = self.az.json(&["group", "exists", "--name", group])?;
        if exists
            .as_bool()
            .context("Azure did not return resource-group existence")?
        {
            let actual = self.az.json(&["group", "show", "--name", group])?;
            if actual["tags"]["TuxletDeployment"] != self.config.shared_resource_group
                || owner.is_some_and(|owner| actual["tags"]["TuxletOwner"].as_str() != Some(owner))
                || context.is_some_and(|context| {
                    actual["tags"]["TuxletContext"].as_str() != Some(context)
                })
            {
                bail!(
                    "Refusing to adopt an existing resource group without matching ownership metadata."
                );
            }
            return Ok(());
        }
        let tag_values = templates::tags(&self.config, owner, context);
        let mut args = vec![
            "group",
            "create",
            "--name",
            group,
            "--location",
            &self.config.region,
            "--tags",
        ];
        let tags: Vec<String> = tag_values
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| format!("{k}={}", v.as_str().unwrap()))
            .collect();
        args.extend(tags.iter().map(String::as_str));
        self.az.json(&args)?;
        Ok(())
    }

    pub fn deploy(&self, command: &str, group: &str, template: &Value) -> Result<Value> {
        let id = format!("tux-{}", Uuid::new_v4().simple());
        let deployment_id = format!(
            "{}/providers/Microsoft.Resources/deployments/{id}",
            self.config.group_id(group)
        );
        let _in_flight = self.in_flight(&id)?;
        let mut operation = Operation {
            id: id.clone(),
            subscription_id: self.config.subscription_id.clone(),
            command: command.into(),
            resource_group: group.into(),
            deployment_name: id.clone(),
            deployment_id,
            started_at: chrono::Utc::now().to_rfc3339(),
            status: "submitting".into(),
            detail: "Submission may be in flight; reconcile this deployment before retrying."
                .into(),
            target: None,
            inputs: Value::Null,
        };
        self.store
            .write(&format!("operations/{id}.json"), &operation)?;
        let path = self
            .store
            .root
            .join(format!("operations/{id}.template.json"));
        crate::store::atomic_write(&path, &serde_json::to_vec(template)?)?;
        let result = (|| -> Result<Value> {
            if command == "provision" {
                self.ensure_group(
                    group,
                    None,
                    template["resources"][0]["tags"]["TuxletContext"].as_str(),
                )?;
            }
            self.az.json(&[
                "deployment",
                "group",
                "create",
                "--name",
                &id,
                "--resource-group",
                group,
                "--template-file",
                path.to_str().context("Non-UTF8 deployment path")?,
                "--mode",
                "Incremental",
                "--no-wait",
            ])
        })();
        operation.status = if result.is_ok() { "running" } else { "unknown" }.into();
        operation.detail = "Use operations show/resume to inspect the actual ARM deployment; never resubmit blindly.".into();
        self.store
            .write(&format!("operations/{id}.json"), &operation)?;
        result.with_context(|| {
            format!(
                "Submission failed or was interrupted. Reconcile operation {id} before retrying."
            )
        })?;
        Ok(
            json!({"command":command,"status":"running","message":"Azure deployment submitted; completion has not been claimed.",
            "operationId":id,"deploymentId":operation.deployment_id}),
        )
    }

    pub fn operations(&self) -> Result<Vec<Operation>> {
        let path = self.store.root.join("operations");
        let mut operations: Vec<Operation> = match std::fs::read_dir(path) {
            Ok(entries) => entries
                .filter_map(|entry| match entry {
                    Ok(entry)
                        if entry.path().extension().is_some_and(|e| e == "json")
                            && !entry
                                .file_name()
                                .to_string_lossy()
                                .ends_with(".template.json") =>
                    {
                        Some(Ok(entry))
                    }
                    Ok(_) => None,
                    Err(error) => Some(Err(error)),
                })
                .map(|entry| Ok(serde_json::from_slice(&std::fs::read(entry?.path())?)?))
                .collect::<Result<Vec<Operation>>>(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(error.into()),
        }?;
        operations.retain(|operation| {
            operation
                .subscription_id
                .eq_ignore_ascii_case(&self.config.subscription_id)
        });
        operations.sort_by(|a, b| b.started_at.cmp(&a.started_at));
        Ok(operations)
    }

    /// Held by the process running an operation, so other commands can tell live work from an
    /// interrupted record. The OS releases it if that process exits.
    fn in_flight(&self, id: &str) -> Result<std::fs::File> {
        self.store
            .lock_resource(&format!("operation:{id}"), Duration::ZERO)?
            .context("Operation id collision; retry.")
    }

    pub fn operation(&self, id: &str, refresh: bool) -> Result<Operation> {
        crate::name(id)?;
        let mut op: Operation = self
            .store
            .read(&format!("operations/{id}.json"))?
            .context("Unknown operation")?;
        let _reconciling = if refresh {
            match self
                .store
                .lock_resource(&format!("operation:{id}"), Duration::ZERO)?
            {
                Some(lock) => Some(lock),
                // Another Tuxlet process is still running it; its own record is authoritative.
                None => return Ok(op),
            }
        } else {
            None
        };
        if !op
            .subscription_id
            .eq_ignore_ascii_case(&self.config.subscription_id)
        {
            bail!("Operation belongs to another deployment.");
        }
        if !op.deployment_id.is_empty()
            && !op
                .deployment_id
                .starts_with(&format!("/subscriptions/{}/", self.config.subscription_id))
        {
            bail!("Operation belongs to another deployment.");
        }
        if op.deployment_name.is_empty() {
            if refresh && op.status != "succeeded" {
                self.identity()?;
                let expected = match op.command.as_str() {
                    "start" => Some("running"),
                    "stop" => Some("deallocated"),
                    "delete" => Some("absent"),
                    _ => None,
                };
                if let (Some(expected), Some(target)) = (expected, op.target.as_deref()) {
                    self.config.validate_vm_id(target)?;
                    let inventory = self.az.json(&[
                        "vm",
                        "list",
                        "--resource-group",
                        &op.resource_group,
                        "--show-details",
                    ])?;
                    let vm = inventory
                        .as_array()
                        .context("Cannot reconcile VM inventory")?
                        .iter()
                        .find(|vm| {
                            vm["id"]
                                .as_str()
                                .is_some_and(|id| id.eq_ignore_ascii_case(target))
                        });
                    let observed = match vm {
                        Some(vm) => self.environment(vm)?["powerState"]
                            .as_str()
                            .unwrap_or("unknown")
                            .to_owned(),
                        None => "absent".into(),
                    };
                    if observed == expected {
                        op.status = "succeeded".into();
                        op.detail =
                            "Reconciled the requested final Azure state; no action was repeated."
                                .into();
                    } else {
                        op.status = "unknown".into();
                        op.detail = format!(
                            "Observed {observed}; desired {expected}. Inspect Azure before reissuing; no action was repeated."
                        );
                    }
                } else {
                    op.detail = "Interrupted synchronous action: inspect the recorded inputs and Azure before reissuing. A PID or local journal cannot prove completion; no mutation was repeated.".into();
                }
                self.store.write(&format!("operations/{id}.json"), &op)?;
            }
            return Ok(op);
        }
        if refresh {
            let deployment = self.az.json(&["deployment","group","show","--resource-group",&op.resource_group,"--name",&op.deployment_name])
                .context("Cannot reconcile deployment. It may not have been submitted, or access may be unavailable; no retry was performed.")?;
            let state = deployment["properties"]["provisioningState"]
                .as_str()
                .context("Missing deployment state")?;
            op.status = match state {
                "Succeeded" => "succeeded",
                "Failed" | "Canceled" => "failed",
                _ => "running",
            }
            .into();
            op.detail = serde_json::to_string(&deployment["properties"]["error"])?;
            self.store.write(&format!("operations/{id}.json"), &op)?;
        }
        Ok(op)
    }

    pub fn tracked(
        &self,
        command: &str,
        target: Option<&str>,
        inputs: Value,
        action: impl FnOnce() -> Result<Value>,
    ) -> Result<Value> {
        let id = format!("tux-{}", Uuid::new_v4().simple());
        let group = target
            .and_then(|id| id.split('/').nth(4))
            .unwrap_or(&self.config.shared_resource_group);
        let _in_flight = self.in_flight(&id)?;
        let mut operation = Operation {
            id: id.clone(),
            subscription_id: self.config.subscription_id.clone(),
            command: command.into(),
            resource_group: group.into(),
            deployment_name: String::new(),
            deployment_id: String::new(),
            started_at: chrono::Utc::now().to_rfc3339(),
            status: "running".into(),
            detail: "Azure action in flight. A process exit is not proof of completion.".into(),
            target: target.map(str::to_owned),
            inputs,
        };
        self.store
            .write(&format!("operations/{id}.json"), &operation)?;
        let result = action();
        operation.status = if result.is_ok() {
            "succeeded"
        } else {
            "unknown"
        }
        .into();
        operation.detail = match &result {
            Ok(_) => "The requested action confirmed completion.".into(),
            Err(error) => format!("{error:#}"),
        };
        self.store
            .write(&format!("operations/{id}.json"), &operation)?;
        let mut value = result.with_context(|| {
            format!("Operation {id} needs reconciliation; no automatic retry was made")
        })?;
        value["operationId"] = json!(id);
        Ok(value)
    }

    pub fn run_script(&self, id: &str, script: &str) -> Result<String> {
        self.config.validate_vm_id(id)?;
        let mut file = tempfile::NamedTempFile::new()?;
        use std::io::Write;
        file.write_all(script.as_bytes())?;
        let result = self.az.json(&[
            "vm",
            "run-command",
            "invoke",
            "--ids",
            id,
            "--command-id",
            "RunShellScript",
            "--scripts",
            &format!("@{}", file.path().display()),
        ])?;
        let values = result["value"]
            .as_array()
            .context("Run Command returned no result")?;
        let output = values
            .iter()
            .map(|v| v["message"].as_str().unwrap_or(""))
            .collect::<Vec<_>>()
            .join("\n");
        if !output.contains("TUX_COMMAND_OK") {
            bail!("Guest command did not confirm success: {output}");
        }
        Ok(output)
    }
}

pub fn path_text(path: &Path) -> Result<&str> {
    path.to_str()
        .context("Paths containing non-UTF8 characters are unsupported")
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Reject;
    impl Azure for Reject {
        fn json(&self, _: &[&str]) -> Result<Value> {
            bail!("offline test: no Azure call allowed")
        }
    }
    #[test]
    fn live_failures_never_return_a_placeholder_identity() {
        let runtime = Runtime {
            config: serde_json::from_str(include_str!("../../../config.example.json")).unwrap(),
            store: Store::new(tempfile::tempdir().unwrap().path().into()),
            az: Reject,
        };
        assert!(runtime.identity().is_err());
        assert!(runtime.list(Some("user")).is_err());
        assert!(runtime.limits().is_err());
        assert!(runtime.admit("tux-vm", "user").is_err());
        assert!(runtime.administrator().is_err());
    }
    #[test]
    fn refresh_leaves_operations_running_in_another_command_alone() {
        let temp = tempfile::tempdir().unwrap();
        let runtime = Runtime {
            config: serde_json::from_str(include_str!("../../../config.example.json")).unwrap(),
            store: Store::new(temp.path().into()),
            az: Reject,
        };
        let value = runtime
            .tracked("start", None, json!({}), || {
                let running = runtime.operations()?.remove(0);
                // Reconciling would call Azure (rejected here) and overwrite the live record.
                let seen = runtime.operation(&running.id, true)?;
                assert_eq!(seen.status, "running");
                Ok(json!({}))
            })
            .unwrap();
        let id = value["operationId"].as_str().unwrap();
        assert_eq!(runtime.operation(id, true).unwrap().status, "succeeded");
    }
    #[test]
    fn entra_commands_omit_subscription() {
        assert!(!subscription_scoped(&["ad", "signed-in-user", "show"]));
        assert!(subscription_scoped(&["account", "show"]));
        assert!(subscription_scoped(&["rest", "--method", "get"]));
    }
}
