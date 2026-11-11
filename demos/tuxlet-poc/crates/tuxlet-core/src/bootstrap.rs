use std::{
    fs,
    path::Path,
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{
    azure::{Azure, Runtime, path_text},
    store::atomic_write,
    string,
};

const PROVIDERS: &[&str] = &[
    "Microsoft.App",
    "Microsoft.ContainerRegistry",
    "Microsoft.ManagedIdentity",
    "Microsoft.Network",
    "Microsoft.Compute",
];
const ACTIONS: &[&str] = &[
    "Microsoft.Resources/subscriptions/resourceGroups/read",
    "Microsoft.Resources/subscriptions/resourceGroups/write",
    "Microsoft.Resources/subscriptions/resources/read",
    "Microsoft.Resources/subscriptions/providers/register/action",
    "Microsoft.Resources/deployments/write",
    "Microsoft.Resources/deployments/read",
    "Microsoft.Resources/deployments/operations/read",
    "Microsoft.ContainerRegistry/registries/read",
    "Microsoft.ContainerRegistry/registries/write",
    "Microsoft.ContainerRegistry/registries/listBuildSourceUploadUrl/action",
    "Microsoft.ContainerRegistry/registries/scheduleRun/action",
    "Microsoft.ContainerRegistry/registries/runs/read",
    "Microsoft.ManagedIdentity/userAssignedIdentities/read",
    "Microsoft.ManagedIdentity/userAssignedIdentities/write",
    "Microsoft.ManagedIdentity/userAssignedIdentities/assign/action",
    "Microsoft.Authorization/roleAssignments/read",
    "Microsoft.Authorization/roleAssignments/write",
    "Microsoft.App/managedEnvironments/read",
    "Microsoft.App/managedEnvironments/write",
    "Microsoft.App/managedEnvironments/join/action",
    "Microsoft.App/containerApps/read",
    "Microsoft.App/containerApps/write",
];

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Permission {
    actions: Vec<String>,
    #[serde(default)]
    not_actions: Vec<String>,
}

fn matches(pattern: &str, action: &str) -> bool {
    let pattern = pattern.to_ascii_lowercase();
    let action = action.to_ascii_lowercase();
    let mut previous = vec![false; action.len() + 1];
    previous[0] = true;
    for p in pattern.bytes() {
        let mut next = vec![false; action.len() + 1];
        next[0] = p == b'*' && previous[0];
        for (i, c) in action.bytes().enumerate() {
            next[i + 1] = if p == b'*' {
                previous[i + 1] || next[i]
            } else {
                previous[i] && (p == b'?' || p == c)
            };
        }
        previous = next;
    }
    previous[action.len()]
}

fn permissions(document: &Value) -> Result<Vec<Permission>> {
    if document
        .get("nextLink")
        .is_some_and(|v| !v.is_null() && v != "")
    {
        bail!("Subscription permissions are paginated or incomplete.");
    }
    serde_json::from_value(document["value"].clone())
        .context("Invalid subscription permission response")
}

fn granted(permissions: &[Permission], action: &str) -> bool {
    permissions.iter().any(|p| {
        p.actions.iter().any(|a| matches(a, action))
            && !p.not_actions.iter().any(|a| matches(a, action))
    })
}

/// Whether an ARM permissions document grants `action`. Incomplete documents are errors.
pub fn allows(document: &Value, action: &str) -> Result<bool> {
    Ok(granted(&permissions(document)?, action))
}

fn check_permissions(document: Value) -> Result<()> {
    let permissions = permissions(&document)
        .context("Bootstrap was not authorized; no resources were changed")?;
    for action in ACTIONS {
        if !granted(&permissions, action) {
            bail!(
                "Bootstrap requires subscription permission {action}. No resources were changed."
            );
        }
    }
    Ok(())
}

pub fn registry_name(subscription: &str) -> String {
    format!(
        "tux{}",
        &Uuid::new_v5(
            &Uuid::NAMESPACE_URL,
            subscription.to_ascii_lowercase().as_bytes()
        )
        .simple()
        .to_string()[..24]
    )
}

fn validate_source(source: &Path) -> Result<()> {
    for file in [
        "Dockerfile",
        "admin/global.json",
        "admin/nuget.config",
        "admin/Directory.Build.props",
        "admin/Directory.Packages.props",
        "admin/src/Tuxlet.Admin/Tuxlet.Admin.csproj",
        "admin/src/Tuxlet.Admin.Core/Tuxlet.Admin.Core.fsproj",
    ] {
        if !source.join(file).is_file() {
            bail!("Bootstrap --source must be the PoC directory; missing {file}.");
        }
    }
    Ok(())
}

fn check_ownership<A: Azure>(runtime: &Runtime<A>) -> Result<bool> {
    let group = &runtime.config.bootstrap_resource_group;
    let exists = runtime
        .az
        .json(&["group", "exists", "--name", group])?
        .as_bool()
        .context("Invalid bootstrap group existence response")?;
    if exists {
        let current = runtime.az.json(&["group", "show", "--name", group])?;
        if current["tags"]["TuxletDeployment"] != runtime.config.shared_resource_group {
            bail!(
                "Bootstrap group already exists without matching Tuxlet ownership; refusing to adopt it."
            );
        }
        let resources = runtime
            .az
            .json(&["resource", "list", "--resource-group", group])?;
        for resource in resources
            .as_array()
            .context("Invalid bootstrap resource inventory")?
        {
            if resource["tags"]["TuxletDeployment"] != runtime.config.shared_resource_group {
                bail!(
                    "Bootstrap group contains unowned resources; inspect {} before continuing.",
                    string(resource, "id")?
                );
            }
        }
    }
    Ok(exists)
}

pub fn plan<A: Azure>(runtime: &Runtime<A>, client_id: &str, source: &Path) -> Result<Value> {
    Uuid::parse_str(client_id).context("--api-client-id must be a GUID")?;
    validate_source(source)?;
    runtime.identity()?;
    check_permissions(runtime.az.json(&["rest", "--method", "get", "--url", &format!(
        "https://management.azure.com/subscriptions/{}/providers/Microsoft.Authorization/permissions?api-version=2022-04-01",
        runtime.config.subscription_id)])?)?;
    let app = runtime.az.json(&["ad", "app", "show", "--id", client_id])
        .context("An existing Entra API app and tenant consent are required; subscription ownership does not grant tenant administration")?;
    if !string(&app, "appId")?.eq_ignore_ascii_case(client_id)
        || app["signInAudience"] != "AzureADMyOrg"
        || app["api"]["requestedAccessTokenVersion"] != 2
        || !app["identifierUris"]
            .as_array()
            .is_some_and(|uris| uris.contains(&json!(format!("api://{client_id}"))))
        || !app["api"]["oauth2PermissionScopes"]
            .as_array()
            .is_some_and(|scopes| {
                scopes
                    .iter()
                    .any(|s| s["value"] == "user_impersonation" && s["isEnabled"] == true)
            })
    {
        bail!(
            "Entra app must be single-tenant, accept v2 tokens, and expose api://CLIENT_ID with enabled user_impersonation scope. Obtain tenant consent separately."
        );
    }
    check_ownership(runtime)?;
    Ok(json!({"command":"bootstrap","status":"dry-run",
        "message":"Create or reconcile protected subscription infrastructure. ARM enforces permissions; Entra consent remains a separate prerequisite.",
        "subscriptionId":runtime.config.subscription_id,"resourceGroup":runtime.config.bootstrap_resource_group,
        "registry":registry_name(&runtime.config.subscription_id),"apiClientId":client_id,
        "consequences":["Register resource providers","Create tagged bootstrap RG, private Basic ACR, and registry-scoped AcrPull identity",
            "Upload only Dockerfile and .NET build inputs to ACR; build a uniquely tagged service image",
            "Deploy a single-replica Container Apps HTTPS API with private registry pulls and a tuxlet-admin-api identity that can read the bootstrap RG",
            "Save the admin endpoint and API identity in the selected CLI config; onboarding grants that identity VM read and run-command rights on each user RG",
            "Retain bootstrap resources on unprovision"]}))
}

// Stage an allowlisted build context, never the caller's whole checkout or local settings.
fn stage(source: &Path, destination: &Path) -> Result<()> {
    if fs::symlink_metadata(source.join("admin"))?
        .file_type()
        .is_symlink()
    {
        bail!("Refusing linked admin build directory.");
    }
    for file in [
        "Dockerfile",
        "admin/global.json",
        "admin/nuget.config",
        "admin/Directory.Build.props",
        "admin/Directory.Packages.props",
    ] {
        copy_file(&source.join(file), &destination.join(file))?;
    }
    copy_sources(
        &source.join("admin").join("src"),
        &destination.join("admin").join("src"),
    )
}

fn copy_file(source: &Path, destination: &Path) -> Result<()> {
    if fs::symlink_metadata(source)?.file_type().is_symlink() {
        bail!("Refusing linked build input {}", source.display());
    }
    fs::create_dir_all(destination.parent().context("Missing build directory")?)?;
    fs::copy(source, destination)?;
    Ok(())
}

fn copy_sources(source: &Path, destination: &Path) -> Result<()> {
    if fs::symlink_metadata(source)?.file_type().is_symlink() {
        bail!("Refusing linked source directory {}", source.display());
    }
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let name = entry.file_name();
        let text = name.to_string_lossy();
        if text.starts_with('.') || matches!(text.as_ref(), "bin" | "obj") {
            continue;
        }
        if entry.file_type()?.is_dir() {
            copy_sources(&entry.path(), &destination.join(&name))?;
        } else if text == "packages.lock.json"
            || entry
                .path()
                .extension()
                .is_some_and(|e| matches!(e.to_str(), Some("cs" | "fs" | "csproj" | "fsproj")))
        {
            copy_file(&entry.path(), &destination.join(&name))?;
        }
    }
    Ok(())
}

