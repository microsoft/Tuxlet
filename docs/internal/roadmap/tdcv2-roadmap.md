# TDCv2 roadmap

| | |
|---|---|
| **Status** | Draft for approval |
| **Owner** | Roadmap owner (engineering lead) |
| **Approvers** | Engineering manager; engineering leads (approval not yet recorded) |
| **Last updated** | 2026-11-10 |
| **Related** | [Milestone 1](tdcv2-milestone-1.md) · [Milestone 2](tdcv2-milestone-2.md) · [Milestone 3](tdcv2-milestone-3.md) · [Milestone 4](tdcv2-milestone-4.md) |

**Labels.** **Agreed** = agreed in the 2026-11-10 engineering sync. **Proposed** = recommended in this document; approval pending. **Open** = not yet decided. Unlabelled content is what this document asks approvers to accept.

---

## 1. Summary

TDCv2 moves Linux developer VM management out of a central service and into the developer's tools (a shared core library, a CLI and a thin VS Code extension) and into the subscription that hosts the VMs. A subscription-local operator handles maintenance without the developer's laptop, and diagnostics stay in the hosting subscription.

**Delivery order (Agreed):** prove the workflow → reach v1 parity and release v2 in TDC-owned subscriptions → migrate existing v1 VMs into v2 and retire v1 → open bring-your-own-subscription (BYOS) and move teams one at a time.

**Why this order (Agreed):** v1 is hard to maintain, so retiring it early pays off; and while TDC controls every subscription, v2's services and API can change quickly before customers depend on BYOS.

**Milestone 1** proves one real Linux workflow end to end. Proposed target: early January 2027. Partners can start contributing once it is done.

## 2. Approval requested

Approvers are asked to accept:

1. The four milestones, their order and objectives (§4).
2. Milestone 1 scope, decisions and exit criteria (§4.1), so work can start now.
3. The top-line exit criteria for Milestones 2–4.
4. The open decisions in §6 and when each is needed.

Dates beyond Milestone 1 are set when Milestone 1 ends, from its effort rebaseline.

## 3. Goals and non-goals

### 3.1 Goals

| Goal | Measured by |
|---|---|
| Remove the central capacity and role-assignment ceiling for Linux VMs | v2 runs across several TDC-owned subscriptions with headroom; no dependency on the v1 central pool after v1 retirement |
| Preserve what existing Linux users rely on | Every v1 Linux recipe, team/user script, lifecycle operation and effective maintenance policy has an evidenced outcome |
| Make the environment honest and recoverable | Ready only when setup, SSH and VS Code all work; setup survives the client leaving; failures name the stage |
| Keep diagnostics in the hosting subscription | Support access is explicit, time-bound and revocable; access in TDC-owned subscriptions is limited to named operator roles and audited |
| Retire v1 for Linux | Every v1 Linux VM migrated or otherwise resolved; v1 Linux services shut down |

### 3.2 Non-goals

- Windows guests or a Dev Box backend.
- Recreating v1 pooling.
- New images or recipes beyond the v1 Linux baseline.
- Ephemeral or agent-pool VMs; GPU; alternative remote-display clients.
- Production use of v2 before the Milestone 2 production release.
- BYOS before Milestone 4 (Agreed).

## 4. Milestones

```mermaid
graph LR
    M1["M1: Prove the workflow"] --> M2["M2: v1 parity and release"]
    M2 --> M3["M3: Migrate v1 VMs and retire v1"]
    M3 --> M4["M4: BYOS and team-by-team moves"]
```

| Milestone | Objective | Exit (top line) | Indicative timing |
|---|---|---|---|
| **M1** Prove the workflow | One real, end-to-end Linux workflow on the v2 architecture, in a TDC-owned subscription run the v2 way | Blocking decisions recorded; two controlled live runs of the full journey; planning outputs approved | Proposed: early January 2027 |
| **M2** Parity and release | Full v1 Linux parity plus VM-level customer requirements; internal pilot; production release in TDC-owned subscriptions | Pilot accepted; production release approved; v2 is the default for **new** Linux VMs | [Set at M1 exit] |
| **M3** Migrate and retire v1 | Migrate existing v1 VMs into TDC-owned v2 in small groups; retire v1 for Linux | Every v1 Linux VM migrated or resolved; v1 creation removed; v1 Linux services shut down | [Set at M1 exit] |
| **M4** BYOS | Teams can run v2 in their own subscriptions; teams that want this move one at a time | BYOS available; every team has a recorded target; BYOS teams moved | [Set at M1 exit] |

### 4.1 Milestone 1 — Prove the workflow

