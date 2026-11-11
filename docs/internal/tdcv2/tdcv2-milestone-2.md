# Milestone 2 — v1 parity and release

| | |
|---|---|
| **Status** | Draft for review |
| **Owner** | M2 owner (engineering lead) |
| **Last updated** | 2026-11-10 |
| **Related** | [Roadmap](tdcv2-roadmap.md) · [Milestone 1](tdcv2-milestone-1.md) · [Milestone 3](tdcv2-milestone-3.md) |

**Labels.** **Agreed** = agreed in the 2026-11-10 engineering sync. **Proposed** = recommended here; approval pending. **Open** = not yet decided.

---

## 1. Summary

**Objective.** Reach full v1 Linux parity on v2, pilot it, and release it as the default for new Linux VMs in TDC-owned subscriptions.

**Why it matters.** Once new VMs go to v2, existing VMs can be migrated in M3 and v1 retired. Releasing in TDC-owned subscriptions first keeps v2 easy to change before customers depend on BYOS (Agreed).

**Timing.** Set at M1 exit from the effort rebaseline.

**Before / after.** Follows M1 (prove the workflow). Followed by M3 (migrate existing VMs and retire v1).

## 2. What "done" looks like

1. Every v1 Linux recipe, with its team and user scripts, creates a **Ready** VM from both clients, or has an approved replacement or retirement.
2. All ten lifecycle operations work from both clients on the published workstation matrix.
3. v1 maintenance, expiry and idle behaviour, including disabled settings, is observed on v2 with developer laptops off.
4. Named pilot users do real work on v2, sign in on the VM without personal access tokens, and reach corporate resources from a compliant VM.
5. New Linux VM requests go to v2 by default; v1 creation is available only through an authorised override.

## 3. Scope

| In scope | Out of scope (where it goes) |
|---|---|
| Every v1 Linux recipe and its team and user scripts | Migrating existing v1 VMs (M3) |
| The ten lifecycle operations in both clients | Customer subscriptions and administrator governance (M4) |
| v1 Linux maintenance, expiry and idle parity | Windows VMs, Dev Box, pooling, new images beyond the v1 baseline |
| Subscription-local diagnostics with v1 signal coverage; support access | Automatic fallback to v1 when v2 fails |
| OS and kernel versions, sign-in without personal access tokens, device compliance and corporate-network access (Proposed placement) | |
| Internal pilot with named participants | |
| Production release in several TDC-owned subscriptions | |

## 4. Entry checklist

| Item | Status |
|---|---|
| M1 accepted, or carry-forward approved for named items | Open |
| Release routing and v1 fallback approved (M1 planning output) | Open |
| Pilot acceptance criteria and production acceptance targets approved (M1 planning output) | Open |
| Customer-requirements placement approved (M1 planning output) | Open |
| Owners named for delivery, operations, support and policy | Open |
| TDC-owned subscription with quota and a named budget owner | Open |

Read-only inventory of the v1 baseline can start before entry (Proposed: during M1).

## 5. Epics

| Epic | Outcome | Done when | Main dependencies |
|---|---|---|---|
| **Full v1 Linux baseline** | An authoritative, dated inventory of v1 Linux recipes, scripts, maintenance policies and signals, and every recipe working on v2 | Every baseline item has a reviewed outcome with evidence; private assets usable in the hosting subscription or recorded as blockers | M1 setup and script decisions; asset owners |
| **Lifecycle operations and clients** | All ten operations; both clients qualified | Every operation works from both clients on each tested combination; untested combinations labelled as such | Client and readiness design |
| **Maintenance and diagnostics parity** | The operator covers patching, reboot, expiry, notifications and idle; diagnostics match v1 coverage | Every effective policy branch observed with laptops off; signal coverage checked against the inventory; support grants work | Operator and diagnostics designs from M1 |
| **VM-level customer requirements** (Proposed placement) | OS and kernel versions that match v1; sign-in on the VM without personal access tokens; device compliance and corporate-network access without manual steps | Each requirement's acceptance evidenced on the pilot image | Identity and device-management platform deliveries |
| **Pilot** | Named users use v2 for real work | Pilot-scope security and privacy review passed; support process in place; pilot decision recorded | Baseline complete; VM-level requirements |
| **Production readiness and release** | v2 is production-ready and the default for new Linux VMs | Production safeguards (trusted updates and rollback, reliability, recovery, capacity, cost) evidenced; several TDC-owned subscriptions with isolation and audited operator access; release decision recorded; routing switched for new requests only | Pilot accepted; capacity and compute |

