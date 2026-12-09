---
status: proposed
date: 2026-12-09
deciders: Tuxlet dev team
---

# Run subscription-local maintenance in Azure Automation

## Context and Problem Statement

The [M1 operator workstream](../internal/roadmap/tdcv2-milestone-1.md#65-operator-without-the-laptop)
needs scheduled maintenance that continues without a developer client. The initial action is
Linux patching of owned, enabled VMs, with kernel packages excluded and reboots held during
interactive SSH sessions.

The speedrun explored an unattended PowerShell operator. We need an explicit decision before
bringing that implementation to main for an initial integration trial. This decision covers
maintenance only, not VM provisioning or durable setup.

## Decision Drivers

- Keep execution, identity, coordination state and audit records in the hosting subscription.
- Use an Azure-native patching service rather than implement distribution-specific patching.
- Control reboots separately so an unreadable or active SSH session holds the reboot.
- Exercise the operator without first choosing the client or setup-service architecture.

## Considered Options

- Azure Automation with a PowerShell runbook orchestrating Update Manager operations.
- Azure Functions with a timer trigger and a separately packaged orchestration service.
- Update Manager maintenance configurations without a custom operator.
- Client-driven maintenance.

## Decision Outcome

**Proposed choice:** Azure Automation with a PowerShell 7.4 runbook, a dedicated
user-assigned managed identity, and Bicep deployment of the operator's supporting resources.

An hourly tick verifies the plan and checks whether maintenance is due. Update Manager's
on-demand APIs install the selected updates with `NeverReboot` and fixed kernel exclusions.
The operator then assesses the VM. If a reboot is required, a Run Command checks interactive
SSH sessions immediately before a controlled restart. An open or unknown session state holds
the reboot. This check is not atomic with the restart and does not protect detached or
non-interactive work.

Automation supplies scheduling and a managed runtime without a developer laptop. Functions
remains an alternative, but would introduce a different hosting and packaging path.
Maintenance configurations alone do not provide this operator's session-aware reboot hold
and plan-verification flow. Client-driven execution cannot meet the unattended requirement.

### Boundaries

- The operator maintains existing VMs. The Tuxlet CLI owns VM creation and lifecycle actions.
- Provisioning must supply ownership and setup-completion metadata and avoid independent
  patching that would invalidate the maintenance policy. The operator does not implement setup.
- This does not select a language for the CLI or move client lifecycle operations into a
  service. The [client stack](2026-12-08-client-stack.md) and
  [client lifecycle](2026-12-08-client-azure-lifecycle.md) proposals remain separate decisions.
- [Plan trust](2026-12-09-maintenance-plan-trust.md) and
  [maintenance state and identity](2026-12-09-maintenance-state-and-identity.md)
  have separate decision records.

### Shared-core exception requiring human approval

Principle III of the [Spec Kit constitution](../../.specify/memory/constitution.md)
requires all behavior to live in the shared core and be exposed through the CLI. This
proposal deliberately places maintenance orchestration in a server-side PowerShell module.
Versioned plan and record contracts do not, by themselves, satisfy that principle.

The proposed exception applies only to the maintenance operator's initial integration trial.
It does not permit business logic in the VS Code extension or establish a second client core.
Revisit the exception at the M1 exit decision or before expanding beyond this trial,
whichever comes first.

Acceptance requires a named Tuxlet Team approver to explicitly approve this exception and
its boundary, or require reconciliation with the constitution before implementation approval.
This proposed ADR does not amend the constitution or claim that approval has occurred.

### Consequences and validation

The operator adds a separately packaged component, Azure permissions and an operating owner.
Automation package imports, VM-agent behavior and patch-service behavior need live validation.
Keep scheduling inactive until dependencies and a controlled manual run are verified.

For the first trial, use a small number of disposable VMs, keep the plan and window fixed
during a run, and inspect interrupted or hung jobs before another job can act. Existing
recovery gaps are not accepted as production guarantees.

Approval of the architecture is not deployment authorization or M1 acceptance. Controlled
live evidence and cleanup remain required by the
[M1 exit criteria](../internal/roadmap/tdcv2-milestone-1.md#5-exit-criteria).

## Supporting Evidence

The [speedrun research, R1-R5](https://github.com/microsoft/Tuxlet/blob/d0da63fb2b358cab86f96704e431ad7def69a388/specs/001-insub-maintenance-operator/research.md)
records the experiment's options and rationale. It is supporting evidence, not an accepted
decision or proof that the Azure path works.
