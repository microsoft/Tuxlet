# Milestone 2 — v1 parity and release

| | |
|---|---|
| **Owner** | M2 owner (engineering lead) |
| **Last updated** | 2026-11-18 |
| **Related** | [Roadmap](tdcv2-roadmap.md) · [Milestone 1](tdcv2-milestone-1.md) · [Milestone 3](tdcv2-milestone-3.md) |

**Labels.** **Agreed** = agreed direction. **Proposed** = recommended here. **Open** = not yet decided.

---

## 1. Summary

**Objective.** Reach full v1 Linux parity on v2, pilot it, and release it as the default for new Linux VMs in TDC-owned subscriptions.

**Why it matters.** Once new VMs go to v2, existing VMs can be migrated in M3 and v1 retired. Releasing in TDC-owned subscriptions first keeps v2 easy to change before customers depend on BYOS (Agreed).

**Timing.** Not scheduled yet; target date to be set after M1, using updated effort estimates.

**Before / after.** Follows M1 (prove the workflow). Followed by M3 (migrate existing VMs and retire v1).

## 2. Scope

| In scope | Out of scope (where it goes) |
|---|---|
| Every v1 Linux recipe and its team and user scripts | Migrating existing v1 VMs (M3) |
| The core operation and client-coverage inventory in §9.1 | Customer subscriptions and administrator governance (M4) |
| v1 Linux maintenance, expiry and idle parity | Windows VMs, Dev Box, pooling, new images beyond the v1 baseline |
| Production-ready subscription-local diagnostics with v1 signal coverage; support access; cross-subscription service-level measurement | Automatic fallback to v1 when v2 fails |
| | Full central fleet observability (separate workstream during M3) |
| OS and kernel versions, sign-in without personal access tokens, device compliance and corporate-network access (Proposed placement) | |
| Internal pilot with named participants | |
| Production release in several TDC-owned subscriptions | |

## 3. Entry checklist

| Item | Status |
|---|---|
| M1 accepted, or carry-forward approved for named items | Open |
| Release routing and v1 fallback approved (M1 planning output) | Open |
| Pilot acceptance criteria and production acceptance targets approved (M1 planning output) | Open |
| Customer-requirements placement approved (M1 planning output) | Open |
| Owners named for delivery, operations, support and policy | Open |
| TDC-owned subscription with quota and a named budget owner | Open |

Read-only inventory of the v1 baseline can start before entry (Proposed: during M1).

## 4. Approach, sequence and gates

| Gate | What it means | Checkpoints |
|---|---|---|
| **Baseline complete** | Every baseline item works in internal validation; does not authorise release | Inventory frozen and signed off · every recipe family provisions · every core operation in §9.1 qualified in both clients on one combination · every applicable supporting capability in §9.2 has a completed outcome · no core gap, unresolved supporting applicability or applicable supporting-capability gap remains open or blocked · every maintenance branch observed · signal coverage checked |
| **Pilot accepted** | Named users can use v2 for real work; does not authorise production | Pilot image with sign-in and corporate-network access · cross-subscription service-level measurement decision recorded · pilot acceptance evidence complete |
| **Production release** | v2 is the default for new Linux VMs | VMs created in a second TDC-owned subscription with cross-user access denied · production-required diagnostics and cross-subscription service-level measurement operational and evidenced · production acceptance evidence complete · release decision recorded |

