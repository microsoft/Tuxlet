//! Static demo data. Nothing here touches the network, Azure, or the local machine.

use chrono::{DateTime, Utc};

use crate::model::{
    Connection, ConnectionKind, ConnectionStatus, Context, Environment, OperatingSystem, Operation,
    OperationStatus, PowerState, Recipe, ResolvedCreate, Timestamp,
};
use crate::operations::{deployment_step_label, deployment_steps};

pub const TEAM_SUBSCRIPTION: &str = "00000000-0000-0000-0000-000000000101";
pub const LAB_SUBSCRIPTION: &str = "00000000-0000-0000-0000-000000000202";
pub const DEMO_USER: &str = "you@contoso.example";
pub const DEMO_TENANT: &str = "contoso.example";

fn ts(value: &str) -> Timestamp {
    DateTime::parse_from_rfc3339(value)
        .expect("fixture timestamps are valid RFC 3339")
        .with_timezone(&Utc)
}

pub fn vm_id(subscription: &str, resource_group: &str, name: &str) -> String {
    format!(
        "/subscriptions/{subscription}/resourceGroups/{resource_group}/providers/Microsoft.Compute/virtualMachines/{name}"
    )
}

pub fn deployment_id(subscription: &str, resource_group: &str, name: &str) -> String {
    format!(
        "/subscriptions/{subscription}/resourceGroups/{resource_group}/providers/Microsoft.Resources/deployments/{name}"
    )
}

pub fn contexts() -> Vec<Context> {
    vec![
        Context {
            name: "team-dev".into(),
            subscription_id: TEAM_SUBSCRIPTION.into(),
            subscription_name: "Contoso Team Development".into(),
            resource_group: "tuxlet-dieter".into(),
            region: "westus3".into(),
            provisioned: true,
            active: true,
        },
        Context {
            name: "personal-lab".into(),
            subscription_id: LAB_SUBSCRIPTION.into(),
            subscription_name: "Personal Engineering Lab".into(),
            resource_group: "tuxlet-lab".into(),
            region: "eastus".into(),
            provisioned: false,
            active: false,
        },
    ]
}

pub fn recipes() -> Vec<Recipe> {
    let strings = |values: &[&str]| {
        values
            .iter()
            .map(|value| (*value).to_owned())
            .collect::<Vec<_>>()
    };
    vec![
        Recipe {
            id: "ubuntu-dev".into(),
            display_name: "Ubuntu 24.04 Developer".into(),
            description: "General Linux development with common build tools.".into(),
            operating_system: OperatingSystem::Linux,
            default_size: "Standard_D16s_v5".into(),
            sizes: strings(&["Standard_D8s_v5", "Standard_D16s_v5", "Standard_D32s_v5"]),
            regions: strings(&["westus3", "eastus", "northeurope"]),
        },
        Recipe {
            id: "azure-linux-kernel".into(),
            display_name: "Azure Linux Kernel Lab".into(),
            description: "Kernel and systems development environment.".into(),
            operating_system: OperatingSystem::Linux,
            default_size: "Standard_D32s_v5".into(),
            sizes: strings(&["Standard_D16s_v5", "Standard_D32s_v5"]),
            regions: strings(&["westus3", "eastus"]),
        },
        Recipe {
            id: "windows-dev".into(),
            display_name: "Windows 11 Developer".into(),
            description: "Windows desktop development environment.".into(),
            operating_system: OperatingSystem::Windows,
            default_size: "Standard_D16s_v5".into(),
            sizes: strings(&["Standard_D16s_v5", "Standard_D32s_v5"]),
            regions: strings(&["westus3"]),
        },
    ]
}

#[allow(clippy::too_many_arguments)]
fn environment(
    resource_group: &str,
    name: &str,
    context: Option<&str>,
    recipe: Option<&str>,
    vm_size: &str,
    power_state: PowerState,
    created_at: &str,
    expires_at: Option<&str>,
    owner: &str,
) -> Environment {
    Environment {
        id: vm_id(TEAM_SUBSCRIPTION, resource_group, name),
        name: name.into(),
        context: context.map(Into::into),
        resource_group: resource_group.into(),
        region: "westus3".into(),
        recipe: recipe.map(Into::into),
        vm_size: vm_size.into(),
        power_state,
        created_at: ts(created_at),
        expires_at: expires_at.map(ts),
        owner: owner.into(),
    }
}

