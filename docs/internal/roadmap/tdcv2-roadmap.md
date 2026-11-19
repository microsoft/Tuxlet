# TDCv2 roadmap

| | |
|---|---|
| **Owner** | Roadmap owner (engineering lead) |
| **Last updated** | 2026-11-18 |
| **Related** | [Milestone 1](tdcv2-milestone-1.md) · [Milestone 2](tdcv2-milestone-2.md) · [Milestone 3](tdcv2-milestone-3.md) · [Milestone 4](tdcv2-milestone-4.md) |

**Labels.** **Agreed** = agreed direction. **Proposed** = recommended in this document. **Open** = not yet decided.

---

## 1. Summary

Early January 2027 is the proposed target for a working, nonproduction M1 proof only—not the production release, existing-VM migration, or BYOS. Dates for M2–M4 will be set after M1, using updated effort estimates.

For the overall plan, read this summary and the [milestone table](#3-milestones). The linked milestone documents contain delivery details and acceptance criteria.

TDCv2 moves Linux developer VM management out of a central service and into the developer's tools (a shared core library, a CLI and a thin VS Code extension) and into the subscription that hosts the VMs. A subscription-local operator handles maintenance without the developer's laptop, and diagnostics stay in the hosting subscription.

**Delivery order (Agreed):** prove the workflow → reach v1 parity and release v2 in TDC-owned subscriptions → migrate existing v1 VMs into v2 and retire v1 → open bring-your-own-subscription (BYOS) and move teams one at a time.

**Why this order (Agreed):** v1 is hard to maintain, so retiring it early pays off; and while TDC controls every subscription, v2's services and API can change quickly before customers depend on BYOS.

Partners can start contributing once M1 is done.

## 2. Goals and non-goals

### 2.1 Goals

| Goal | Measured by |
|---|---|
| Remove the central capacity and role-assignment ceiling for Linux VMs | v2 runs across several TDC-owned subscriptions with headroom; no dependency on the v1 central pool after v1 retirement |
| Preserve what existing Linux users rely on | Every v1 Linux recipe, team/user script, lifecycle operation and effective maintenance policy has an evidenced outcome |
| Make the environment honest and recoverable | Ready only when setup, SSH and VS Code all work; setup survives the client leaving; failures name the stage |
| Keep diagnostics in the hosting subscription | Support access is explicit, time-bound and revocable; access in TDC-owned subscriptions is limited to named operator roles and audited |
| Retire v1 for Linux | Every existing v1 Linux VM migrated to v2; the previous v1 Linux solution shut down |

### 2.2 Non-goals

- Windows guests or a Dev Box backend.
- Recreating v1 pooling.
- New images or recipes beyond the v1 Linux baseline.
- Ephemeral or agent-pool VMs; GPU; alternative remote-display clients.
- Production use of v2 before the Milestone 2 production release.
- BYOS before Milestone 4 (Agreed).

## 3. Milestones

```mermaid
graph LR
    M1["M1: Working Linux VM proof—not production"] --> M2["M2: Production release for new Linux VMs"]
    M2 --> M3["M3: Migrate all existing v1 Linux VMs and retire v1 for Linux"]
    M3 --> M4["M4: BYOS release and opt-in team-by-team moves"]
```

| Milestone | Objective | Exit (top line) | Indicative timing |
|---|---|---|---|
| [**M1** Working Linux VM proof—not production](tdcv2-milestone-1.md) | One real, end-to-end Linux workflow on the v2 architecture, in a TDC-owned subscription run the v2 way | Blocking decisions recorded; two controlled live runs of the full journey; planning outputs approved | Proposed: early January 2027 |
| [**M2** Production release for new Linux VMs](tdcv2-milestone-2.md) | Full v1 Linux parity plus VM-level customer requirements; internal pilot; production release in TDC-owned subscriptions | Pilot accepted; production release approved; v2 is the default for **new** Linux VMs | Not scheduled yet; target date to be set after M1. |
| [**M3** Migrate all existing v1 Linux VMs and retire v1 for Linux](tdcv2-milestone-3.md) | Migrate existing v1 VMs into TDC-owned v2 in small groups; retire v1 for Linux | Every existing v1 Linux VM migrated to v2; v1 creation removed; the previous v1 Linux solution shut down | Not scheduled yet; target date to be set after M1. |
| [**M4** BYOS release and opt-in team-by-team moves](tdcv2-milestone-4.md) | Teams can run v2 in their own subscriptions; teams that want this move one at a time | BYOS available; every team has a recorded target; BYOS teams moved | Not scheduled yet; target date to be set after M1. |

### Why this order

| Benefits | Costs |
|---|---|
| v1 is retired sooner | Teams that later choose BYOS move twice |
| v2 services and API can change quickly while TDC controls every subscription | TDC carries compute cost and quota for the whole fleet until M4 |
| Problems are found before customers depend on BYOS | Problems specific to customer subscriptions surface later; M1 and M2 use the BYOS role model to limit this |
| Migrations can be small and incremental | Two customer requirements (customer-subscription default; a limited TDC-hosted pool) are met later than written and need sign-off from their authors |

### BYOS work start

BYOS work can start when both conditions are met: there is confidence that migration and decommissioning of the previous solution can be completed, and an engineer is available who is not needed for that work. Migration and decommissioning remain the priority. Completing M3 is not required before BYOS work starts. BYOS availability requires the [M3 migration and v1-retirement exit criteria](tdcv2-milestone-3.md#5-exit-criteria) to have passed.

## 4. Cross-cutting direction

### Diagnostics and fleet observability

**Governing direction — 2026-11-18.** Detailed diagnostics stay in the hosting subscription. The central Log Analytics / Monitor plane receives only agreed fleet-health signals; this does not mean exporting every diagnostic log. [Architecture §§2.5–2.6](../tuxlet-architecture.md#25-in-sub-service-azure-automation--functions--mi) describes this split.

- [M1](tdcv2-milestone-1.md#66-local-diagnostics-and-support-access) proves local diagnostics and temporary support access, and defines the export boundary and privacy requirements.
- [M2](tdcv2-milestone-2.md#4-approach-sequence-and-gates) delivers production-ready diagnostics and cross-subscription service-level measurement with evidence sufficient for release. Nothing essential to safe production operation is deferred.
- [Full central fleet observability](tdcv2-milestone-3.md#91-full-central-fleet-observability-independent-workstream) is scheduled during M3 as a separately owned, tracked and accepted workstream. Its delivery must not block starting or finishing VM migration, retiring v1, or closing M3.

Before any cross-subscription export, the exported signals, privacy, access and consent controls, and ingestion costs must be agreed. Mechanisms and exact policy remain open; this direction does not decide the signal inventory, payload, retention, opt-in default or bill payer.

## 5. Open decisions

M1 decisions are in [Milestone 1 §7](tdcv2-milestone-1.md#7-decisions-needed). These shape M2–M4, listed in the order they are needed.

| Decision | Status | Needed by |
|---|---|---|
| Customer requirement placement: requirement authors confirm which requirements block the M2 release and which block BYOS | Proposed, pending confirmation | M1 exit |
| Supporting capability applicability and disposition | Open; M2 inventories are in [core operations](tdcv2-milestone-2.md#91-core-operation-and-client-coverage-inventory) and [supporting capabilities](tdcv2-milestone-2.md#92-supporting-capability-classification-and-treatment) | M2 Baseline complete |
| Optional new-user-facing actions: restart, hibernate, resize and full-VM rebuild, with the same choices in both clients | Open | M1 exit |
| ARM64 VM support in the first release | Open | M1 exit |
| Exported fleet-health signals, privacy, access and consent controls, and ingestion costs | Open; M1 defines the export boundary and privacy requirements | Before any cross-subscription export |
| TDC-hosted capacity: how many subscriptions, reuse or replace the current ones, securing compute and funding | Open. Proposed: spread v2 across several subscriptions and shut down the old ones after v1 retirement | Before M2 planning |
| How service levels are measured across subscriptions | Open; operational measurement and evidence required for the M2 release | Before M2 pilot acceptance |
| How new v1 creation is blocked, including requests arriving through upstream services that call v1 | Agreed in principle (block with an authorised override); mechanism Open | Before the M2 release |
| Whether one design-partner customer subscription is allowed before M4 | Open | Before the M2 release |
| A working v1 test environment for the migration and retirement work | Open | Before M3 |
| Migration groups: size and grouping (for example, by team) | Open | Before M3 rehearsal |
| Whether the migration keeps user data, or users save their work before the VM is recreated | Open; depends on the M3 migration method | Before M3 rehearsal |

## 6. Top risks

| Risk | Impact | Mitigation |
|---|---|---|
| The setup-state or script-execution decision forces rework | High | Decide at the M1 decision gate, backed by a spike |
| Compute for TDC-owned v2 subscriptions not yet secured; per-subscription role-assignment limits | High | Capacity plan early in M2; several subscriptions; move compute across as v1 shrinks |
| Headless sign-in and device compliance depend on platform deliveries outside this project, and gate the M2 pilot | High | M1 spike; named dependency owners with dated commitments; agreed fallback before M2 planning |
| Migration groups start before v2 is stable enough | High | Each group gates the next; temporary authorised v1 fallback during migration; M3 remains open until every existing v1 Linux VM has migrated |
| Teams that choose BYOS move twice | Medium | Explain both steps up front; reuse M3 tooling and protection for M4 moves |
| Customer-subscription problems (permissions, policies, quota, private assets) surface late | Medium | No TDC-only permissions on the v2 path; consider one design-partner subscription before M4 |

## 7. Tracking and where details live

- **Tracking (Agreed):** epics, features and PBIs in ADO, rolling up to KRs; task-level work and bugs as GitHub issues linked from ADO. Whether PBIs later move to GitHub will be revisited.
- **Milestone detail:** workstreams and acceptance criteria are in the milestone documents. Work-item detail, evidence and live status are in ADO and GitHub.
- **Repository (Agreed):** after review, these documents move to the project repository by pull request.

