# Milestone 3 — Migrate existing VMs and retire v1

| | |
|---|---|
| **Status** | Draft for review |
| **Owner** | M3 owner (engineering lead) |
| **Last updated** | 2026-11-10 |
| **Related** | [Roadmap](tdcv2-roadmap.md) · [Milestone 2](tdcv2-milestone-2.md) · [Milestone 4](tdcv2-milestone-4.md) |

**Labels.** **Agreed** = agreed in the 2026-11-10 engineering sync. **Proposed** = recommended here; approval pending. **Open** = not yet decided.

---

## 1. Summary

**Objective.** Migrate existing v1 Linux VMs into TDC-owned v2 in small, incremental groups, then retire v1 for Linux (Agreed).

**Why it matters.** v1 is hard to maintain. Retiring it leaves one system to operate, and v2 can keep changing quickly while TDC controls every subscription.

**Timing.** Set at M1 exit. Cannot start before the M2 production release; read-only preparation can start during M2.

**Before / after.** Follows M2 (v1 parity and release). Followed by M4 (BYOS and team-by-team moves).

## 2. What "done" looks like

1. A user in a migration group is notified in advance and, after the migration, has a working VM managed by v2 with SSH and VS Code access.
2. No VM is ever managed by both v1 and v2.
3. A failed migration is recovered within agreed limits.
4. Every v1 Linux VM is migrated or resolved (deleted by its owner, or an approved exception).
5. v1 Linux creation is refused with guidance to v2, and v1 Linux services are shut down or handed over.

## 3. Scope

| In scope | Out of scope (where it goes) |
|---|---|
| Readiness review of v2 after the M2 release | Automatic or all-at-once migration |
| Inventory, ownership and eligibility of v1 Linux VMs | Moving VMs to customer subscriptions (M4) |
| Migration method, data protection and single ownership | Windows VMs, Dev Box, new images |
| Rehearsal, then migration groups | Assuming a migration is an Azure resource move |
| Stability, handoff and v1 retirement for Linux | |

## 4. Migration approach

- **New VMs first (Agreed).** New Linux VMs are on v2 from the M2 release; existing VMs follow in groups.
- **Small, incremental groups (Agreed).** Each group's results decide whether the next one starts.
- **How groups are formed (Open).** Size and grouping, for example by team.
- **User communication (Agreed).** Users are told their VM is being **upgraded**, with advance notice.
- **User data (Open).** Whether the migration keeps user data, or users save their work before the VM is recreated. This depends on the migration method.
- **v1 fallback (Agreed in principle).** New v1 creation is blocked with an authorised override from the M2 release; the override is removed at v1 retirement.

## 5. Entry checklist

| Item | Status |
|---|---|
| M2 production release accepted | Open |
| Readiness criteria for starting migration, and their approvers, agreed | Open |
| Working v1 test environment for migration and retirement work | Open |
| Read-only inventory and VM-to-recipe mapping (can start during M2) | Open |

## 6. Epics

| Epic | Outcome | Done when | Main dependencies |
|---|---|---|---|
| **Readiness and eligibility** | Evidence that v2 is reliable enough, and a list of which VMs can migrate | Readiness decision recorded; every v1 Linux VM classified as eligible, deferred or excluded, with reasons | M2 release evidence; v1 data access |
| **Method and protection** | An approved migration method with backup, recovery limits and single ownership | Method chosen (keep the VM in place or recreate it); protection and recovery limits approved; v1 is prevented from managing migrated VMs | Capacity decision (reusing existing subscriptions makes in-place realistic) |
| **Migration path** | Tooling that checks, fences, migrates and reconciles each VM | Preflight, fencing, migration and reconciliation work on disposable resources | Method and protection |
| **Rehearsal and migration groups** | Groups migrate with notice, acceptance and controlled advancement | Rehearsal passed; each group's users accept working VMs; each group's results recorded before the next starts | Migration path; user communication |
| **Stability and handoff** | Migrated VMs are stable and operated by v2 owners | Stability evidence recorded; runbooks and ownership handed over | Migration groups |
| **v1 retirement** | v1 no longer manages Linux VMs | v1 creation override removed; new v1 creation blocked at every entry point; v1 Linux services shut down or handed over | All groups complete; confirmation of any other v1 users |

## 7. Decisions needed

| Decision | Status | Needed by |
|---|---|---|
| How new v1 creation is blocked, including requests arriving through upstream services that call v1 | Agreed in principle; mechanism Open | Before the M2 release |
| Readiness criteria for starting migration, and their approvers | Open | M3 entry |
| Working v1 test environment | Open | M3 entry |
| Migration method: keep the VM in place or recreate it | Open; depends on the capacity decision | Before building the migration path |
| Whether the migration keeps user data | Open | Before rehearsal |
| Migration groups: size and grouping | Open | Before rehearsal |
| Handling VMs that cannot be migrated (exceptions, owner deletion) | Open | Before the first group |
| Whether v1 serves anything besides Linux VMs, which would limit retirement to the Linux path | Open | Before v1 retirement |

## 8. Sequence and gates

| Phase | Gate |
|---|---|
| 1. Prepare (during M2, read-only) | Inventory and mapping complete |
| 2. Decide | Readiness and eligibility decision recorded |
| 3. Build | Migration path works on disposable resources |
| 4. Rehearse | First group approved |
| 5. Migrate in groups | Each group's results approve the next |
| 6. Close and retire v1 | Every v1 Linux VM resolved; v1 Linux retired |

## 9. Exit criteria

1. Every v1 Linux VM migrated or resolved, with a recorded outcome.
2. Migrated VMs have working access, preserved protections and a single manager.
3. Operating ownership and runbooks handed over.
4. v1 creation override removed; v1 Linux services shut down or handed over.

## 10. Risks and dependencies

| Risk | Impact | Mitigation |
|---|---|---|
| Pressure to migrate before v2 is proven | High | Readiness gate; each group gates the next |
| Large data disks make backup or data transfer impractical | High | Method per class of VM; staying on v1 until an approved exception is a valid outcome |
| Many VMs with unknown owners | Medium | Exclude and assign a reassessment owner |
| Users migrated here move again if their team later chooses BYOS | Medium | Explain both steps up front; reuse M3 tooling in M4 |
| v1 and v2 run side by side until the last group | Medium | Small, frequent groups; v1 creation limited to the authorised override |
| Changes to v1 alter how it can be fenced off | Medium | Re-check fencing points before building the migration path |

## 11. Tracking

- M3 epics: ADO (link TBD). Features and work items in ADO; task-level work and bugs as GitHub issues linked from ADO.
- Live status is in ADO and GitHub. This document changes only when scope or acceptance changes.

## 12. Change log

| Date | Change |
|---|---|
| 2026-11-10 | Rewritten in the simplified milestone format. Migration is now a committed phase after the M2 release, into TDC-owned v2, followed by v1 retirement (Agreed). Work-item detail left to ADO and the previous version. |
