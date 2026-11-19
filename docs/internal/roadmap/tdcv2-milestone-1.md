# Milestone 1 — Prove the workflow

| | |
|---|---|
| **Owner** | M1 owner (engineering lead) |
| **Last updated** | 2026-11-18 |
| **Related** | [Roadmap](tdcv2-roadmap.md) · [Milestone 2](tdcv2-milestone-2.md) |

**Labels.** **Agreed** = agreed direction. **Proposed** = recommended here. **Open** = not yet decided.

---

## 1. Summary

**Objective.** Demonstrate one real Linux developer and operator journey on the v2 architecture.

**Why it matters.** M1 retires the biggest architecture risks with one real recipe before M2 scales to full v1 parity, and gives partners a working base to contribute to.

**Where it runs.** A TDC-owned test subscription set up with the BYOS role model: separate administrator, developer, operator, setup and support identities, and no TDC-only permissions on the v2 path. BYOS then needs no redesign later.

**Timing.** Proposed: early January 2027. Partners can start contributing once M1 is done.

**Before / after.** First milestone. Followed by M2, full v1 Linux parity and release.

## 2. Scope

| In scope | Out of scope (where it goes) |
|---|---|
| One representative recipe, including team and user scripts and a private dependency | Every v1 Linux recipe (M2) |
| Selected workstation and VM combinations | A published workstation matrix (M2); claims for untested combinations |
| CLI and VS Code extension | Default routing of new requests (M2) |
| Create, status, logs, connect, delete | The remaining lifecycle operations (M2) |
| One maintenance action through the operator | Full maintenance parity (M2) |
| Subscription-local diagnostics and a support-access proof | Full telemetry parity (M2) |
| Two controlled live runs and full cleanup | Pilot or production use (M2); migrating existing VMs (M3); customer subscriptions (M4); Windows VMs |

## 3. Entry checklist

| Item | Status |
|---|---|
| Roadmap and milestone documents published for review | Done (2026-11-10) |
| M1 owner and decision owners named (tracked in ADO) | Open |
| TDC-owned test subscription with role separation, test identities and spending approval | Open |
| Product repository home agreed (part of the tech stack decision) | Open |
| Access to the v1 recipe and scripts for the representative recipe | Open |

Missing entry items are tracked as blockers; decision work can start without them.

## 4. Approach, sequence and gates

| Phase | Focus | Checkpoint |
|---|---|---|
| 1. Decide | Decision gate; setup-state, operator and sign-in spikes | Decisions in §7 recorded |
| 2. Foundation | Repository, CI, CLI skeleton, sign-in, asset resolution, test harness | CLI builds and signs in on each selected OS |
| 3. Vertical slice | Provision → customize → access | First VM created by the product CLI; setup completes after the client exits; Ready on one combination |
| 4. Complete and harden | Status and logs, recovery, operator action, support grants, outage handling, cleanup | Operator action with the laptop off; support grant deny/allow/expire/revoke |
| 5. Prove | Two controlled runs; gate report; planning outputs | Two runs reconciled; M1 decision recorded |

**Critical path:** tech stack decision → CLI foundation → sign-in and context → provisioning (needs the setup-state decision) → durable state → customization → composed Ready → two controlled runs → gate.

### Start now

No other decision is needed for these items:

- [ ] Decide the tech stack, repository and prototype reuse.
- [ ] Run the spike on keeping setup running when the client disconnects, and scope the operator spike with it.
- [ ] Select the representative recipe with the asset owner.
- [ ] Start the sign-in spike.
- [ ] Start the customer-requirements placement review with the requirement authors.
- [ ] Request the TDC-owned test subscription, identities and spending approval.
- [ ] Create the M1 epic and the seven workstream features in ADO.

### Planning outputs required at M1 exit

| Output | Purpose |
|---|---|
| Release routing and v1 fallback | How new requests route to v2, and how v1 creation is blocked with an authorised override until v1 retirement |
| Operating owners and acceptance targets | Owner roles, pilot acceptance criteria and production acceptance targets for M2 |
| Customer-requirements placement | Every customer requirement placed in a milestone, a follow-on, or reclassified |
| Effort rebaseline | Sets dates for M2–M4; historical estimates are not reused |

## 5. Exit criteria

### What "done" looks like

These scenarios work twice, from recorded inputs:

1. A developer creates a VM from the representative recipe with the CLI, closes the laptop, and later sees **Ready** in VS Code on another workstation.
2. A customization failure leaves an inspectable VM and a **Failed** status, not a deleted VM.
3. The operator runs a maintenance action with the laptop off and records an audit entry in the subscription.
4. A support identity is denied, granted time-bound read-only access, reads diagnostics, and is denied again after revocation.