**Objective.** Demonstrate one real Linux developer and operator journey on the v2 architecture: a real representative recipe with its team and user scripts, real identities, both clients, an independent operator and subscription-local diagnostics.

**Where it runs.** A TDC-owned test subscription set up with the BYOS role model (separate administrator, developer, operator, executor and support identities) and no TDC-only permissions on the v2 path, so BYOS needs no redesign later.

**What "done" looks like.** These four demonstrations work, twice, from recorded inputs:

1. A developer creates a VM from the representative recipe with the CLI, closes the laptop, and later sees **Ready** in VS Code on another workstation.
2. A customization failure leaves an inspectable VM and a **Failed** status, not a deleted VM.
3. The operator runs a maintenance action with the laptop off and records an audit entry in the subscription.
4. A support identity is denied, granted time-bound read-only access, reads diagnostics, and is denied again after revocation.

#### In scope / out of scope

| In scope | Out of scope |
|---|---|
| One representative recipe path, including team and user scripts and a private dependency | The full recipe baseline (M2) |
| Selected workstation and guest combinations | Claims for untested combinations |
| CLI and VS Code extension | Default routing of new requests |
| One maintenance action through the operator | Full maintenance parity (M2) |
| Subscription-local diagnostics and a support-grant proof | Production qualification or a released pilot |
| Two controlled live runs and full cleanup | Migrating existing VMs (M3); customer subscriptions (M4); Windows guests |

#### Entry checklist

| Item | Status |
|---|---|
| Roadmap and milestone documents published for review | Done (2026-11-10) |
| M1 owner and decision owners named (tracked in ADO) | Open |
| TDC-owned test subscription with role separation, test identities and spending approval | Open |
| Product repository home agreed (part of the tech stack decision) | Open |

Missing entry items are tracked as blockers; decision work can start without them.

#### Decisions to make first (decision gate)

No build work on the critical path starts before its governing decision is recorded.

| Decision | Options | How it gets decided |
|---|---|---|
| Tech stack and repository: language for the core and CLI, where the code lives, and which prototype code is reused | TypeScript core + CLI; Rust CLI prototype; reuse of the existing TypeScript extension | Decision record before the first build item |
| Keeping setup running when the client disconnects: where setup runs and where its state is stored | Local client + resource tags; subscription-local service + store; hybrid | 1–2 week spike running the coordination tests (two clients, client/operator collision, lost completion, partial deletion) against at least two options |
| Running existing team and user scripts under the new recipe model | Governed script action; defer the closed recipe model; narrow the baseline (needs approval) | Joint review with the recipe-storage design |
| Representative recipe for the proof | A general-purpose recipe that uses team **and** user scripts, a private dependency and a v1 maintenance policy (Proposed) | Asset owner approves a manifest of recipe, image, scripts and rights |
| Permission and resource layout: who may do what, and how resources are grouped | One resource group; shared + per-user resource groups | Identity and policy reviewers approve allowed and denied actions |
| How the VS Code extension and CLI share logic, and when a VM counts as Ready | Extension calls the CLI (working assumption); extension uses the core library | Decided with the tech stack |
| Maintenance operator design: where it runs, what triggers it, and how its plans are trusted | Serverless host vs automation service; update service vs run-command | Permission experiment; decided with the setup-state decision |
| Diagnostics and support access: where signals are stored and how support gets temporary access | Per-subscription log workspace; resource-scoped read role; time-bound delegated grant | Prototype grant expiry and revocation; privacy review |
| Placing customer requirements in milestones (first pass) | First release; later milestone; reclassify with the requirement owner | Placement table confirmed by the requirement authors |

#### Workstreams

| # | Workstream | Outcome | Done when |
|---|---|---|---|
| 1 | Approve the proof inputs | Representative recipe, authority model, test plan and stack are fixed | Decisions above recorded; test plan maps every exit criterion to cases, identities and cleanup |
| 2 | Provision a VM | Shared core and CLI skeleton with CI; real sign-in; resolved assets; attributable VM | Product CLI creates a VM from the resolved manifest; wrong tenant/subscription and denied scopes are rejected; no public IP by default |
| 3 | Durable setup and recovery | Setup continues after the client leaves; real customization runs | Setup completes after the client exits; a fresh client recovers status and logs; restarts cause no duplicate VMs or unsafe script replays |
| 4 | Access and honest Ready | SSH and VS Code both work; Ready is composed | Ready only with setup + SSH + VS Code on each selected combination; reconnecting never re-provisions or stops the VM |
| 5 | Operator without the laptop | One maintenance action under a scoped identity | Proposed action: periodic Linux patching, skipping stopped VMs and holding reboot during active SSH sessions; disabled and unowned targets stay unchanged |
| 6 | Local diagnostics and support access | Signals land in the subscription; support access is explicit | Support is denied before, outside and after a grant; telemetry outages are visible, not silent |
| 7 | Proof and cleanup | Repeatable evidence and clean resources | Two controlled live runs reconciled; every test resource and grant cleaned up; gate report approved |