pub fn environments() -> Vec<Environment> {
    vec![
        environment(
            "tuxlet-dieter",
            "tux-linux-main",
            Some("team-dev"),
            Some("ubuntu-dev"),
            "Standard_D16s_v5",
            PowerState::Running,
            "2026-09-18T16:42:00Z",
            Some("2026-10-18T16:42:00Z"),
            DEMO_USER,
        ),
        environment(
            "tuxlet-dieter",
            "tux-kernel-lab",
            Some("team-dev"),
            Some("azure-linux-kernel"),
            "Standard_D32s_v5",
            PowerState::Deallocated,
            "2026-09-12T19:05:00Z",
            Some("2026-10-12T19:05:00Z"),
            DEMO_USER,
        ),
        environment(
            "tuxlet-teammate",
            "tux-teammate",
            Some("team-dev"),
            Some("ubuntu-dev"),
            "Standard_D8s_v5",
            PowerState::Running,
            "2026-09-20T12:00:00Z",
            Some("2026-10-20T12:00:00Z"),
            "teammate@contoso.example",
        ),
        environment(
            "build-infra",
            "build-runner",
            None,
            None,
            "Standard_D8s_v5",
            PowerState::Running,
            "2026-09-01T12:00:00Z",
            None,
            "build-team@contoso.example",
        ),
    ]
}

fn create_operation(
    id: &str,
    target: &str,
    status: OperationStatus,
    started_at: &str,
    progress: u8,
    failure: Option<(usize, &str)>,
    request: ResolvedCreate,
) -> Operation {
    let deployment = format!(
        "tuxlet-create-{target}-{}",
        started_at[..10].replace('-', "")
    );
    let steps = deployment_steps(progress, failure);
    let current_step = match (status, failure) {
        (OperationStatus::Succeeded, _) => "Deployment completed".to_owned(),
        (_, Some((index, _))) => format!("{} failed", deployment_step_label(index)),
        _ => crate::operations::running_step_text(progress),
    };
    Operation {
        id: id.into(),
        command: "create".into(),
        target: Some(target.into()),
        status,
        started_at: ts(started_at),
        detail: match status {
            OperationStatus::Running => "Static example of an Azure deployment in progress.",
            OperationStatus::Succeeded => "Static example of a completed create operation.",
            OperationStatus::Interrupted => "Static interrupted-operation example for recovery UI.",
        }
        .into(),
        progress: Some(progress),
        current_step: Some(current_step),
        deployment_id: Some(deployment_id(
            TEAM_SUBSCRIPTION,
            "tuxlet-dieter",
            &deployment,
        )),
        deployment_name: Some(deployment),
        steps,
        request: (status != OperationStatus::Succeeded).then_some(request),
    }
}

pub fn operations() -> Vec<Operation> {
    let request = |name: &str, recipe: &str, vm_size: &str| ResolvedCreate {
        name: name.into(),
        recipe: recipe.into(),
        context: "team-dev".into(),
        region: "westus3".into(),
        vm_size: vm_size.into(),
    };
    vec![
        create_operation(
            "op-create-4512",
            "tux-ai-lab",
            OperationStatus::Running,
            "2026-09-23T21:42:00Z",
            48,
            None,
            request("tux-ai-lab", "ubuntu-dev", "Standard_D16s_v5"),
        ),
        create_operation(
            "op-create-1042",
            "tux-linux-main",
            OperationStatus::Succeeded,
            "2026-09-18T16:40:00Z",
            100,
            None,
            request("tux-linux-main", "ubuntu-dev", "Standard_D16s_v5"),
        ),
        Operation {
            id: "op-connect-2190".into(),
            command: "connect".into(),
            target: Some("tux-linux-main".into()),
            status: OperationStatus::Succeeded,
            started_at: ts("2026-09-22T18:03:00Z"),
            detail: "Static example of a prepared connection.".into(),
            progress: None,
            current_step: None,
            deployment_name: None,
            deployment_id: None,
            steps: Vec::new(),
            request: None,
        },
        create_operation(
            "op-create-2381",
            "tux-perf-lab",
            OperationStatus::Interrupted,
            "2026-09-22T19:14:00Z",
            78,
            Some((6, "VM size unavailable in westus3")),
            request("tux-perf-lab", "azure-linux-kernel", "Standard_D32s_v5"),
        ),
    ]
}

pub fn connections() -> Vec<Connection> {
    vec![Connection {
        id: "conn-52190".into(),
        environment: "tux-linux-main".into(),
        kind: ConnectionKind::Ssh,
        local_port: 52190,
        editor: Some("vscode".into()),
        status: ConnectionStatus::Ready,
        created_at: ts("2026-09-22T18:03:00Z"),
    }]
}
