# Milestone 3 — Migrate existing VMs and retire v1

| | |
|---|---|
| **Owner** | M3 owner (engineering lead) |
| **Last updated** | 2026-11-18 |
| **Related** | [Roadmap](tdcv2-roadmap.md) · [Milestone 2](tdcv2-milestone-2.md) · [Milestone 4](tdcv2-milestone-4.md) |

**Labels.** **Agreed** = agreed direction. **Proposed** = recommended here. **Open** = not yet decided.

---

## 1. Summary

**Objective.** Migrate existing v1 Linux VMs into TDC-owned v2 in small, incremental groups, then retire v1 for Linux (Agreed).

**Why it matters.** v1 is hard to maintain. Retiring it leaves one system to operate, and v2 can keep changing quickly while TDC controls every subscription.

**Timing.** Not scheduled yet; target date to be set after M1. Cannot start before the M2 production release; read-only preparation can start during M2.

**Before / after.** Follows M2 (v1 parity and release). Followed by M4 (BYOS and team-by-team moves).

## 2. Scope

| In scope | Out of scope (where it goes) |
|---|---|
| Readiness review of v2 after the M2 release | Automatic or all-at-once migration |
| Inventory, ownership and migration readiness of v1 Linux VMs | Moving VMs to customer subscriptions (M4) |
| Migration method, data protection and single ownership | Windows VMs, Dev Box, new images |
| Rehearsal, then migration groups | Assuming a migration is an Azure resource move |
| Stability, handoff and v1 retirement for Linux | |
| Full central fleet observability as an independently tracked and accepted workstream (§9.1) | Making central fleet delivery a migration, v1-retirement or M3-exit dependency |

## 3. Entry checklist

| Item | Status |
|---|---|
| M2 production release accepted | Open |
| Readiness criteria for starting migration, and their approvers, agreed | Open |
| Working v1 test environment for migration and retirement work | Open |
| Read-only inventory and VM-to-recipe mapping (can start during M2) | Open |

## 4. Approach, sequence and gates

### Migration approach

- **New VMs first (Agreed).** New Linux VMs are on v2 from the M2 release; existing VMs follow in groups.
- **Small, incremental groups (Agreed).** Each group's results decide whether the next one starts.
- **How groups are formed (Open).** Size and grouping, for example by team.
- **User communication (Agreed).** Users are told their VM is being **upgraded**, with advance notice.
- **User data (Open).** Whether the migration keeps user data, or users save their work before the VM is recreated. This depends on the migration method.
- **v1 fallback (Agreed in principle).** New v1 creation is blocked with an authorised override from the M2 release; the override is removed at v1 retirement.

### Sequence and gates

| Phase | Gate |
|---|---|
| 1. Prepare (during M2, read-only) | Inventory and mapping complete |
| 2. Decide | Readiness and eligibility decision recorded |
| 3. Build | Migration path works on disposable resources |
| 4. Rehearse | First group approved |
| 5. Migrate in groups | Each group's results approve the next |
| 6. Close and retire v1 | Every existing v1 Linux VM migrated to v2; the previous v1 Linux solution shut down |

## 5. Exit criteria

### What "done" looks like

1. A user in a migration group is notified in advance and, after the migration, has a working VM managed by v2 with SSH and VS Code access.
2. No VM is ever managed by both v1 and v2.
3. A failed migration is recovered within agreed limits.
4. Every existing v1 Linux VM has migrated to v2. Any VM that cannot yet migrate blocks M3 completion.
5. v1 Linux creation is refused with guidance to v2, and the previous v1 Linux solution is shut down after all existing v1 Linux VMs have migrated.

### Formal exit criteria

1. Every existing v1 Linux VM migrated to v2, with recorded evidence. No Linux VMs remain on v1.
2. Migrated VMs have working access, preserved protections and a single manager.
3. Operating ownership and runbooks handed over.
4. v1 creation override removed; v1 Linux services shut down after all existing v1 Linux VMs have migrated.

## 6. Workstreams

These workstreams cover migration and v1 retirement. The central fleet workstream in §9.1 is scheduled separately and adds no gate to them.

### 6.1 Readiness and eligibility

**Outcome.** Evidence that v2 is reliable enough, and migration readiness recorded for every v1 Linux VM.

**Deliverables.** Readiness decision · VM ownership, readiness and blocker records.

**Acceptance**
- The readiness decision is recorded. Each VM has an owner, readiness status and any migration blockers recorded.
- Blockers are resolved before M3 can close.

**Depends on.** M2 release evidence; v1 data access.

### 6.2 Method and protection

**Outcome.** An approved migration method with backup, recovery limits and single ownership.

**Deliverables.** Migration method · approved protection and recovery limits · v1 management fencing.