A research spike on headless sign-in and short-lived guest credentials also runs in M1. It does not change M1 scope; it de-risks the M2 requirement for sign-in without personal access tokens.

#### Sequence

| Phase | Focus | Checkpoint |
|---|---|---|
| 1. Decide | Decision gate; executor, operator and sign-in spikes | Decisions above recorded |
| 2. Foundation | Repository, CI, CLI skeleton, sign-in, asset resolution, test harness | — |
| 3. Vertical slice | Provision → customize → access | First VM created by the product CLI; setup completes after the client exits; Ready on one combination |
| 4. Complete and harden | Status and logs, recovery, operator action, support grants, outage handling, cleanup | Operator action with laptop off; support grant deny/allow/expire/revoke |
| 5. Prove | Two controlled runs; gate report; planning outputs | Two runs reconciled; M1 exit decision |

**Critical path:** stack decision → CLI foundation → sign-in and context → provisioning (needs the executor decision) → durable state → customization → composed Ready → two controlled runs → gate.

#### Start now

These items need no other decision and can start this week:

- [ ] Decide the tech stack, repository and prototype reuse.
- [ ] Run the spike on keeping setup running when the client disconnects, and scope the maintenance operator spike with it.
- [ ] Select the representative recipe with the asset owner.
- [ ] Start the headless sign-in spike.
- [ ] Start the customer-requirements placement review with the requirement authors.
- [ ] Request the TDC-owned test subscription, identities and spending approval.
- [ ] Create the M1 epic and workstream features in ADO.

#### Planning outputs required at M1 exit

| Output | Purpose |
|---|---|
| Release routing and v1 fallback | How new requests route to v2, and how v1 creation is blocked with an authorised override until v1 retirement |
| Operating owners and acceptance targets | Owner roles, pilot acceptance criteria and production acceptance targets for M2 |
| Customer-requirements placement | Every CR item placed in a milestone, a follow-on or reclassified |
| Effort rebaseline | Sets dates for M2–M4; historical estimates are not reused |

#### Exit criteria

1. Decision-gate decisions approved.
2. All seven workstreams meet their done-when criteria with linked evidence.
3. Two controlled live runs reproduce the journey and the selected failures.
4. Test resources and support grants reconciled.
5. Planning outputs approved, or explicitly carried forward by the approver.
6. Approver records the M1 decision.

Mocks, Azure VM creation alone, or a demo do not satisfy these criteria.

### 4.2 Milestone 2 — Parity, pilot and production release

**Objective.** Reach full v1 Linux parity on v2, add the VM-level customer requirements, pilot it, and release v2 to production in TDC-owned subscriptions.

**Epics**

- **Full v1 Linux baseline** — every v1 Linux recipe and team/user script; all ten lifecycle operations; both clients qualified on a published workstation matrix.
- **Maintenance and diagnostics parity** — effective v1 maintenance, expiry and idle policies (including disabled settings); subscription-local diagnostics and bounded support access.
- **VM-level customer requirements** (Proposed placement) — OS and kernel versions that match v1; sign-in on the VM without personal access tokens; device compliance and corporate-network access without manual steps.
- **Pilot and production release** — distribution trust and safeguards; security and privacy reviews; internal pilot with named participants; routing so v2 is the default for new Linux requests.
- **TDC-hosted production capacity** — several TDC-owned subscriptions with headroom, user isolation and audited operator access.

**Gates.** Baseline complete → pilot accepted → production release. Existing VMs stay on v1 until M3.

### 4.3 Milestone 3 — Migrate existing VMs and retire v1

**Objective.** Migrate existing v1 Linux VMs into TDC-owned v2 in small, incremental groups, then retire v1 for Linux. In communications to users, this is called an **upgrade** (Agreed).

**Epics**

- **Readiness and eligibility** — inventory, ownership and eligibility of v1 VMs; reliability review of v2 after the production release. Read-only preparation can start during M2.
- **Migration method and protection** — choose in-place adoption or recreation; backup, fencing so only one system manages each VM, and recovery.
- **Rehearsal and migration groups** — rehearse on disposable resources; run groups with user notice and acceptance; each group gates the next.
- **Stability and handoff** — operating ownership, runbooks and recorded outcomes.
- **v1 retirement** — remove the v1 creation override, block new v1 creation at every entry point, and shut down or hand over v1 Linux services.

