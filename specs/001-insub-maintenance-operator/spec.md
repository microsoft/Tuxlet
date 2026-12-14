# Feature Specification: In-sub Maintenance Operator (Milestone 1)

**Feature Branch**: `dev/m1-insub-service-spec`

**Created**: 2026-11-24

**Status**: Initial integration trial authorized; full M1 acceptance pending

**Human review (2026-12-08)**: In Copilot cleanup session
`00a8cb38-eb82-4342-9696-46773522b0f9`, the requesting human confirmed "these are the choices
for main": PowerShell 7.4, Azure Automation with a user-assigned managed identity, on-demand
Update Manager patching, controlled restarts after an SSH-session check, Git-tag-plus-digest
plan trust, and Bicep. They authorized the full patch-and-reboot path on disposable,
CLI-created VMs, with a fixed plan/window and inspection after interrupted or hung jobs.
This records trial scope, not approval of every requirement or proof of the success criteria.
See the [integration-trial procedure](../../src/insub-maintenance/INTEGRATION-TRIAL.md).

**ADR alignment (2026-12-14)**: The merged
[execution](../../docs/adr/2026-12-09-maintenance-operator-execution.md),
[plan-trust](../../docs/adr/2026-12-09-maintenance-plan-trust.md), and
[state-and-identity](../../docs/adr/2026-12-09-maintenance-state-and-identity.md)
ADRs record proposals consistent with the trial's technology choices. They remain marked
**proposed**; merge is not a recorded acceptance of the ADRs, their residual risks or a
constitution exception. The [plan's constitution check](plan.md#constitution-check) records
the remaining review gaps without changing the full M1 requirements below.

**Input**: User description: "M1 In-sub Service: a maintenance operator in the hosting
subscription. It runs one scheduled maintenance action, proposed as periodic Linux patching,
on owned and enabled dev VMs, under a scoped identity, with no developer laptop involved. It
skips stopped VMs and holds reboots during active SSH sessions. It leaves disabled, ineligible
and unowned VMs unchanged, and rejects tampered or untrusted plans. Results are verified on the
VM, and each action leaves an audit entry in the subscription. Sources: architecture §2.5 and
§4, and M1 §6.5. Customer requirements are cited by CR ID only."

**Scope decision (2026-11-24)**: Maintenance operator only. Durable setup and its state store
are not part of this feature, even if the setup-state decision places them in the same
subscription-local service. See [Dependencies and Open Decisions](#dependencies-and-open-decisions).

## Clarifications

### Session 2026-11-24

- Q: Is maintenance on by default for owned VMs, or off until an administrator enables it?
  → A: On by default (opt-out). Administrators can disable it for the subscription or per VM.
- Q: What counts as an active session for holding a reboot, and is there a hold limit?
  → A: Interactive SSH sessions only. A held reboot is retried at each later run with no maximum
  hold. Detached and agent activity (CR-11) is a known M1 gap.
- Q: How must patching treat kernels?
  → A: Exclude all kernel updates in M1. Kernel security fixes are a known gap until M2.

### Session 2026-11-25

- Q: When the plan publisher releases a new plan revision, how does a subscription start using it?
  → A: The pin follows a protected release tag. The service accepts a new revision only if its
  digest appears in a digest index that the publisher maintains in the same repository.
- Q: What ownership information must a VM carry for the operator to treat it as owned?
  → A: The responsible developer and the originating deployment, matching what M1 provisioning
  records. Owning team (CR-24) is not required in M1.
- Q: Who decides when maintenance runs in a subscription?
  → A: The plan sets the maximum interval between runs and a default window. The subscription
  administrator can choose the day and time window within that interval.
- Q: How many VMs in one subscription must a single maintenance run handle, and how long may the
  run take?
  → A: Up to 50 VMs per subscription. The run must finish within the effective maintenance window.
  VMs the run did not reach are recorded as "not reached" and are handled by the next run.
- Q: Should rejected, failed, unavailable or missed runs actively alert the administrator?
  → A: No. They are shown in the health signal only. Active alerting is deferred to M2.

## User Scenarios & Testing *(mandatory)*

Actors used below:

- **Subscription administrator**: owns the hosting subscription, enables or disables maintenance
  and reads maintenance history.
- **Developer**: owns one or more dev VMs; is not involved in maintenance runs.
- **Operator identity**: the separate, minimally scoped identity the In-sub Service runs as.
- **Plan publisher**: maintains the maintenance plans in the pinned public plan source.

### User Story 1 - Scheduled patching runs with the developer's laptop off (Priority: P1)

On its schedule, the In-sub Service loads the trusted maintenance plan, finds the eligible
running VMs, applies the plan's Linux updates to each one, verifies the result on the VM, and
records an audit entry for each VM. No developer client is running or required at any point.

**Why this priority**: This is the M1 exit scenario for the operator ("the operator runs a
maintenance action with the laptop off and records an audit entry in the subscription"). Without
it there is no operator.

**Independent Test**: In the test subscription, with every developer client closed, let one
scheduled run start against a set of running, owned, enabled VMs that have known pending
updates. Then check each VM directly and read the audit entries in the subscription.

**Acceptance Scenarios**:

1. **Given** an owned, enabled, running VM with pending in-scope updates and no developer client
   running, **When** the scheduled run starts, **Then** the updates are applied, the VM's
   resulting update state is checked on the VM itself, and the VM's result is recorded as
   succeeded only if that check confirms no in-scope updates remain pending.
2. **Given** a run in which applying updates on one VM fails, **When** the run finishes, **Then**
   that VM's result is failed with the stage that failed, other VMs are unaffected, and the VM is
   left running and available for inspection.
3. **Given** the result check on a VM cannot be completed (for example, the VM stops responding
   after updates are applied), **When** the run records that VM's result, **Then** the result is
   shown as unverified, never as succeeded.
4. **Given** any completed run, **When** an authorised reader queries the hosting subscription,
   **Then** there is exactly one audit entry per VM considered by the run, each with the fields
   listed in FR-015.

---

### User Story 2 - Untrusted or tampered plans are rejected before anything changes (Priority: P1)

Before acting, the In-sub Service checks that the maintenance plan comes from the pinned source
configured for this subscription and passes its integrity check. If the check fails for any
reason, the run changes no VM and the rejection is visible to the administrator.

**Why this priority**: Plans load at runtime from a public source. A compromised or modified
plan could change every VM in the subscription at once, so trust is a precondition for every
run (constitution principle VI; CR-15).

**Independent Test**: Run the service against modified plan content, an unpinned or different
source, and an unavailable source. Confirm that no VM's update state, power state or uptime
changes, and that each rejection reason is recorded.

**Acceptance Scenarios**:

1. **Given** plan content whose digest is not in the digest index at the resolved revision,
   **When** a run starts, **Then** the run is rejected as untrusted, no VM is changed, and the
   rejection is recorded with its reason.
2. **Given** a plan from a source other than the configured pin, or from a revision other than
   the one the pinned tag resolves to, **When** a run starts, **Then** it is rejected the same
   way.
3. **Given** the pinned plan source is unreachable, **When** a run starts, **Then** no VM is
   changed, and the run is recorded as "plan unavailable", which is distinct from "plan
   untrusted".
4. **Given** a plan was rejected or unavailable, **When** the run ends, **Then** the service does
   not substitute a cached, older, or built-in plan.

---

### User Story 3 - VMs that are not eligible stay unchanged (Priority: P2)

The administrator can rely on the operator touching only VMs it is meant to touch. Stopped,
disabled, ineligible and unowned VMs are skipped with a recorded reason. The operator never
starts, stops, resizes, creates or deletes a VM.

**Why this priority**: M1 §6.5 requires that disabled, ineligible and unowned VMs stay unchanged.
Acting on the wrong VM is a safety and trust failure even if patching itself works (constitution
principle VI; CR-17; CR-24).

**Independent Test**: Seed the test subscription with one VM in each skip category next to
eligible VMs. Run maintenance, then compare each skipped VM's update state, power state and last
boot time before and after.

**Acceptance Scenarios**:

1. **Given** a stopped or deallocated VM, **When** a run starts, **Then** the VM is skipped with
   reason "not running" and stays stopped.
2. **Given** a VM for which maintenance is disabled, or a subscription where maintenance is
   disabled, **When** a run would start, **Then** the affected VMs are skipped with reason
   "disabled" and nothing is applied to them.
3. **Given** a VM with no valid owner attribution, or one attributed to a different deployment,
   **When** a run starts, **Then** it is skipped with reason "unowned" and is not modified.
4. **Given** a VM that the plan does not target, that runs an OS the plan does not support, or
   whose setup has not finished, **When** a run starts, **Then** it is skipped with reason
   "ineligible" and a specific sub-reason.
5. **Given** a VM that is stopped or deleted while a run is in progress, **When** the run reaches
   it, **Then** the VM is skipped or marked failed with the observed reason, and the operator
   does not start or recreate it.

---

### User Story 4 - Reboots wait for active developer sessions (Priority: P2)

When applied updates require a reboot and a developer is actively using the VM, the In-sub
Service holds the reboot rather than interrupting the work, and records that the VM is patched
but its reboot is pending.

**Why this priority**: Interrupting live work is the most visible developer harm the operator can
cause. M1 §6.5 names holding reboots during active SSH sessions as part of the proposed action
(CR-11).

**Independent Test**: With an active developer session open on a VM that needs a reboot after
updates, run maintenance and confirm the VM did not reboot and the result says "reboot held".
Then close the session, run again, and confirm the reboot happens and is verified.

**Acceptance Scenarios**:

1. **Given** a VM that needs a reboot after updates and has an active developer session, **When**
   the run reaches the reboot step, **Then** the VM is not rebooted and its result is "patched,
   reboot held" with the reason.
2. **Given** a VM with a held reboot and no active session at a later run, **When** that run
   reaches it, **Then** the VM is rebooted once, its return to a running state is verified, and
   the reboot is audited.
3. **Given** a VM that needs a reboot and has no active session, **When** the run reaches the
   reboot step, **Then** the VM is rebooted once and the reboot is verified.
4. **Given** a VM with a held reboot whose SSH session stays open across several runs, **When**
   each run reaches it, **Then** the reboot stays held every time and is never forced.
5. **Given** the service cannot tell whether an SSH session is open, **When** the run reaches the
   reboot step, **Then** the reboot is held and the result records that session state was unknown.

---

### User Story 5 - Administrators can see whether maintenance is healthy (Priority: P3)

The administrator can find out from data in the hosting subscription whether scheduled runs are
happening, what each run did, and why any VM was skipped or failed, without contacting the
platform team or turning on any developer machine.

**Why this priority**: A background function that fails silently is worse than none. Each retained
function needs a health signal, failure mode and recovery path (constitution principle VIII;
CR-13; CR-14).

**Independent Test**: Run maintenance normally, then cause a missed run (service unavailable at
schedule time) and a rejected plan. Confirm an authorised administrator can see the last
successful run time, each run's per-VM results and the missed and rejected runs, and that an
unauthorised identity cannot read them.

**Acceptance Scenarios**:

1. **Given** completed runs, **When** an authorised administrator queries the hosting
   subscription, **Then** they see each run's start and end time, plan revision, trust result,
   and per-VM results with reasons.
2. **Given** no run has happened within the plan's maximum interval, **When** that interval
   passes, **Then** the health signal shows the run as missed and shows the time since the last
   successful run.
3. **Given** an identity without read access to maintenance data, including a support identity
   without an active grant, **When** it queries runs or audit entries, **Then** access is denied.

---

### Edge Cases

- **Tag moved to unapproved content**: the pinned release tag moves to a revision whose plan digest
  is not in that revision's digest index. The run is rejected as untrusted, and the service does
  not fall back to the previously used revision.
- **Invalid maintenance window**: the administrator chooses a window that cannot satisfy the
  plan's maximum interval, for example a monthly window when the plan requires weekly runs. The
  setting is reported as invalid, and runs use the plan's default window.
- **Overlapping runs**: a scheduled run is due while the previous one is still in progress. The
  new run does not start in parallel. It is recorded as skipped with reason "previous run active".
- **Service restart mid-run**: no VM gets updates applied twice in a way that is unsafe to repeat.
  No VM is rebooted twice for the same run. No duplicate audit entry is written for the same VM and
  run.
- **Lost result**: the update step finishes on a VM but the service loses its result. The VM's
  outcome is decided by checking the VM again, never by assuming success.
- **Per-VM time limit**: a VM exceeds its time limit for applying updates. It is marked failed
  with reason "timed out", and the run continues with the other VMs.
- **Developer action during a run**: the developer deletes, stops or reconnects to a VM while it
  is being maintained. The observed state wins. Reconnecting does not cancel or repeat
  maintenance.
- **Setup still running**: a VM's setup or customization is still in progress. It is skipped as
  "ineligible: setup not complete". The operator does not collide with setup.
- **Invalid enablement setting**: the enablement setting is unreadable or invalid. That scope fails
  closed, is treated as disabled, and the setting error is reported.
- **Empty plan**: the plan is valid but targets no VMs in this subscription. The run completes
  with zero targeted VMs and is still recorded.
- **Missing attribution**: owner attribution is present but incomplete, for example no
  responsible developer or no originating deployment. The VM is treated as unowned.
- **Telemetry outage**: the subscription's diagnostics store is unavailable. Maintenance results
  must not be reported as successful without their audit entries. The outage is visible and kept
  separate from VM state.

## Requirements *(mandatory)*

### Functional Requirements

**Scheduling and independence**

- **FR-001**: The In-sub Service MUST run maintenance with no developer client, laptop or developer
  credential involved. Run timing works as follows:
  - The trusted plan sets the maximum interval between runs and a default maintenance window.
  - The subscription administrator MAY choose a recurring maintenance window (day and time) that
    replaces the default.
  - Runs start only inside the effective window.
  - An administrator window that cannot satisfy the plan's maximum interval MUST be rejected as
    invalid and reported. The service then uses the plan's default window.
- **FR-002**: The In-sub Service MUST run entirely within the hosting subscription. Its compute,
  state, audit entries and diagnostics stay in that subscription.
- **FR-003**: At most one maintenance run MUST be active per subscription at a time. A run that is
  due while another is active MUST be recorded as skipped, not queued for replay.

**Plan trust**

- **FR-004**: Before each run, the In-sub Service MUST:
  - resolve the subscription's pinned plan source and protected release tag to a specific
    revision;
  - load the plan at that revision;
  - verify that the plan's digest appears in the publisher's digest index at the same revision.

  A new revision published under the pinned tag is picked up automatically at the next run
  without re-provisioning. Each run MUST record the revision and digest it used.
- **FR-005**: If no pin is configured, or the plan comes from a source other than the pin, or from
  a revision other than the one the pinned tag resolves to, or its digest is not in the digest
  index, or it cannot be parsed, or it is unavailable, the run MUST NOT change any VM. It MUST
  record a distinct reason: untrusted, invalid, or unavailable.
- **FR-006**: The In-sub Service MUST NOT fall back to a cached, earlier or built-in plan when the
  pinned plan is rejected or unavailable.

**Targeting and eligibility**

- **FR-007**: The In-sub Service MUST act only on VMs that meet all of these conditions:
  - running;
  - maintenance enabled at both the subscription and the VM;
  - a complete owner attribution for this deployment: the responsible developer and the
    originating deployment;
  - targeted by the plan;
  - running a supported OS;
  - setup finished.

  Every other VM MUST be skipped with one of these reasons: not running, disabled, unowned or
  ineligible (with a specific sub-reason).
- **FR-008**: The In-sub Service MUST NOT start, stop, deallocate, resize, reimage, create or
  delete a VM, and MUST NOT change any resource other than the VMs it maintains and its own
  records.
- **FR-009**: Maintenance enablement MUST be settable by the subscription administrator for the
  whole subscription and for individual VMs. When no setting exists, maintenance is enabled
  (opt-out). Disabling at either scope takes precedence. An unreadable or invalid setting is not
  the same as an absent one: it MUST be treated as disabled and reported.

**Patching and reboot**

- **FR-010**: When applied updates require a reboot, the In-sub Service MUST NOT reboot a VM that
  has an active developer session. It MUST record the result as "patched, reboot held" and retry
  the reboot at each later run. In M1, an active session means an open interactive SSH session on
  the VM. There is no maximum hold, and the service never forces a reboot while a session is open.
  If the service cannot determine whether a session is open, it MUST hold the reboot and record
  that session state was unknown.
- **FR-011**: A VM MUST be rebooted at most once per run. Its return to a running state MUST be
  verified before the reboot is recorded as complete.
- **FR-012**: In M1, patching MUST NOT install, remove or change kernel packages, even if the
  plan's declared update classes would include them. Each VM result MUST record how many kernel
  updates were withheld, so the exclusion is visible rather than silent.
- **FR-013**: The classes of updates applied (for example, security-only or all available) MUST
  be declared by the plan. The service MUST NOT apply updates outside the declared scope. Kernel
  packages are outside the scope in M1 (FR-012).

**Results and honest state**

- **FR-014**: Each VM's result MUST be one of:
  - succeeded, verified on the VM;
  - patched, reboot held;
  - failed, with the stage and reason;
  - unverified;
  - skipped, with a reason;
  - not reached, when the run's window ended before the VM was started (FR-023).

  Succeeded MUST be recorded only when a check on the VM itself confirms that no in-scope updates
  remain pending and any required reboot has completed. A command return code alone is not enough.

**Audit and access**

- **FR-015**: The In-sub Service MUST write one audit entry in the hosting subscription for each
  VM considered by a run, and one for each run that was rejected, missed or skipped. Each entry
  MUST include:
  - the run identifier;
  - the time;
  - the acting identity;
  - the plan source, revision and trust result;
  - the VM and its owner attribution;
  - the action taken;
  - the outcome and reason;
  - counts of updates applied and kernel updates withheld;
  - the reboot status.
- **FR-016**: Audit entries and run diagnostics MUST contain no secrets and no VM content beyond
  update and reboot metadata. They MUST be readable only by authorised identities. A support
  identity can read them only during an explicit, time-bound and revocable grant.
- **FR-017**: Every mutating action on a VM MUST be traceable to the run and the plan revision that
  caused it.

**Identity**

- **FR-018**: The In-sub Service MUST run under its own operator identity. The identity's
  permissions are limited to:
  - reading the VMs and settings in the deployment's scope;
  - running maintenance on those VMs;
  - writing its own records.

  It MUST NOT hold developer, setup, administrator or support permissions, and MUST NOT depend
  on stored user secrets or platform standing access.
- **FR-019**: The operator identity and role model MUST be the same whether the subscription is
  platform-owned or customer-owned.

**Health and recovery**

- **FR-020**: The In-sub Service MUST publish a health signal in the hosting subscription showing:
  - the time of the last successful run;
  - the outcome of the last run;
  - missed runs;
  - the current plan trust status.

  In M1 the health signal is passive. The service MUST NOT require an alert rule or notification
  target to operate.
- **FR-021**: After an interruption (service restart, lost response or platform outage), the next
  run MUST determine each VM's state again from the VM, without re-applying steps that are unsafe
  to repeat. Missed runs MUST NOT be replayed as a backlog.
- **FR-022**: The service MUST have an operating record approved before its deployment is accepted
  for M1 exit. The record documents:
  - owner;
  - hosting location;
  - data boundary;
  - health signal;
  - failure modes;
  - recovery objective.
- **FR-023**: A run MUST support up to 50 VMs per subscription and MUST NOT start new VM
  maintenance after its effective maintenance window ends. Each VM the run did not reach MUST get
  a "not reached" result with a reason, and the next run MUST consider it again. A VM MUST NOT be
  left without a result.

### Key Entities *(include if feature involves data)*

- **Maintenance plan**: the declarative description of what to apply and when. It covers:
  - the maximum interval between runs;
  - the default maintenance window;
  - the update classes;
  - the target selection;
  - the supported operating systems;
  - the reboot policy.

  It comes from the pinned public plan source and is identified by source and revision.
- **Plan pin**: the subscription's configured trust anchor. It records the plan source, the
  protected release tag and the location of the digest index. It is set when the service is
  deployed and is changed only by an administrator.
- **Digest index**: the publisher's list of approved plan digests. It is kept in the plan
  repository at the same revision as the plan it approves.
- **Enablement setting**: the administrator's on/off choice, at subscription and VM scope.
- **Maintenance window setting**: the administrator's optional recurring day and time window for
  the subscription. It must fit within the plan's maximum interval.
- **Owner attribution**: the responsible developer and the originating deployment recorded on a VM
  by provisioning. A VM without both is unowned. Owning team is not required in M1.
- **Maintenance run**: one scheduled execution. It records:
  - its identifier;
  - its start and end time;
  - the plan revision and trust result;
  - its status (completed, rejected, unavailable, missed or skipped);
  - its VM results.
- **VM maintenance result**: one VM's outcome in one run, which is one of the FR-014 results
  (succeeded, patched with reboot held, failed, unverified, skipped or not reached). It records
  the reason, the update count, the reboot status and how the outcome was checked.
- **Audit entry**: the append-only record of a run or VM-level action, stored in the hosting
  subscription with the fields in FR-015.
- **Active session signal**: whether an interactive SSH session is open on the VM. Its value is
  open, none or unknown. It is used to decide whether a reboot must be held (FR-010).
- **Operator identity**: the separate, minimally scoped identity the service runs as.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In two controlled live runs from recorded inputs, with every developer client off,
  every eligible running VM in the test set ends in one of two states: verified succeeded with no
  in-scope updates pending, or an explicit non-success result with a reason. Zero VMs are reported
  as succeeded without an on-VM check.
- **SC-002**: Across both live runs, zero disabled, stopped, ineligible or unowned VMs show any
  change. Their update state, power state and last boot time are the same before and after.
- **SC-003**: Every tampered, wrong-source, unpinned and unavailable plan test case (100%) is
  rejected with zero VM changes. The rejection reason is visible to the administrator by the end
  of the rejected run.
- **SC-004**: Zero reboots happen on a VM while an interactive SSH session is open on it. Every
  held reboot completes, and is verified, at the first later run where no session is open.
- **SC-005**: Every VM considered and every rejected, missed or skipped run has exactly one audit
  entry with all FR-015 fields (100%). Unauthorised identities are denied in every access test.
- **SC-006**: Injected service restarts and lost responses during a run cause zero duplicate
  reboots, zero repeated unsafe steps and zero duplicate audit entries.
- **SC-007**: Within 15 minutes of a run ending, an authorised administrator can determine from
  subscription-local data alone:
  - whether the run happened;
  - what it did to each VM;
  - why any VM was skipped or failed.

  A missed run is visible within one maximum interval as set by the plan.
- **SC-008**: The operating record in FR-022 is complete and approved by the named owner before
  the M1 gate.
- **SC-009**: Zero kernel packages change on any maintained VM across both live runs. Every
  withheld kernel update is counted in the VM's result.
- **SC-010**: In a test with 50 eligible VMs and a window too short to reach all of them, the run
  ends within the window, every VM has exactly one result, and every "not reached" VM is
  maintained or given a result by the next run.

## Assumptions

- Milestone 1 runs in a platform-owned test subscription that uses the same role model as a
  customer-owned subscription (M1 §1). Customer subscriptions are not used in M1.
- One maintenance action is in scope: periodic Linux patching for the distributions used by the
  representative recipe. Expiry, idle handling, deallocation, hotfix scripts and notifications
  are M2 (M1 §2; CR-12).
- The plan's update classes and schedule follow the representative recipe's maintenance policy
  approved in the recipe manifest (M1 §6.1, §7).
- Developers are not notified before maintenance in M1. Advance notification is M2 (CR-12). The
  absence of notification is recorded as a known gap.
- Known M1 gaps accepted at clarification (2026-11-24 and 2026-11-25) and carried to M2 planning:
  - Reboot hold covers interactive SSH only. Detached terminal sessions and agent or background
    work can be interrupted by a maintenance reboot (CR-11).
  - Held reboots have no maximum hold, so a VM with a permanently open session can keep
    non-kernel updates applied but not activated by reboot.
  - Kernel updates, including kernel security fixes, are not applied in M1 (CR-05, CR-15).
  - Plan trust relies on the digest index in the same repository as the plans. Someone who
    compromises that repository or its release tag can publish a plan and a matching digest.
    This does not meet the tested public-repository-compromise mitigation in CR-15. Signing or
    out-of-repository trust is carried to M2.
  - Ownership checks do not require an owning team, so the team part of the CR-24 ownership
    record is not enforced by maintenance in M1.
  - Administrators are not actively alerted to rejected, failed, unavailable or missed runs. A
    rejected plan stops all patching until someone checks the health signal (CR-13).
- Maintenance history and health are read from data in the hosting subscription. Showing
  maintenance results in the CLI and VS Code extension is out of scope for M1. If added later, it
  goes through the shared core and the CLI (constitution principle III).
- Owner attribution is the ownership record that provisioning writes on every created resource
  (M1 §6.2; constitution principle VII). This feature reads it and does not define it.
- Data retention for audit entries and diagnostics follows the subscription's diagnostics
  decision (M1 §6.6). This feature does not set retention.
- Diagnostics stay in the hosting subscription. Any export across subscriptions depends on the
  export boundary and privacy decisions in M1 §6.6 and is not part of this feature.
- Subscriptions with more than 50 maintained VMs are out of scope for M1. Larger scale is
  revisited with M2 fleet sizing.

## Scope Boundaries

**In scope**: scheduled Linux patching of eligible dev VMs; plan trust verification; eligibility
and skip handling; reboot hold; on-VM result verification; audit entries; health signal; operator
identity and permissions; the operating record.

**Out of scope**:

- durable setup and its state (M1 §6.3);
- provisioning of VMs (M1 §6.2);
- support-grant mechanics (M1 §6.6; this feature only requires that grants are honoured);
- cross-subscription telemetry export;
- maintenance actions other than patching;
- notifications;
- Windows VMs;
- migration of existing VMs.

## Dependencies and Open Decisions

These decisions are owned by humans. The plan phase records options and evidence; it does not
make the decisions.

- **Maintenance operator design** (M1 §7): the 2026-12-08 human review authorizes the
  PowerShell/Automation, Update Manager, controlled-restart and tag-plus-digest choices for
  main and the initial integration trial. The merged maintenance ADRs above remain proposals,
  with explicit shared-core exception and publisher-risk reviews outstanding. Integration with
  the eventual setup-state design remains open; this trial does not decide the durable setup
  architecture or replace the separate client lifecycle proposal.
- **Setup-state decision** (M1 §7): needed to determine "setup finished" for eligibility, and to
  avoid collisions between setup and maintenance.
- **Permission and resource layout** (M1 §6.1, §7): defines the operator identity's allowed and
  denied actions and its scope.
- **Diagnostics and support access** (M1 §6.6): where audit entries and diagnostics live, who can
  read them, and how support grants work.
- **Representative recipe manifest** (M1 §6.1): fixes the distributions and the maintenance
  policy the plan must cover.

**Source conflicts surfaced for human resolution** (not resolved here):

- Architecture §8 lists plan signing as an open question. M1 §6.5 requires rejecting untrusted
  plans. The 2026-12-08 trial review authorizes tag-plus-digest verification for this scope;
  the publisher-compromise mitigation gap remains documented above.
- Architecture §2.5 and §4.1 describe exporting agreed fleet-health signals to a central
  workspace. M1 §6.6 and the constitution keep diagnostics local by default. This spec requires
  local storage only.

## Source Traceability

| Requirement area | Sources |
|---|---|
| Laptop-off scheduled run, audit entry | M1 §5 scenario 3, §6.5; architecture §2.5, §4; constitution V, VII |
| Plan trust and rejection | M1 §6.5; architecture §4.2; constitution VI; CR-15 |
| Eligibility: stopped, disabled, ineligible, unowned | M1 §6.5; constitution VI; CR-17, CR-24 |
| Default enablement (opt-out) | M1 §6.5; CR-17; clarification 2026-11-24 |
| Reboot hold (SSH only, no limit) | M1 §6.5; CR-11 (partial); clarification 2026-11-24 |
| Kernel updates excluded | CR-05, CR-15 (gap); clarification 2026-11-24 |
| Honest, on-VM verified results | M1 §6.5; constitution IV |
| Operator identity and role model | M1 §1, §6.1; architecture §2.5, §4.1; constitution II |
| Health signal, failure, recovery, operating record | Constitution VIII; CR-13, CR-14 |
| Local diagnostics and support access | M1 §6.6; constitution II, VII |
| Out of scope: lifecycle actions, notifications | M1 §2; CR-12 |
| Plan pin by release tag and digest index | Architecture §4.2; CR-15 (gap); clarification 2026-11-25 |
| Ownership: developer and deployment | M1 §6.2; CR-24 (partial); clarification 2026-11-25 |
| Maintenance window within plan interval | M1 §6.5; clarification 2026-11-25 |
| Scale: 50 VMs, not-reached carry-over | Constitution IV, V; clarification 2026-11-25 |
| Passive health signal, no active alerts | Constitution IV, VIII; CR-13 (gap); clarification 2026-11-25 |