### Formal exit criteria

1. Decision-gate decisions approved.
2. All seven workstreams meet their acceptance criteria with linked evidence.
3. Two controlled live runs reproduce the journey and the selected failures.
4. Test resources and support grants reconciled.
5. Planning outputs in §4 approved, or explicitly carried forward by the approver.
6. The approver records the M1 decision.

Mocks, Azure VM creation alone, implementation alone or a demo do not satisfy these criteria.

## 6. Workstreams

Each workstream is an ADO feature under the M1 epic. Work items are created in ADO; task-level work and bugs are GitHub issues linked from ADO.

### 6.1 Approve the proof inputs

**Outcome.** What M1 proves, and with which assets, identities and tools, is fixed before build work starts.

**Deliverables.** Representative recipe manifest · permission and resource layout · test plan with safe failure steps and a cleanup runbook · tech stack and repository decision.

**Acceptance**
- The asset owner approves a manifest of recipe, image, scripts, dependencies and rights. Missing assets are named blockers, not replaced by a generic image.
- Allowed and denied actions for the developer, operator, setup and support identities are approved.
- The test plan maps every exit criterion to cases, identities, expected results and cleanup. Live tests are blocked until it is approved.
- The tech stack decision names the language, repository and prototype components approved for reuse. Only approved components are reused.

**Depends on.** Access to the v1 recipe and scripts.

### 6.2 Provision a VM

**Outcome.** The product CLI creates a real, attributable VM from the representative recipe.

**Deliverables.** Shared core and CLI skeleton with CI and packaging for Windows, macOS and Linux · sign-in and subscription context checks · resolution of the real recipe assets · VM creation with a record of every resource created.

**Acceptance**
- A clean checkout builds and runs on each selected workstation OS in CI. The CLI's machine-readable output format is versioned.
- Wrong tenant, wrong subscription and denied scopes are rejected before anything changes.
- Missing, unauthorised or mismatched assets block creation; nothing is silently substituted.
- The created VM matches the manifest and is tagged with its owner and operation. No public IP is created by default. Failures name the stage and any leftover resources.

**Depends on.** 6.1; the decision on keeping setup running when the client disconnects.

### 6.3 Durable setup and recovery

**Outcome.** Setup keeps running after the client leaves, real customization runs, and any client can recover status and logs.

**Deliverables.** Setup-state and script-execution decisions · durable operation state · real customization with team and user scripts · status and logs in both clients · recovery from interruptions.

**Acceptance**
- Setup completes after the client exits. A fresh client on another machine sees the same operation and status.
- A restart of the setup service, lost responses and two clients acting at once cause no duplicate VMs and no replay of scripts that are unsafe to repeat.
- A failing script marks customization **Failed** and keeps the VM and its logs for inspection.
- Logs are shown only to authorised users, with secrets removed. Missing data is shown as missing, never as success.

**Depends on.** 6.2.

### 6.4 Access and honest Ready

**Outcome.** SSH and VS Code both work, and **Ready** means the VM is actually usable.

**Deliverables.** Client and readiness design · SSH access · VS Code remote workspace · composed Ready status · a research spike on sign-in without long-lived credentials.

The sign-in spike covers headless sign-in and short-lived guest credentials to de-risk the M2 requirement for sign-in without personal access tokens.

**Acceptance**
- On each selected combination, the CLI runs a command over SSH and VS Code opens a remote workspace.
- **Ready** requires completed setup plus working SSH and VS Code. Any of these failing prevents Ready.
- Reconnecting never re-provisions, stops or deallocates the VM.
- The sign-in spike report is submitted for M2 planning. It does not change M1 scope.

**Depends on.** 6.2, 6.3.

### 6.5 Operator without the laptop

**Outcome.** One maintenance action runs on a schedule under a scoped identity, with no developer laptop involved.

**Deliverables.** Operator design decision · deployed operator with a scoped identity · one maintenance action · failure handling.

**Acceptance**
- Proposed action: periodic Linux patching that skips stopped VMs and holds reboots during active SSH sessions.
- With the laptop off, the action runs and its result is observed on the VM, not only as a command return code.
- Disabled, ineligible and unowned VMs stay unchanged. Tampered or untrusted maintenance plans are rejected.
- Each action leaves an audit entry in the subscription.

**Depends on.** The setup-state decision (decided together).

