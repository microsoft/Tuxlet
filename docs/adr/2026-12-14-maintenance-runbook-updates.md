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
other maintenance ADRs. Storage controls and execution identity remain separate
design choices; this update path does not select them.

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
configuration, including an update channel. An Azure-native scheduled job checks
that channel and automatically applies its release in that subscription only.
A central publisher distributes release artifacts, not Azure deployment credentials.

This preserves local revocation and contains Azure write authority within each
subscription. It adds a privileged component with its own packaging, health,
compatibility and recovery needs. Publisher compromise can still affect every
subscription following a compromised channel. Local execution is not an
independent code review or proof of artifact authenticity.

## Decision Outcome

**Proposed choice:** a subscription-local updater automatically following an
administrator-selected update channel. Each channel points to an immutable
release. Prefer this over a permanently authorized central pipeline because it
avoids platform standing write access.
The team must approve or reject this recommendation; no human outcome is recorded.

The following sections describe proposed behavior, not implemented guarantees.
The updater's language and host packaging remain subject to design review.
Do not extend the execution ADR's proposed PowerShell shared-core exception to
the updater by implication. Implementation must satisfy constitution principle III
or obtain a separately approved, bounded exception.

### Trust and identity boundaries

- **Tuxlet team (publisher):** approves releases for a channel and publishes
  immutable runbook bytes, dependency versions and release
  metadata from public-ready infrastructure. It has no deployment role in enrolled
  subscriptions. A release manifest identifies its commit, content digests,
  runtime, dependencies and supported configuration/state-contract versions.
  The publisher controls which release each channel offers.
- **Subscription administrator:** approves the HTTPS artifact source and selects
  a channel locally. This delegates approval of subsequent releases on that
  channel to its publisher; it does not require approval of every release.
  Only the administrator can change the trusted source or channel, or pin an
  exact release. Fetching content and digests from the same source
  checks consistency, not independent publisher approval. A compromised publisher
  can serve malicious code with matching digests. This residual risk needs human
  acceptance; signing with a separate trust root would require additional design.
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
This ADR does not approve any broad built-in role.

The administrator owns bootstrap, disablement, permission revocation and recovery
of a broken updater. The normal maintenance-release path cannot update the updater
itself or its trust configuration. For now, updating the updater requires the
administrator to repeat the manual bootstrapping procedure.

### Integration boundary

Before deployment, verify artifact access and updater record access under the
selected execution identity and network controls. Do not assume the operator's
permissions or storage admission also apply to the updater. This ADR does not
require a particular storage perimeter or a Hybrid Worker. An incompatibility
requires explicit review, not silently widened permissions or network access.

### Version selection and rollout

The administrator selects an update channel, such as `stable` or `preview`, once.
The local updater polls that channel and automatically installs compatible
releases without per-release administrator approval. These channel names are
examples, not a required channel catalog. An administrator can switch channels
or pin a release instead of following a channel. A pin keeps the instance on that
exact release until the administrator changes or removes it.

Release approval and update receipt are separate responsibilities: the Tuxlet
team approves and publishes releases to a channel; subscription operators and
instance owners receive those releases automatically through their selected
channel. They do not repeat the Tuxlet team's release-approval process.

Each update attempt resolves the configured version pin directly or, when no pin
is set, the selected channel. It records the resolved immutable release and
manifest digest with the local configuration revision and uses those exact bytes
throughout the attempt. If the publisher advances the channel,
the new release applies to a subsequent attempt, not an update already in progress.
Maintenance policy remains independently governed by the
[plan-trust proposal](2026-12-09-maintenance-plan-trust.md). A code update must not
move the plan pin, widen VM eligibility or change reboot policy.

Before any writes, the updater verifies the configured HTTPS source, content
digests, manifest compatibility and dependencies. Missing, mismatched or
unavailable content blocks the update;
it does not select another release. Previously verified code can continue only
if it is not administratively disabled and remains eligible under its own
plan-verification and maintenance checks. No unverified cached plan is introduced.

