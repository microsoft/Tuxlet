# Implementation Plan: In-sub Maintenance Operator (Milestone 1)

**Branch**: `exp/m1-insub-speedrun` (feature `001-insub-maintenance-operator`) | **Date**: 2026-11-25 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/001-insub-maintenance-operator/spec.md`

> **Initial integration trial.** The requesting human authorized these technology choices for
> main on 2026-12-08; see the [recorded review](spec.md) and
> [trial boundaries](../../src/insub-maintenance/INTEGRATION-TRIAL.md). This plan originated in
> the [speedrun experiment](speedrun-notes.md). Its original gate analysis below is historical:
> the trial permits the unattended PowerShell operator outside the future CLI/shared core,
> but does not claim full M1 acceptance or successful live validation.

## Summary

The In-sub Service runs scheduled Linux patching on owned, enabled, running dev VMs in the
hosting subscription, with no developer client involved. It verifies trust in the maintenance
plan before every run. A plan is accepted only if:

- its protected release tag resolves to a revision;
- its digest is in the publisher's digest index at that same revision.

The service acts only on eligible VMs and never changes kernel packages. It holds reboots while
an interactive SSH session is open. It records one honest, audited result per VM in the hosting
subscription.

**Technical approach:**

- **Runbook.** A PowerShell 7.4 runbook in Azure Automation runs every hour under a
  user-assigned managed identity. It decides on each tick whether a run is due inside the
  effective maintenance window.
- **Logic and adapters.** Decision logic (trust, window, eligibility, result classification) is
  pure PowerShell in a module, tested with Pester against fakes. Azure calls sit behind a thin
  adapter.
- **Patching.** The runbook uses Update Manager's on-demand APIs: `InstallPatches` with
  `NeverReboot` and kernel package masks excluded, then `AssessPatches` to verify.
- **Reboots.** A Run Command checks for open SSH sessions just before a controlled
  `Restart-AzVM`.
- **Records.** State and audit records live in Azure Table storage in the hosting subscription.
  Deterministic keys make retries and restarts idempotent.
- **Infrastructure.** Bicep templates deploy the operator and its supporting resources, not VMs.
  Running a deployment requires separate authorization.

## Technical Context

**Language/Version**: PowerShell 7.4 (Azure Automation PowerShell 7.4 runtime).

**Primary Dependencies**:

- Az.Accounts, Az.Compute and Az.ResourceGraph (Az PowerShell, PSGallery).
- Table storage is accessed through its REST API with an Entra ID token, so there is no AzTable
  module and no shared key (R7).
- Public git smart-HTTP (`info/refs`) to resolve the plan tag, and raw content endpoints for
  loading plans. The rate-limited GitHub REST API is not used (R6).

**Storage**: An Azure Storage account in the hosting subscription with these tables:

- `runs`: run records (`run`, `trust`, `missed`, `skipped`), the lock, the health row and
  progress markers.
- `vmresults`: per-VM audit entries only, append-only for the operator.

Shared-key access is disabled; Entra ID RBAC only, through a table-scoped custom data role with
no delete (R7).

**Testing**: Pester 5 for unit, contract and scenario tests against a fake adapter.
PSScriptAnalyzer for lint. `Test-Json` for JSON Schema validation. `bicep build` and `bicep lint`
for infrastructure. Controlled live runs (constitution IX) are defined in
[quickstart.md](quickstart.md) but not run in this experiment.

**Target Platform**: Azure Automation cloud jobs (PowerShell 7.4) in the hosting subscription.
The initial VM targets are Ubuntu 22.04/24.04; their Azure behavior remains unverified.
Azure Linux 3 is unverified
(R14).

**Project Type**: A background service, made of a scheduled runbook, a PowerShell module and
IaC.

**Performance Goals**: A 50-VM run finishes within the default 4-hour window. Up to 10 VMs are
processed in parallel, with a 45-minute limit per VM. A run is resumable if Automation unloads
the job at its 3-hour fair-share limit (R10).

**Constraints**:

- No developer client or credential is involved.
- No resources outside the hosting subscription, except reading the public plan repository.
- No kernel package changes.
- At most one reboot per VM per run.
- At most one active run per subscription.
- No secrets or VM content in records.

**Scale/Scope**:

- At most 50 maintained VMs per subscription (FR-023).
- One maintenance action: periodic Linux patching.
- One plan pin per subscription.

**Unknowns**: Research choices are recorded in [research.md](research.md); the
[integration-trial procedure](../../src/insub-maintenance/INTEGRATION-TRIAL.md) lists unresolved
recovery and live-integration risks. There are no remaining NEEDS
CLARIFICATION items.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | Pre-design | Post-design | Notes |
|---|---|---|---|
| I. Open source, public-ready | Pass | Pass | Public tooling only: PowerShell, PSGallery Az modules, Bicep, public GitHub plan repo. No internal feeds. |
| II. Subscription boundary, least privilege | Pass | Pass | Compute, state and audit stay in the hosting subscription. A dedicated UAMI uses a custom role listing exact actions ([operator-role.md](contracts/operator-role.md)). Same role model for platform and customer subscriptions. |
| III. CLI and shared core are the product | **Violation** | **Violation (justified)** | The operator logic is a server-side PowerShell module, not the shared core. See Complexity Tracking. Records use versioned JSON schemas so the core and CLI can read them later. |
| IV. Honest state, safe failure | Pass | Pass | Results come from on-VM assessment. `unverified`, `notReached` and `rebootHeld` are first-class outcomes. Missed runs can be derived from `nextDueBy` without the service running (R12). |
| V. Durable, idempotent operations | Pass | Pass | The run ID is derived from the window occurrence. Audit records are insert-only with deterministic keys. A leased lock with a per-job holder ID and ETag concurrency keeps a later tick in the same window out while the first job is alive (`ActiveElsewhere`) and lets it take over only after the lease expires (R8). A taken-over run keeps its recorded plan revision and skips VMs that already have a final result; a completed run is a no-op. |
| VI. Trusted runtime configuration | Pass (gap) | Pass (gap) | Tag plus digest index, verified on every run, with no fallback. The same-repository trust gap (CR-15) was accepted at clarify. |
| VII. Attributable, auditable | Pass | Pass | One audit entry per VM considered and per rejected, missed or skipped run. Every infrastructure resource carries `tuxlet-owner`, `tuxlet-deployment` and `tuxlet-component` tags (R16). The operator cannot delete or update its own audit rows. The operator creates no resources on VMs. |
| VIII. Azure-native first | Pass | Pass | Update Manager APIs do the patching. Custom orchestration is justified in R2. The operating record (FR-022) is drafted in R18. |
| IX. Evidence over assertion | Pass (unit) / **Gap (live)** | Same | Pester covers every acceptance scenario against fakes. Live runs are out of the experiment's scope. See Complexity Tracking. |
| Workflow: decision before critical-path build | **Waived (experiment)** | Same | The experiment assumptions stand in for the M1 §7 decision. See [speedrun-notes.md](speedrun-notes.md). |
| Security: no public IP, least privilege, no VM content | Pass | Pass | The operator creates no network resources. It collects only update and reboot metadata and a session count, never usernames or commands. |

**Gate result**: PASS. The violations, the gap and the waiver are justified below.

## Project Structure

### Documentation (this feature)

```text
specs/001-insub-maintenance-operator/
├── spec.md
├── plan.md              # This file
├── research.md          # Phase 0
├── data-model.md        # Phase 1
├── quickstart.md        # Phase 1
├── contracts/           # Phase 1
│   ├── maintenance-plan.schema.json
│   ├── digest-index.schema.json
│   ├── run-record.schema.json
│   ├── vm-result.schema.json
│   ├── health.schema.json
│   ├── admin-settings.md
│   └── operator-role.md
├── checklists/requirements.md
├── speedrun-notes.md    # Experiment only
└── tasks.md             # Phase 2 (/speckit-tasks)
```

### Source Code (repository root)

```text
src/insub-maintenance/
├── Tuxlet.Maintenance/              # PowerShell module: all decision logic
│   ├── Tuxlet.Maintenance.psd1
│   ├── Tuxlet.Maintenance.psm1
│   ├── Public/                      # Invoke-MaintenanceRun and other exported functions
│   ├── Private/
│   │   ├── Trust/                   # Pin resolution, digest verification, plan parsing
│   │   ├── Schedule/                # Effective window, run ID, due and missed
│   │   ├── Eligibility/             # VM selection and skip reasons
│   │   ├── Patching/                # Per-VM flow, kernel masks, result classification
│   │   ├── Records/                 # Run and VM records, lock, health
│   │   └── Adapters/                # Azure and GitHub adapter (the only code that calls out)
│   └── Schemas/                     # Runtime copies of contracts/*.schema.json
├── runbooks/
│   ├── Start-TuxletMaintenance.ps1  # Automation entry point (thin)
│   └── vm-scripts/
│       └── get-ssh-session-count.sh # Run Command payload
├── infra/
│   ├── main.bicep                   # Automation account, UAMI, storage, role, schedule
│   └── main.bicepparam.example
├── samples/
│   ├── plan.json                    # Example plan that validates against the schema
│   └── digests.json
└── tests/
    ├── Unit/                        # Pester, pure logic
    ├── Contract/                    # Schema and record-shape tests
    ├── Scenario/                    # Acceptance scenarios against the fake adapter
    └── Fakes/                       # Fake Azure and GitHub adapter