### 6.6 Local diagnostics and support access

**Outcome.** Diagnostics stay in the subscription, and support access is explicit and temporary.

**Deliverables.** Diagnostics and support-access decision · local collection and query · support grant proof · telemetry outage proof.

**Guidance.** Follow the [governing diagnostics and fleet-observability direction, dated 2026-11-18](tdcv2-roadmap.md#diagnostics-and-fleet-observability) and [architecture §2.6](../tuxlet-architecture.md#26-central-observability-log-analytics--monitor). M1 defines the export boundary and privacy requirements; it does not require the full central fleet platform.

**Acceptance**
- Setup, operational and security signals can be queried in the subscription by intended readers only.
- A support identity is denied before, outside and after a grant. During a grant it has read-only access to approved data only.
- A telemetry outage is visible and kept separate from VM status. No lossless buffering is claimed.
- The export boundary and privacy requirements are recorded. Exported signals, privacy, access and consent controls, and ingestion costs are explicit decisions required before any cross-subscription export; mechanisms and exact policy remain open.

**Depends on.** 6.1.

### 6.7 Proof and cleanup

**Outcome.** Repeatable evidence, clean resources and a recorded gate decision.

**Deliverables.** Test harness and runbook · safe cleanup · two controlled runs · gate report.

**Acceptance**
- Every exit criterion has inputs, expected results and an evidence location.
- Two controlled live runs complete from recorded inputs; any differences are explained.
- Every test resource and support grant is reconciled. Shared resources and v1 VMs are untouched.
- The approver reviews the gate report and records the M1 decision.

**Depends on.** All other workstreams.

## 7. Decisions needed

Listed in the order they are needed.

| Decision | Options | How it gets decided | Needed by |
|---|---|---|---|
| Tech stack and repository: language for the core and CLI, product repository, and prototype components to reuse | TypeScript core + CLI; Rust CLI prototype; reuse of the existing TypeScript extension | Decision record | Before any build work |
| Representative recipe for the proof | A general-purpose recipe that uses team **and** user scripts, a private dependency and a v1 maintenance policy (Proposed) | Asset owner approves the manifest | Before asset work |
| Permission and resource layout | One resource group; shared + per-user resource groups | Identity and policy reviewers approve allowed and denied actions | Before sign-in work |
| Keeping setup running when the client disconnects: where setup runs and where its state is stored | Local client + resource tags; subscription-local service + store; hybrid | 1–2 week spike running the coordination tests (two clients, client/operator collision, lost completion, partial deletion) against at least two options | Before provisioning work |
| Running existing team and user scripts under the new recipe model | Governed script action; defer the closed recipe model; narrow the baseline (needs approval) | Joint review with the recipe-storage design | Before customization work |
| How the VS Code extension and CLI share logic, and when a VM counts as Ready | Extension calls the CLI (working assumption); extension uses the core library | Decided with the tech stack | Before access work |
| Maintenance operator design: where it runs, what triggers it, how its plans are trusted | Serverless host vs automation service; update service vs run-command | Permission experiment; decided with the setup-state decision | Before operator deployment |
| Diagnostics and support access: local storage, temporary support access, export boundary and privacy requirements | Per-subscription log workspace; resource-scoped read role; time-bound delegated grant | Prototype grant expiry and revocation; privacy review; record export boundary and privacy requirements under the governing direction in §6.6 | Before signal collection; export decisions agreed before any export |
| Placing customer requirements in milestones (first pass) | First release; later milestone; reclassify with the requirement owner | Placement table confirmed by the requirement authors | Decision gate (final at M1 exit) |

## 8. Risks and dependencies

| Risk | Impact | Mitigation |
|---|---|---|
| The setup-state or script-execution decision slips or forces rework | High | Time-boxed spikes in phase 1; no build on the critical path before the decision |
| No test subscription or spending approval | High | Entry item; request now |
| The representative recipe needs private assets that cannot be used outside the v1 shared pool | Medium | Choose a recipe with known dependencies; record blockers instead of substituting |
| The TDC-owned subscription hides problems that customer subscriptions would show | Medium | BYOS role model and no TDC-only permissions on the v2 path |
| Sign-in and device-compliance dependencies outside the project surface late | Medium | Sign-in spike in M1; results feed M2 planning |

## 9. Tracking

- M1 epic and workstream features: ADO (link TBD). Work items under them in ADO; task-level work and bugs as GitHub issues linked from ADO.
- Live status is in ADO and GitHub. This document changes only when scope or acceptance changes.