Production diagnostics and measurement must follow the [governing direction, dated 2026-11-18](tdcv2-roadmap.md#diagnostics-and-fleet-observability) and [architecture §2.6](../tuxlet-architecture.md#26-central-observability-log-analytics--monitor). Before any cross-subscription export, agree the exported signals, privacy, access and consent controls, and ingestion costs. Nothing essential to safe production operation is deferred to M3. The [full central fleet capability](tdcv2-milestone-3.md#91-full-central-fleet-observability-independent-workstream) is not an M2 prerequisite; the measurement approach remains the decision in §7.

Capacity work and read-only preparation for M3 can run alongside the baseline work.

## 5. Exit criteria

### What "done" looks like

1. Every v1 Linux recipe, with its team and user scripts, creates a **Ready** VM from both clients, or has an approved replacement or retirement.
2. Every core operation in the [operation and client-coverage inventory](#91-core-operation-and-client-coverage-inventory) works from both clients on the published workstation matrix.
3. v1 maintenance, expiry and idle behaviour, including disabled settings, is observed on v2 with developer laptops off.
4. Named pilot users do real work on v2, sign in on the VM without personal access tokens, and reach corporate resources from a compliant VM.
5. New Linux VM requests go to v2 by default; v1 creation is available only through an authorised override.
6. By M2 completion, establish the v1 Linux VM migration inventory and define how it will be kept current and how migration completion will be verified in M3.

### Formal exit criteria

1. All three gates passed, each with reviewed evidence.
2. Every v1 Linux baseline item has a reviewed, completed outcome; all core outcomes work in both clients; supporting capabilities meet §9.2, with no unresolved applicability or applicable gaps.
3. Production acceptance targets met and release approved.
4. v2 is the default for new Linux VMs; existing VMs stay on v1 until M3; v1 creation only through the authorised override.
5. No VM is managed by both v1 and v2.

A demo, implementation alone or a pilot alone does not satisfy these criteria.

## 6. Workstreams

### 6.1 Full v1 Linux baseline

**Outcome.** An authoritative, dated inventory of v1 Linux recipes, scripts, maintenance policies, signals, core operation and client coverage, and applicable supporting capabilities; every baseline item is ready for M2.

**Deliverables.** Dated baseline inventory · reviewed outcomes and evidence · recorded asset blockers.

**Acceptance**
- Every baseline item has a reviewed outcome with evidence. Private assets are usable in the hosting subscription or recorded as blockers.
- Core operations and applicable supporting capabilities meet the completion rules in §9.1–§9.2, with no unresolved applicability or gaps.

**Depends on.** M1 setup and script decisions; asset owners.

### 6.2 Lifecycle operations and clients

**Outcome.** Core operations and supporting capabilities have explicit v1 coverage, M2 dispositions and client outcomes.

**Deliverables.** Core operations in both clients · supporting-capability dispositions · tested workstation combinations.

**Acceptance**
- Every core operation is delivered and tested from both clients on each tested workstation combination; untested combinations are labelled as such.
- Every applicable supporting capability has a completed outcome under §9.2. No core gap, unresolved supporting applicability or applicable supporting-capability gap remains open or blocked.

**Depends on.** Client and readiness design; supporting-capability decisions in §9.2.

### 6.3 Maintenance and diagnostics parity

**Outcome.** The operator covers patching, reboot, expiry, notifications and idle; production-ready local diagnostics match v1 coverage; service levels are measured across subscriptions.

**Deliverables.** Operator coverage · local diagnostics · support access · cross-subscription service-level measurement.

**Acceptance**
- Every effective policy branch is observed with laptops off. Signal coverage is checked against the inventory, and support grants work.
- Cross-subscription measurement is operational with release evidence.

**Depends on.** Operator and diagnostics designs from M1; service-level measurement decision.

### 6.4 VM-level customer requirements

**Outcome.** OS and kernel versions match v1; users sign in on the VM without personal access tokens; device compliance and corporate-network access work without manual steps (Proposed placement).

**Deliverables.** Pilot image with the VM-level customer requirements.

**Acceptance**
- Each requirement's acceptance is evidenced on the pilot image.

**Depends on.** Identity and device-management platform deliveries.

### 6.5 Pilot

**Outcome.** Named users use v2 for real work.

**Deliverables.** Pilot security and privacy review · support process · pilot decision.

**Acceptance**
- The pilot-scope security and privacy review passes, the support process is in place, and the pilot decision is recorded.

**Depends on.** Baseline complete; VM-level requirements.

### 6.6 Production readiness and release

**Outcome.** v2 is production-ready and the default for new Linux VMs.

**Deliverables.** Production safeguards · TDC-owned subscription capacity · release decision · routing for new requests.

**Acceptance**
- Production safeguards for trusted updates and rollback, reliability, recovery, capacity, cost, diagnostics and cross-subscription service-level measurement are evidenced.
- Several TDC-owned subscriptions have headroom, isolation and audited operator access. The release decision is recorded, and routing is switched for new requests only.

**Depends on.** Pilot accepted; capacity and compute.

## 7. Decisions needed

| Decision | Status | Needed by |
|---|---|---|
| Customer requirement placement: which requirements block the M2 release and which block BYOS | Proposed, pending confirmation by the requirement authors | M1 exit |
| Supporting capability applicability and disposition: conditional Linux desktop, repair/recovery, expiry notifications and other applicable v1 supporting capabilities | Open | M2 Baseline complete |
| Optional new-user-facing actions: restart, hibernate, resize and full-VM rebuild, with the same choices in both clients | Open | M1 exit |
| ARM64 VM support in the first release | Open | M1 exit |
| TDC-hosted capacity: how many subscriptions, reuse or replace the current ones, securing compute and funding | Open. Proposed: several subscriptions; shut down the old ones after v1 retirement | Before M2 planning |
| Sign-in and device-compliance approach on the VM | Open (informed by the M1 spike) | Before pilot work |
| How service levels are measured across subscriptions | Open | Before pilot acceptance |
| How recipe and operator updates are trusted and rolled back | Proposed: use the recipe-storage design | Before production safeguards |
| How new v1 creation is blocked, including requests arriving through upstream services that call v1 | Agreed in principle (block with an authorised override); mechanism Open | Before the M2 release |
| Whether one design-partner customer subscription is allowed before M4 | Open | Before the M2 release |

## 8. Risks and dependencies

| Risk | Impact | Mitigation |
|---|---|---|
| Sign-in and device-compliance features depend on platform deliveries outside the project, and gate the pilot | High | Named dependency owners with dated commitments; agreed fallback before M2 planning |
| Compute and per-subscription role-assignment limits for the TDC-owned subscriptions | High | Capacity plan early in M2; several subscriptions |
| The v1 baseline is larger than expected or poorly documented | High | Start the read-only inventory during M1 |
| Effective v1 policies differ from the inventory | Medium | Verify against live v1 settings (read-only) before building |
| Security, privacy and release reviews start late | Medium | Book reviews when the pilot plan is set |

## 9. Reference inventories

### 9.1 Core operation and client-coverage inventory

This table is the authoritative M2 inventory for VM and session lifecycle operations. The v1 inventory is not a verification of deployed settings or availability.

Every core outcome is mandatory in both clients and cannot be retired or waived. An equivalent implementation must deliver and test the same outcome in both clients. Observed v1 client gaps are not M2 exemptions.

| Core operation | Inventoried v1 CLI coverage | Inventoried v1 VS Code coverage | Required M2 client coverage |
|---|---|---|---|
| Create or provision | `create` provision path | Create UI | Both clients create and provision a usable Linux VM on the published workstation matrix. |
| List | `list` and `ls` | Environment tree and refresh | Both clients list the environments available to the signed-in user on each tested workstation combination. |
| Show details or status | `show` | Environment details view | Both clients show session details and effective status. `show` is an observed CLI command; v1 has no separate CLI status command. |
| Start | `start` | Start action | Both clients start stopped or deallocated Linux sessions and report an observed, usable readiness state. |
| Stop or deallocate | `stop` | Stop action | Both clients stop TDC-backed Linux sessions through deallocation. This outcome is distinct from TDC lower-level power-off with retained allocation. |
| Extend expiry | No registered CLI extend command | Extend action | Both clients deliver a tested expiry-extension outcome. An equivalent implementation may change the command or UI, but it must provide and test the same outcome in both clients. |
| Connect | `ssh` with terminal and editor options | SSH terminal and editor options | Both clients connect Linux sessions through SSH with the published terminal/editor choices. The conditional Ubuntu desktop action remains in §9.2 and is not universal Linux coverage. |
| Retrieve provisioning or setup logs | `setuplogs`/`logs` | No dedicated setup-log retrieval identified | M2 provides a tested setup-log outcome for both clients. An equivalent implementation may change the command or UI, but it must provide and test the same outcome in both clients. |
| Delete or deprovision | `delete` | Delete action | Both clients request deletion and verify completed deprovisioning of the VM. Record request acceptance separately from completed Azure deprovisioning; a queued delete is not completion. |

The session API also exposes expiry extension and setup-log retrieval; the browser exposes expiry extension. These are separate interfaces, not evidence of CLI or VS Code client coverage.

### 9.2 Supporting-capability classification and treatment

Supporting capabilities are not VM lifecycle operations and are not silently waived. For each applicable v1 capability, a completed outcome is preserve, an approved equivalent replacement, or an approved retirement, with reviewed evidence. Replacements and retirements require recorded approval. Unresolved product applicability or applicable capability gaps remain open or blocked, not completed outcomes. They prevent the lifecycle workstream, Baseline complete and M2 exit from passing. Existing exclusions below remain out of scope; classification cannot expand them.

| Supporting capability | Inventoried v1 coverage | M2 treatment and disposition |
|---|---|---|
| Recipe discovery and inspection | CLI `listrecipes`/`lsr` and `showrecipe`; VS Code recipe selection | Baseline inventory, not a VM lifecycle operation. M2 preserves applicable Linux recipe discovery and inspection through a reviewed outcome for both clients or an approved equivalent replacement. |
| Connection validation and recovery | CLI `fix`/`validate` for tools, access and health checks, with an optional local SSH reset; VS Code Clear SSH connection info | Applicable v1 repair remains a baseline-assessment item. M2 distinguishes connection validation and recovery from VM rebuild or reimage; its CLI and VS Code outcome must be explicit. |
| Linux desktop provisioning, reprovisioning and Bastion connections | VS Code conditional Bastion Remote Desktop/web connection choices, including Ubuntu desktop provisioning and Reprovision Linux desktop environment command | Existing extension coverage is conditional, not a universal Linux-support promise. M2 resolves applicability to the retained Linux baseline and records a completed outcome under the rules above. Windows/Dev Box variants remain out of scope; Ubuntu/Bastion desktop is not a Windows-only exclusion. No new desktop requirement is approved solely by this inventory. |
| Per-session expiry notifications | Session API/browser action to disable expiry notifications | M2 assesses the existing preference as expiry/notification parity. Disabling notifications does not disable session expiration or the extend action. |
| Lower-level TDC shutdown | TDC pool API has power-off while retaining allocation; distinct from stop/deallocate | Existing TDC power-off behavior and allocation retention remain recorded facts. M2 records the capability's explicit applicability and disposition. This row does not require M2 to recreate or expose TDC pool APIs, does not add a user-facing action, and is not a pooling baseline. |
| Pool and bulk administration | TDC pool APIs support claim, create-and-claim, bulk provisioning, bulk release/delete and purge/delete-all-in-group | Existing backend coverage is not newly invented v2 work. Pooling remains out of M2 scope and does not enter the two-client core baseline. BYOS administrator governance remains M4. |
| Client support, documentation and distribution utilities | CLI `support`, `update` and `version`; VS Code `emailSupport`, `feedback`, `openWiki` and `getcdecli` | Assess client support, documentation, distribution, update and version delivery separately. These capabilities do not create additional VM lifecycle operations; `update` updates the CLI. |
| Restart, hibernate, resize and full rebuild | Restart is part of provisioning or maintenance; no standalone user restart, hibernate, resize or full-VM rebuild action was identified | Keep as unresolved optional new-user-action decisions for the M1 exit decision in both clients. Do not count maintenance reboot as core lifecycle parity or add a new M1 exit gate. Rebuild/reimage is distinct from connection recovery and desktop reprovisioning. |

## 10. Tracking

- M2 work items: ADO (link TBD); task-level work and bugs as GitHub issues linked from ADO.
- Live status is in ADO and GitHub. This document changes only when scope or acceptance changes.

