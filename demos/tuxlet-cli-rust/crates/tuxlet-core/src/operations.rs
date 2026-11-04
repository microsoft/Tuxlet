//! Simulated deployment progress for long-running operations such as `create`.

use crate::model::{Operation, OperationStatus, OperationStep, StepStatus};

struct StepSpec {
    label: &'static str,
    resource_type: &'static str,
    running: &'static str,
    done: &'static str,
}

const STEPS: [StepSpec; 8] = [
    StepSpec {
        label: "Resource group",
        resource_type: "Microsoft.Resources/resourceGroups",
        running: "Creating resource group",
        done: "Ready",
    },
    StepSpec {
        label: "Virtual network",
        resource_type: "Microsoft.Network/virtualNetworks",
        running: "Deploying virtual network",
        done: "Provisioned",
    },
    StepSpec {
        label: "Bastion public IP",
        resource_type: "Microsoft.Network/publicIPAddresses",
        running: "Allocating Bastion public IP",
        done: "Provisioned",
    },
    StepSpec {
        label: "Azure Bastion",
        resource_type: "Microsoft.Network/bastionHosts",
        running: "Deploying Azure Bastion",
        done: "Provisioned",
    },
    StepSpec {
        label: "Network interface",
        resource_type: "Microsoft.Network/networkInterfaces",
        running: "Creating network interface",
        done: "Provisioned",
    },
    StepSpec {
        label: "OS disk",
        resource_type: "Microsoft.Compute/disks",
        running: "Creating OS disk",
        done: "Provisioned",
    },
    StepSpec {
        label: "Developer VM",
        resource_type: "Microsoft.Compute/virtualMachines",
        running: "Deploying developer VM",
        done: "Running",
    },
    StepSpec {
        label: "User access",
        resource_type: "Microsoft.Authorization/roleAssignments",
        running: "Assigning user access",
        done: "Configured",
    },
];

fn completed_steps(progress: u8) -> usize {
    (usize::from(progress.min(100)) * STEPS.len() / 100).min(STEPS.len())
}

pub(crate) fn deployment_step_label(index: usize) -> &'static str {
    STEPS[index.min(STEPS.len() - 1)].label
}

pub(crate) fn running_step_text(progress: u8) -> String {
    STEPS[completed_steps(progress).min(STEPS.len() - 1)]
        .running
        .to_owned()
}

fn step(index: usize, status: StepStatus, detail: &str) -> OperationStep {
    OperationStep {
        label: STEPS[index].label.to_owned(),
        resource_type: STEPS[index].resource_type.to_owned(),
        status,
        detail: detail.to_owned(),
    }
}

/// Steps for a deployment at `progress` percent, or stopped at `failure` (step index, reason).
pub(crate) fn deployment_steps(progress: u8, failure: Option<(usize, &str)>) -> Vec<OperationStep> {
    let done = failure.map_or_else(|| completed_steps(progress), |(index, _)| index);
    (0..STEPS.len())
        .map(|index| match (index.cmp(&done), failure) {
            (std::cmp::Ordering::Less, _) => step(index, StepStatus::Succeeded, STEPS[index].done),
            (std::cmp::Ordering::Equal, Some((_, reason))) => {
                step(index, StepStatus::Failed, reason)
            }
            (std::cmp::Ordering::Equal, None) => step(index, StepStatus::Running, "Provisioning"),
            (std::cmp::Ordering::Greater, Some(_)) => {
                step(index, StepStatus::Pending, "Not started")
            }
            (std::cmp::Ordering::Greater, None) => step(index, StepStatus::Pending, "Waiting"),
        })
        .collect()
}

/// Percent added to a running operation on each simulated tick.
pub const PROGRESS_PER_TICK: u8 = 4;

impl Operation {
    pub(crate) fn begin(&mut self) {
        self.status = OperationStatus::Running;
        self.sync_steps();
    }

    /// Advances a running operation; returns true when anything changed.
    pub(crate) fn advance(&mut self, delta: u8) -> bool {
        if self.status != OperationStatus::Running {
            return false;
        }
        let progress = self.progress.unwrap_or(0).saturating_add(delta).min(100);
        self.progress = Some(progress);
        self.sync_steps();
        if progress == 100 {
            self.status = OperationStatus::Succeeded;
            self.current_step = Some("Deployment completed".to_owned());
        }
        true
    }

    fn sync_steps(&mut self) {
        let progress = self.progress.unwrap_or(0);
        self.steps = deployment_steps(progress, None);
        self.current_step = Some(running_step_text(progress));
    }
}