Rollout proceeds by promoting a tested immutable release between channels, not
by selecting individual customer subscriptions. For example, the Tuxlet team can
offer a release on `preview`, then promote the same release to `stable` after
reviewing test evidence. Subscriptions following each channel pick it up on their
next successful check, subject to compatibility and safe activation. They need
not update simultaneously, and the publisher needs no subscription inventory or
Azure write access. No fleet-wide atomic update or central reporting service is
assumed.

Before broad channel promotion, validate the release in disposable subscriptions,
including deployment verification and an authorized maintenance observation.
If that validation fails or remains inconclusive, hold promotion. Publishing to
a channel delegates deployment timing to the enrolled local updaters; it does
not require each administrator to approve the release again.

### Activation, partial failure and recovery

Allow only one update attempt at a time in each subscription. Record the attempt
and its local configuration revision so an interrupted attempt can be recovered.
If the administrator changes the channel or pin before the release is enabled,
stop and use the new selection. If the publisher moves the channel pointer,
finish applying the immutable release already selected for this attempt.

Download and verify the complete release before enabling it. Prevent new
maintenance jobs from starting during the switch, including scheduled and manual
starts. Wait for existing jobs and their guest-side operations to finish.
Disabling a schedule does not stop running jobs, and a completed job does not
prove that its guest-side operations ended. If their status is unknown, do not
switch releases until the administrator has checked what is still running.

Do not replace code or dependencies used by a running job. After installing the
release, read back and verify the published code and dependencies before allowing
maintenance jobs to start again. Restore the existing schedule settings; do not
enable schedules that were disabled before the update. An import or publish
success response alone does not prove that the complete release is installed.

Retries reconcile observed Azure state with the same operation and release
instead of blindly repeating writes. Timeouts require read-back before retry;
access denial and digest or compatibility failures need intervention, not an
unbounded retry loop. Persist the last completed stage and any leftover resources.
If failure leaves the installed release uncertain, prevent new maintenance jobs
until the administrator has checked and repaired the installation.
Each subscription reports only its own outcome. Publishing a release to a channel
does not prove that any subscription installed it; this design makes no
fleet-wide success claim.

### Rollback

The Tuxlet team rolls back a channel by pointing it to a previous immutable
release. Subscriptions following that channel automatically apply the selected
release, even if its version is older than the installed version. The updater
does not need a separate rollback operation or state.

Before republishing an older release to a channel, the Tuxlet team must verify
that it can read the configuration and maintenance records left by the newer
release. This proposal does not authorize state migrations.

Reverting runbook code does not undo installed VM packages, completed restarts or
other guest mutations. Preserve audit records and reconcile interrupted work;
never rerun maintenance merely to make deployment reporting look successful.

### Deployed-version visibility and operating ownership

The subscription administrator is the local operating owner. Keep update records
and an inspectable health signal in the hosting subscription, readable only by
authorized administrators and support readers. Do not assume the operator's
proposed Table permissions are suitable for the updater's records.

Report selected channel or pin, last resolved desired release,
observed published release and digests, configuration revision, previous release,
operation/job identifiers, stage, timestamps and last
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

Validation should cover automatic channel updates, version pins, publisher
channel changes during an attempt, tampered artifacts, denied permissions,
incompatible dependencies, concurrent updaters, local configuration changes, active maintenance,
lost publish responses, interrupted activation, stale reporting and compatible
rollback. Controlled Azure trials must prove actual permission denials, artifact
read-back, blocking new jobs during updates, per-job release attribution and
recovery in at least two test subscriptions. The test team must observe one
subscription succeeding and another failing, with each subscription's local
records accurately reporting its own outcome. Retain the evidence locally and
reconcile test resources and grants.

Live work requires separate subscription, spending and test-plan approvals under
the [M1 gates](../internal/roadmap/tdcv2-milestone-1.md#5-exit-criteria).
This document approves neither deployment nor unrelated design choices and
claims no M1 exit.