**Acceptance**
- A method is chosen: keep the VM in place or recreate it. Protection and recovery limits are approved.
- v1 is prevented from managing migrated VMs.

**Depends on.** Capacity decision; reusing existing subscriptions makes in-place migration realistic.

### 6.3 Migration path

**Outcome.** Tooling checks, fences, migrates and reconciles each VM.

**Deliverables.** Preflight, fencing, migration and reconciliation tooling.

**Acceptance**
- Preflight, fencing, migration and reconciliation work on disposable resources.

**Depends on.** Method and protection.

### 6.4 Rehearsal and migration groups

**Outcome.** Groups migrate with notice, acceptance and controlled advancement.

**Deliverables.** Rehearsal · user communication · group acceptance and results.

**Acceptance**
- The rehearsal passes. Each group's users accept working VMs, and each group's results are recorded before the next starts.

**Depends on.** Migration path; user communication.

### 6.5 Stability and handoff

**Outcome.** Migrated VMs are stable and operated by v2 owners.

**Deliverables.** Stability evidence · runbooks · operating ownership handoff.

**Acceptance**
- Stability evidence is recorded, and runbooks and ownership are handed over.

**Depends on.** Migration groups.

### 6.6 v1 retirement

**Outcome.** The previous v1 Linux solution is shut down.

**Deliverables.** Completed migration · removal of the v1 creation override · v1 Linux shutdown.

**Acceptance**
- Every existing v1 Linux VM has migrated to v2. The v1 creation override is removed, new v1 creation is blocked at every entry point, and v1 Linux services are shut down.

**Depends on.** All groups complete; confirmation of any other v1 users.

## 7. Decisions needed

| Decision | Status | Needed by |
|---|---|---|
| How new v1 creation is blocked, including requests arriving through upstream services that call v1 | Agreed in principle; mechanism Open | Before the M2 release |
| Readiness criteria for starting migration, and their approvers | Open | M3 entry |
| Working v1 test environment | Open | M3 entry |
| Migration method: keep the VM in place or recreate it | Open; depends on the capacity decision | Before building the migration path |
| Whether the migration keeps user data | Open | Before rehearsal |
| Migration groups: size and grouping | Open | Before rehearsal |
| Resolving migration blockers, including VMs without identified owners | Open; unresolved blockers prevent M3 completion | Before the affected VM migrates |
| Whether v1 serves anything besides Linux VMs, which would limit retirement to the Linux path | Open | Before v1 retirement |

## 8. Risks and dependencies

| Risk | Impact | Mitigation |
|---|---|---|
| Pressure to migrate before v2 is proven | High | Readiness gate; each group gates the next |
| Large data disks make backup or data transfer impractical | High | Choose a method per class of VM; resolve backup and data-transfer blockers before migration; affected VMs block M3 completion until migrated |
| Many VMs with unknown owners | Medium | Assign responsibility for resolving ownership; affected VMs block M3 completion until migrated |
| Users migrated here move again if their team later chooses BYOS | Medium | Explain both steps up front; reuse M3 tooling in M4 |
| v1 and v2 run side by side until the last group | Medium | Small, frequent groups; v1 creation limited to the authorised override |
| Changes to v1 alter how it can be fenced off | Medium | Re-check fencing points before building the migration path |

## 9. Related work

### 9.1 Full central fleet observability (independent workstream)

**Outcome.** Schedule full central fleet observability during M3, separately from VM migration and v1 retirement, under the [governing direction, dated 2026-11-18](tdcv2-roadmap.md#diagnostics-and-fleet-observability) and [architecture §2.6](../tuxlet-architecture.md#26-central-observability-log-analytics--monitor). Detailed diagnostics remain in the hosting subscription; the central plane receives only agreed fleet-health signals.

**Ownership and acceptance.** Track this as a separate ADO workstream. Name its delivery and operating owners and record its scope and acceptance criteria before implementation; record its acceptance decision independently of migration and retirement.

**Export preconditions.** Agree the exported signals, privacy, access and consent controls, and ingestion costs before any cross-subscription export. Mechanisms and exact policy remain open. M2 still requires production-ready diagnostics and operational cross-subscription service-level measurement with release evidence.

**Nondependency.** Central fleet delivery is not a prerequisite for starting or finishing VM migration, retiring v1, or closing M3. It is not part of "all groups complete" in the v1-retirement dependency in §6.6 and adds no M3 exit criterion. If central work remains open when migration and retirement finish, continue tracking and accepting it independently; do not hold M3 open for it.

## 10. Tracking

- M3 work items: ADO (link TBD); task-level work and bugs as GitHub issues linked from ADO.
- Central fleet observability: a separate ADO workstream with its own delivery and operating owners, acceptance criteria and acceptance decision (§9.1), independent of the migration and retirement gates.
- Live status is in ADO and GitHub. This document changes only when scope or acceptance changes.