fn deploy<A: Azure>(
    runtime: &Runtime<A>,
    name: &str,
    template: &str,
    parameters: &[String],
) -> Result<Value> {
    let path = runtime
        .store
        .root
        .join("bootstrap")
        .join(format!("{name}.bicep"));
    atomic_write(&path, template.as_bytes())?;
    let mut args = vec![
        "deployment",
        "group",
        "create",
        "--resource-group",
        &runtime.config.bootstrap_resource_group,
        "--name",
        name,
        "--template-file",
        path_text(&path)?,
        "--mode",
        "Incremental",
        "--parameters",
    ];
    args.extend(parameters.iter().map(String::as_str));
    let result = runtime.az.json(&args)?;
    if result["properties"]["provisioningState"] != "Succeeded" {
        bail!(
            "Bootstrap deployment {name} has not succeeded; inspect its Azure deployment before retrying."
        );
    }
    Ok(result["properties"]["outputs"].clone())
}

pub fn execute<A: Azure>(runtime: &Runtime<A>, client_id: &str, source: &Path) -> Result<Value> {
    plan(runtime, client_id, source)?;
    let context = tempfile::tempdir()?;
    stage(source, context.path())?;
    for provider in PROVIDERS {
        runtime
            .az
            .json(&["provider", "register", "--namespace", provider, "--wait"])?;
    }
    if !check_ownership(runtime)? {
        runtime.az.json(&[
            "group",
            "create",
            "--name",
            &runtime.config.bootstrap_resource_group,
            "--location",
            &runtime.config.region,
            "--tags",
            &format!("TuxletDeployment={}", runtime.config.shared_resource_group),
        ])?;
    }
    let registry = registry_name(&runtime.config.subscription_id);
    let outputs = deploy(
        runtime,
        "tuxlet-registry",
        include_str!("../../../infra/registry.bicep"),
        &[
            format!("registryName={registry}"),
            format!("location={}", runtime.config.region),
            format!("deploymentTag={}", runtime.config.shared_resource_group),
        ],
    )?;
    let server = string(&outputs["registryServer"], "value")?;
    if server != format!("{registry}.azurecr.io") {
        bail!("Unexpected registry server; no source was uploaded.");
    }
    let identity = string(&outputs["pullIdentityId"], "value")?;
    let expected_identity = format!(
        "{}/providers/Microsoft.ManagedIdentity/userAssignedIdentities/tuxlet-admin-pull",
        runtime
            .config
            .group_id(&runtime.config.bootstrap_resource_group)
    );
    if !identity.eq_ignore_ascii_case(&expected_identity) {
        bail!("Unexpected registry pull identity.");
    }
    let tag = format!("tuxlet-admin:{}", Uuid::new_v4().simple());
    let run = runtime.az.json(&[
        "acr",
        "build",
        "--registry",
        &registry,
        "--image",
        &tag,
        "--platform",
        "linux/amd64",
        "--file",
        path_text(&context.path().join("Dockerfile"))?,
        "--no-logs",
        "--no-wait",
        path_text(context.path())?,
    ])?;
    let run_id = string(&run, "runId")?;
    runtime.store.write(
        "bootstrap/build.json",
        &json!({"registry":registry,"runId":run_id,"image":tag}),
    )?;
    let deadline = Instant::now() + Duration::from_secs(1800);
    loop {
        let state = runtime.az.json(&[
            "acr",
            "task",
            "show-run",
            "--registry",
            &registry,
            "--run-id",
            run_id,
        ])?;
        match string(&state, "status")? {
            "Succeeded" => break,
            "Queued" | "Started" | "Running" if Instant::now() < deadline => {
                thread::sleep(Duration::from_secs(5))
            }
            status => bail!(
                "ACR build {run_id} status {status} (or wait timed out). Inspect `az acr task logs`; no API deployment was attempted."
            ),
        }
    }
    let image = format!("{server}/{tag}");
    let outputs = deploy(
        runtime,
        "tuxlet-admin",
        include_str!("../../../infra/bootstrap.bicep"),
        &[
            format!("containerImage={image}"),
            format!("tenantId={}", runtime.config.tenant_id),
            format!("subscriptionId={}", runtime.config.subscription_id),
            format!("apiAudience={client_id}"),
            format!("registryServer={server}"),
            format!("pullIdentityId={identity}"),
            format!("deploymentTag={}", runtime.config.shared_resource_group),
            format!("location={}", runtime.config.region),
        ],
    )?;
    let url = string(&outputs["adminUrl"], "value")?;
    crate::config::https(url)?;
    let principal = string(&outputs["apiPrincipalId"], "value")?;
    Uuid::parse_str(principal).context("Bootstrap returned an invalid API principal ID")?;
    Ok(
        json!({"command":"bootstrap","status":"succeeded","adminUrl":url,"apiPrincipalId":principal,"image":image,
        "message":"Bootstrap deployed. Entra consent and authenticated API access must be verified before provisioning.",
        "resourceGroup":runtime.config.bootstrap_resource_group,"registry":registry}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permissions_fail_closed_and_respect_per_grant_exclusions() {
        assert!(check_permissions(json!({"value":[{"actions":["*"]}]})).is_ok());
        for doc in [
            json!({"value":[{"actions":["*/read"]}]}),
            json!({"value":[{"actions":["*"],"notActions":["Microsoft.Authorization/*/write"]}]}),
            json!({"value":[{"actions":["*"],"notActions":null}]}),
            json!({"value":[{"actions":"*"}]}),
            json!({"value":[{"actions":["*"]}],"nextLink":"next"}),
            json!({"value":[]}),
            json!({}),
        ] {
            assert!(check_permissions(doc).is_err());
        }
        assert!(
            check_permissions(json!({"value":[
            {"actions":["*"],"notActions":["Microsoft.Authorization/*/write"]},
            {"actions":["Microsoft.Authorization/roleAssignments/write"]}]}))
            .is_ok()
        );
    }

    #[test]
    fn allows_respects_exclusions_and_rejects_incomplete_documents() {
        let doc =
            json!({"value":[{"actions":["*"],"notActions":["Microsoft.Authorization/*/write"]}]});
        assert!(allows(&doc, "Microsoft.Resources/tags/write").unwrap());
        assert!(!allows(&doc, "Microsoft.Authorization/roleAssignments/write").unwrap());
        assert!(allows(&json!({"value":[]}), "x/read").is_ok_and(|v| !v));
        assert!(allows(&json!({"value":[],"nextLink":"next"}), "x/read").is_err());
    }

    #[test]
    fn wildcard_matching_is_case_insensitive_and_anchored() {
        assert!(matches(
            "microsoft.*/*/READ",
            "Microsoft.App/containerApps/read"
        ));
        assert!(matches("a?c", "aBc"));
        assert!(!matches("*/read", "Microsoft.App/containerApps/write"));
        assert!(!matches("read", "prefix/read"));
    }

    #[test]
    fn upload_context_excludes_settings_outputs_and_unrelated_files() {
        let source = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        for file in [
            "Dockerfile",
            "admin/global.json",
            "admin/nuget.config",
            "admin/Directory.Build.props",
            "admin/Directory.Packages.props",
            "admin/src/Api/Api.csproj",
            "admin/src/Api/Program.cs",
            "admin/src/Api/packages.lock.json",
            "admin/src/Api/secret.json",
            "admin/src/Api/bin/Secret.cs",
            ".local/settings.json",
            "config.json",
        ] {
            let path = source.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "test").unwrap();
        }
        stage(source.path(), destination.path()).unwrap();
        assert!(
            destination
                .path()
                .join("admin/src/Api/Program.cs")
                .is_file()
        );
        assert!(
            destination
                .path()
                .join("admin/src/Api/packages.lock.json")
                .is_file()
        );
        for file in [
            "admin/src/Api/secret.json",
            "admin/src/Api/bin/Secret.cs",
            ".local",
            "config.json",
        ] {
            assert!(!destination.path().join(file).exists());
        }
    }
}