## 6. Decisions needed

| Decision | Status | Needed by |
|---|---|---|
| Customer requirement placement: which requirements block the M2 release and which block BYOS | Proposed, pending confirmation by the requirement authors | M1 exit |
| Operations beyond the core ten (restart, hibernate, resize, rebuild, bulk delete) | Open | M1 exit |
| ARM64 VM support in the first release | Open | M1 exit |
| TDC-hosted capacity: how many subscriptions, reuse or replace the current ones, securing compute and funding | Open. Proposed: several subscriptions; shut down the old ones after v1 retirement | Before M2 planning |
| Sign-in and device-compliance approach on the VM | Open (informed by the M1 spike) | Before pilot work |
| How service levels are measured across subscriptions | Open | Before pilot acceptance |
| How recipe and operator updates are trusted and rolled back | Proposed: use the recipe-storage design | Before production safeguards |
| How new v1 creation is blocked, including requests arriving through upstream services that call v1 | Agreed in principle (block with an authorised override); mechanism Open | Before the M2 release |
| Whether one design-partner customer subscription is allowed before M4 | Open | Before the M2 release |

## 7. Sequence and gates

| Gate | What it means | Checkpoints |
|---|---|---|
| **Baseline complete** | Every baseline item works in internal validation; does not authorise release | Inventory frozen and signed off · every recipe family provisions · all ten operations in both clients on one combination · every maintenance branch observed · signal coverage checked |
| **Pilot accepted** | Named users can use v2 for real work; does not authorise production | Pilot image with sign-in and corporate-network access · pilot acceptance evidence complete |
| **Production release** | v2 is the default for new Linux VMs | VMs created in a second TDC-owned subscription with cross-user access denied · production acceptance evidence complete · release decision recorded |

Capacity work and read-only preparation for M3 can run alongside the baseline work.

## 8. Exit criteria

1. All three gates passed, each with reviewed evidence.
2. Every v1 Linux baseline item has a recorded outcome.
3. Production acceptance targets met and release approved.
4. v2 is the default for new Linux VMs; existing VMs stay on v1 until M3; v1 creation only through the authorised override.
5. No VM is managed by both v1 and v2.

A demo, merged code or a pilot alone does not satisfy these criteria.

## 9. Risks and dependencies

| Risk | Impact | Mitigation |
|---|---|---|
| Sign-in and device-compliance features depend on platform deliveries outside the project, and gate the pilot | High | Named dependency owners with dated commitments; agreed fallback before M2 planning |
| Compute and per-subscription role-assignment limits for the TDC-owned subscriptions | High | Capacity plan early in M2; several subscriptions |
| The v1 baseline is larger than expected or poorly documented | High | Start the read-only inventory during M1 |
| Effective v1 policies differ from what the code suggests | Medium | Verify against live v1 settings (read-only) before building |
| Security, privacy and release reviews start late | Medium | Book reviews when the pilot plan is set |

## 10. Tracking

- M2 epics: ADO (link TBD). Features and work items in ADO; task-level work and bugs as GitHub issues linked from ADO.
- Live status is in ADO and GitHub. This document changes only when scope or acceptance changes.

## 11. Change log

| Date | Change |
|---|---|
| 2026-11-10 | Rewritten in the simplified milestone format. Ends with the production release in TDC-owned subscriptions; BYOS moved to M4 (Agreed). Work-item detail left to ADO and the previous version. |