New VMs are on v2 from the M2 release; existing VMs follow in groups (Agreed).

### 4.4 Milestone 4 — BYOS and team-by-team moves

**Objective.** Let teams run v2 in their own subscriptions, then move teams that want this one at a time (Agreed).

**Epics**

- **Customer subscription onboarding** — administrator onboarding with preflight checks.
- **Size, policy and budget governance** (Proposed placement) — administrator-approved VM sizes and storage; policy and budget controls.
- **Ownership and incident routing** (Proposed placement) — VM ownership history; security incidents routed to the responsible engineer.
- **BYOS qualification and release** — reviews passed; release decision recorded.
- **Long-term TDC-hosted tier** (Proposed) — individuals and small teams stay in TDC-owned subscriptions under defined eligibility.
- **Team-by-team moves** — consent, a recorded target per team, one manager per VM throughout.

## 5. Why this order

| Benefits | Costs |
|---|---|
| v1 is retired sooner | Teams that later choose BYOS move twice |
| v2 services and API can change quickly while TDC controls every subscription | TDC carries compute cost and quota for the whole fleet until M4 |
| Problems are found before customers depend on BYOS | Problems specific to customer subscriptions surface later; M1 and M2 use the BYOS role model to limit this |
| Migrations can be small and incremental | Two customer requirements (customer-subscription default; a limited TDC-hosted pool) are met later than written and need sign-off from their authors |

## 6. Open decisions

M1 decisions are in §4.1. These shape M2–M4, listed in the order they are needed.

| Decision | Status | Needed by |
|---|---|---|
| Customer requirement placement: requirement authors confirm which requirements block the M2 release and which block BYOS | Proposed, pending confirmation | M1 exit |
| Operations beyond the core ten (restart, hibernate, resize, rebuild, bulk delete) | Open | M1 exit |
| ARM64 VM support in the first release | Open | M1 exit |
| TDC-hosted capacity: how many subscriptions, reuse or replace the current ones, securing compute and funding | Open. Proposed: spread v2 across several subscriptions and shut down the old ones after v1 retirement | Before M2 planning |
| How new v1 creation is blocked, including requests arriving through upstream services that call v1 | Agreed in principle (block with an authorised override); mechanism Open | Before the M2 release |
| Whether one design-partner customer subscription is allowed before M4 | Open | Before the M2 release |
| A working v1 test environment for the migration and retirement work | Open | Before M3 |
| Migration groups: size and grouping (for example, by team) | Open | Before M3 rehearsal |
| Whether the migration keeps user data, or users save their work before the VM is recreated | Open; depends on the M3 migration method | Before M3 rehearsal |

## 7. Top risks

| Risk | Impact | Mitigation |
|---|---|---|
| The setup-state or script-execution decision forces rework | High | Decide at the M1 decision gate, backed by a spike |
| Compute for TDC-owned v2 subscriptions not yet secured; per-subscription role-assignment limits | High | Capacity plan early in M2; several subscriptions; move compute across as v1 shrinks |
| Headless sign-in and device compliance depend on platform deliveries outside this project, and gate the M2 pilot | High | M1 spike; named dependency owners with dated commitments; agreed fallback before M2 planning |
| Migration groups start before v2 is stable enough | High | Each group gates the next; authorised v1 fallback until v1 retirement |
| Teams that choose BYOS move twice | Medium | Explain both steps up front; reuse M3 tooling and protection for M4 moves |
| Customer-subscription problems (permissions, policies, quota, private assets) surface late | Medium | No TDC-only permissions on the v2 path; consider one design-partner subscription before M4 |

## 8. Tracking and where details live

- **Tracking (Agreed):** epics, features and PBIs in ADO, rolling up to KRs; task-level work and bugs as GitHub issues linked from ADO. Whether PBIs later move to GitHub will be revisited.
- **Milestone detail:** features, PBIs, acceptance criteria and evidence are in the milestone documents; live status is in ADO and GitHub, not in these documents.
- **Repository (Agreed):** after review, these documents move to the project repository by pull request.

## 9. Change log

| Date | Change |
|---|---|
| 2026-11-10 | Rewritten as a top-line roadmap. Delivery order changed so that existing v1 VMs are migrated into TDC-owned v2 (M3) before BYOS (M4). Detailed requirements, traceability and work items left to the architecture and milestone documents. Supersedes roadmap v2. |