```

**Structure Decision**: Everything lives under a single `src/insub-maintenance/` root. This
keeps the experiment self-contained and easy to delete. Repository layout is an open M1
decision, so this choice does not set it.

- The module holds all logic.
- The runbook is a thin entry point that builds the real adapter and calls
  `Invoke-MaintenanceRun`.
- Tests inject a fake adapter.

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|---|---|---|
| III: operator logic outside the shared core and CLI | The operator runs unattended inside the subscription. There is no shared core or CLI language decision yet, and Automation hosts PowerShell natively. | Waiting for the core would block M1 operator work. A .NET core on Functions is a real option, but it is the M1 §7 decision this experiment is testing against. Mitigation: all plans and records are versioned JSON schemas in `contracts/`, so a future core or CLI can read them without sharing code. |
| IX: no controlled live runs in this experiment | The experiment is not authorized to deploy to Azure. | Fakes alone are not evidence. The live-run procedure is in quickstart.md. SC-001–SC-004, SC-006, SC-009 and SC-010 stay **unproven** until it runs. |
| Workflow: build before the governing decision is recorded | The speedrun deliberately tests implementation before the M1 §7 decision. | Waiting defeats the experiment. The branch is not for merge, and the clean spec stays the baseline. |
| VI (residual): trust anchor in the same repository as the plans | Accepted at clarify (Q1). Signing is deferred to M2. | Commit-SHA pinning needs re-provisioning for every plan change. The human chose tag plus index. |
