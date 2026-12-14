---
status: proposed
date: 2026-12-14
deciders: Tuxlet dev team
---

# Distribute maintenance runbook releases without standing fleet access

## Context and Problem Statement

Existing subscriptions need maintenance-code updates without a developer laptop.
The [source review](https://github.com/microsoft/Tuxlet/pull/27#discussion_r4877104680)
identified centralized deployment and a subscription-local updater as alternatives.
Neither was accepted. This ADR addresses that choice for
[#30](https://github.com/microsoft/Tuxlet/issues/30), under
[#28](https://github.com/microsoft/Tuxlet/issues/28).

The [execution proposal](2026-12-09-maintenance-operator-execution.md) uses Azure
Automation for scheduling and job management. This ADR preserves that direction;
it does not replace maintenance execution, change reboot policy, or approve the
other maintenance ADRs. Azure-native job management does not select cloud-sandbox
execution; worker packaging and job targeting depend on the open network decision.

## Decision Drivers

- Reach existing subscriptions without platform standing access or shared secrets.
- Let each subscription administrator control which code can execute locally.
- Make incomplete deployment, drift and unavailable evidence visible.
- Recover without replaying maintenance actions or losing local audit records.
- Keep Azure-native scheduling and job management rather than build a fleet scheduler.

## Considered Options

### Centralized deployment pipeline

A release pipeline authenticates to each enrolled subscription and imports,
configures and publishes the selected runbook release. The administrator grants
and can revoke that access. Pipeline credentials should be short-lived and scoped
per subscription; short-lived tokens alone do not eliminate standing access if
the pipeline can obtain them at any time.

This reuses deployment tooling and gives a release owner direct control over
rollout waves. However, unattended access to many subscriptions concentrates
deployment authority and increases the impact of a compromised pipeline.
A permanently authorized fleet identity conflicts with
[constitution principle II](../../.specify/memory/constitution.md#ii-subscription-boundary-and-least-privilege).
A variant using separately approved, time-bound grants avoids standing access,
but needs grant acquisition, expiry and recovery for each rollout. It must not
silently assume a platform-only role or automatic customer consent.

### Subscription-local updater

An administrator bootstraps a local updater, its identity and trusted release
configuration. An Azure-native scheduled job checks the locally approved desired
release and applies it in that subscription only. A central publisher distributes
release artifacts, not Azure deployment credentials.

This preserves local revocation and contains Azure write authority within each
subscription. It adds a privileged component with its own packaging, health,
compatibility and recovery needs. Publisher compromise can still affect every
subscription that approves a malicious release. Local execution is not an
independent code review or proof of artifact authenticity.

## Decision Outcome

**Proposed choice:** a subscription-local updater consuming explicit,
administrator-approved immutable releases. Prefer this over a permanently
authorized central pipeline because it avoids platform standing write access.
The team must approve or reject this recommendation; no human outcome is recorded.

The following sections describe proposed behavior, not implemented guarantees.
The updater's language and host packaging remain subject to design review.
Do not extend the execution ADR's proposed PowerShell shared-core exception to
the updater by implication. Implementation must satisfy constitution principle III
or obtain a separately approved, bounded exception.

### Trust and identity boundaries

- **Publisher:** publishes immutable runbook bytes, dependency versions and release
  metadata from public-ready infrastructure. It has no deployment role in enrolled
  subscriptions. A release manifest identifies its commit, content digests,
  runtime, dependencies and supported configuration/state-contract versions.
- **Subscription administrator:** approves the artifact source and exact release
  manifest digest through local configuration. A mutable `latest` tag, channel or
  maintenance-plan tag is not execution approval. Fetching a manifest and digest
  together from an untrusted source does not establish trust. The initial proposal
  uses an administrator-pinned digest; signing and key rotation need a separate
  design before replacing that approval boundary.
- **Updater:** uses its own subscription-local identity, separate from the
  maintenance operator, developer, setup and support actors. Limit writes to
  designated Automation runbooks, their required dependencies and schedule
  associations. Do not grant VM patching, Run Command, restart, role-assignment,
  shared-key or maintenance-record mutation permissions for convenience.
- **Maintenance operator:** keeps its own execution identity and permissions.
  The updater must not change its role grants or identity bindings. Even without
  direct VM permissions, an updater that replaces executable runbook code can
  indirectly exercise the operator's privileges. Treat it as a code-deployment
  authority, not a harmless artifact reader.

The administrator must review exact Azure actions and resource scopes, including
whether dependency updates could affect other runbooks. Use dedicated resources
where necessary to avoid a shared Automation account becoming a wider boundary.
Permission mapping remains coordinated with the
[identity inventory follow-up](https://github.com/microsoft/Tuxlet/issues/32);
this ADR does not approve that inventory or any broad built-in role.

The administrator owns bootstrap, disablement, permission revocation and recovery
of a broken updater. The normal maintenance-release path cannot update the updater
itself or its trust configuration. An updater upgrade requires separate
administrator approval through the bootstrap path.

### Unresolved execution, network and identity dependencies

The [#31 network-boundary proposal](https://github.com/microsoft/Tuxlet/issues/31)
recommends an extension-based Hybrid Runbook Worker for private Table access.
That recommendation is not accepted. Microsoft Learn's
[Private Link limitations](https://learn.microsoft.com/en-us/azure/automation/how-to/private-link-security#limitations)
state that Automation cloud jobs cannot access private-endpoint-secured resources.
Its [Hybrid Worker guidance](https://learn.microsoft.com/en-us/azure/automation/automation-hrw-run-runbooks#plan-for-azure-services-protected-by-firewall)
also rules out a trusted-Microsoft-services firewall bypass for Automation.
An Automation private endpoint alone does not give a cloud job a private Table route.

Before implementing this update path, the human execution/network decision must
establish the execution target. If Hybrid Workers are selected, the release
contract must include compatible worker runtime, extension and module packaging,
explicit worker-group job targeting, and verification on every eligible worker.
Activation, rollback and per-job version reporting must cover that complete
deployment unit, not only the runbook published in the Automation account.
Do not silently redirect failed worker jobs to a cloud sandbox or widen networking.

The [managed-identity guidance](https://learn.microsoft.com/en-us/azure/automation/automation-hrw-run-runbooks#use-runbook-authentication-with-managed-identities)
does not support an Automation account's user-assigned managed identity on a
Hybrid Worker. It describes an account system-assigned identity or, subject to
account identity configuration, a worker VM identity. Therefore, preserving the
operator's separate role does not prove its proposed UAMI remains usable.
[#32](https://github.com/microsoft/Tuxlet/issues/32) must reconcile identity
selection and precedence, including effective separation from the updater.
Neither switching identity nor sharing one is authorized here. These are blocking
design dependencies, not accepted changes or live compatibility evidence.

### Version selection and rollout

Each subscription stores an explicit desired release, manifest digest and
configuration revision. Maintenance policy remains independently governed by the
[plan-trust proposal](2026-12-09-maintenance-plan-trust.md). A code update must not
move the plan pin, widen VM eligibility or change reboot policy.

Before any writes, the updater verifies source, digest, manifest compatibility
and dependencies. Missing, mismatched or unavailable content blocks the update;
it does not select another release. Previously verified code can continue only
if it is not administratively disabled and remains eligible under its own
plan-verification and maintenance checks. No unverified cached plan is introduced.

The release owner proposes an explicit set of opt-in subscriptions in each wave.
Administrators approve desired releases locally; publishing a candidate alone
does not advance them. If automated fleet promotion is later required, its
authorization protocol needs review rather than silently granting the publisher
access to those local selections.

Begin with a disposable canary subscription and a maintenance-disabled staging
check. Advance only after recorded deployment verification and an authorized
maintenance observation. Initial waves require explicit human promotion; a
failed or unknown target holds further promotion. No fleet-wide atomic update or
mandatory fleet-wide reporting service is assumed.

### Activation, partial failure and recovery

Serialize update attempts per subscription using durable operation identity and
conditional coordination. Bind each attempt to its desired configuration revision.
A changed desired revision invalidates activation of the older candidate.

Prepare and verify the complete candidate before enabling it. Fence new
maintenance starts while switching versions, then inspect active Automation jobs
and outstanding guest-side operations. Disabling a schedule does not stop jobs
already running, and an ended job does not prove its VM operation ended. Unknown
or interrupted activity holds activation for administrator reconciliation.
The implementation must prove the fence covers manual starts as well as schedules.

Do not modify code or dependencies beneath an active job. If isolation cannot be
proved, use a separate versioned deployment unit and switch only after quiescence.
Verify the published bytes and dependency set after activation, then restore only
the previously authorized schedule configuration. A successful import or publish
response alone is not deployment completion.

Retries reconcile observed Azure state with the same operation and release
instead of blindly repeating writes. Timeouts require read-back before retry;
access denial and digest or compatibility failures need intervention, not an
unbounded retry loop. Persist the last completed stage and any leftover resources.
If failure leaves the active release uncertain, keep maintenance fenced until
reconciled. One failed subscription does not rewrite successful subscriptions.
Report a mixed rollout as partial, never fleet success.

### Rollback

Retain the previous verified release, dependency set and configuration revision.
An administrator requests rollback by selecting that exact approved release;
rollback uses the same verification, fencing and activation checks as an update.
Do not infer rollback from a mutable tag moving backward.

Check backward compatibility with current configuration and stored maintenance
records first. A release requiring an irreversible state migration cannot promise
automatic rollback; keep maintenance disabled and require a reviewed recovery
procedure. This proposal does not authorize state migrations.

Reverting runbook code does not undo installed VM packages, completed restarts or
other guest mutations. Preserve audit records and reconcile interrupted work;
never rerun maintenance merely to make deployment reporting look successful.

### Deployed-version visibility and operating ownership

The subscription administrator is the local operating owner. Keep update records
and an inspectable health signal in the hosting subscription, readable only by
authorized administrators and support readers. Do not assume the operator's
proposed Table permissions are suitable for the updater's records.

Report desired release, observed published release and digests, configuration
revision, previous release, operation/job identifiers, stage, timestamps and last
error. Track the release actually started by each maintenance job separately from
the currently published release. A last-successful check is not current evidence:
show stale, missing or unreadable observations as unknown, and report mismatches
as drift. Concrete freshness limits and storage belong in the reviewed contract.

An update failure leaves a local failed operation; missed updater checks must be
detectable from outside that updater job. Use Azure-native job status and a
separately evaluated freshness check, with alert routing agreed before deployment.
No automatic healing claim is made for a disabled or broken updater.

Cross-subscription dashboards are not authorized by this ADR. Any aggregation
needs approved fields, privacy, access, retention and consent under the
[M1 diagnostics boundary](../internal/roadmap/tdcv2-milestone-1.md#66-local-diagnostics-and-support-access).
Local status must remain usable without a central service.

## Validation and Outstanding Decisions

No update path has been implemented or live-validated by this ADR. Before
implementation, the Tuxlet Team must record a named human outcome in
[#30](https://github.com/microsoft/Tuxlet/issues/30), including the chosen option,
trust boundary, operating owner and any constitution exception. Leaving the
choice open means no unattended cross-subscription code-update guarantee.

**Implementation and live-validation follow-ups are deferred under #30**, rather
than represented as completed work or newly authorized Issues. After the decision,
reconcile the maintenance operator's Spec Kit artifacts through their human review
gates and link the approved implementation and validation work from #30. Do not
create a parallel behavioral spec or mirror individual pilot tasks into Issues.

Validation should cover tampered artifacts, denied permissions, incompatible
dependencies, concurrent updaters, changed desired versions, active maintenance,
lost publish responses, interrupted activation, stale reporting and compatible
rollback. Controlled Azure trials must prove actual permission denials, artifact
read-back, job fencing, per-job release attribution and recovery in at least two
test subscriptions, including a partial rollout. Retain the evidence locally and
reconcile test resources and grants.

Live work requires separate subscription, spending and test-plan approvals under
the [M1 gates](../internal/roadmap/tdcv2-milestone-1.md#5-exit-criteria).
[Reboot policy](https://github.com/microsoft/Tuxlet/issues/29),
[storage networking](https://github.com/microsoft/Tuxlet/issues/31) and
[identity inventory](https://github.com/microsoft/Tuxlet/issues/32) remain separate,
unaccepted follow-ups. This document approves none of them and claims no M1 exit.
