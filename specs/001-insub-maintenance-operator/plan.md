# Implementation Plan: In-sub Maintenance Operator (Milestone 1)

**Branch**: `prep/m1-insub-integration-trial` (feature `001-insub-maintenance-operator`) | **Updated**: 2026-12-14 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/001-insub-maintenance-operator/spec.md`

> **Initial integration trial.** The requesting human authorized these technology choices for
> main on 2026-12-08; see the [recorded review](spec.md) and
> [trial boundaries](../../src/insub-maintenance/INTEGRATION-TRIAL.md). This plan originated in
> the [speedrun experiment](speedrun-notes.md). The merged ADRs remain proposed; the updated
> constitution check below does not treat the original experiment waiver, merged proposals
> or local checks as architecture acceptance, a constitution exception or live evidence.

## Architecture alignment

The implementation follows the proposed
[execution model](../../docs/adr/2026-12-09-maintenance-operator-execution.md),
[plan trust](../../docs/adr/2026-12-09-maintenance-plan-trust.md), and
[maintenance state and identity boundary](../../docs/adr/2026-12-09-maintenance-state-and-identity.md).
Automation hosts custom orchestration; Azure's on-demand APIs perform patching. The two tables
hold maintenance coordination and records, not client lifecycle or durable setup state.
The [client stack](../../docs/adr/2026-12-08-client-stack.md) and
[client lifecycle](../../docs/adr/2026-12-08-client-azure-lifecycle.md) proposals remain separate.

## Summary

The In-sub Service runs scheduled Linux patching on owned, enabled, running dev VMs in the
hosting subscription, with no developer client involved. It verifies trust in the maintenance
plan before every run. A plan is accepted only if:

- its administrator-configured release tag resolves to a revision;
- its digest is in the publisher's digest index at that same revision.

Protecting the tag is a publisher obligation, not a setting verified by the operator.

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
  Deterministic keys and conditional writes support duplicate detection and resumption;
  they do not prove complete recovery or exactly-once Azure side effects.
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
- `vmresults`: per-VM audit entries only, with intended operator read/insert-only access.

Shared-key access is disabled; Entra ID RBAC only, through a table-scoped custom data role with
no delete (R7). Actual role enforcement remains unverified live. Run-level rows remain mutable;
insert-only VM records are not immutable storage.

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

**Performance Goals**: The full M1 target is 50 VMs within the effective window, with up to 10
parallel workers and a default 45-minute patch-installation budget per VM. Capacity remains
unproven: five full installation waves alone take 3.75 hours, exceeding Automation's three-hour
cloud-job limit before assessment and reboot overhead. PowerShell jobs stopped at that limit
are not automatically restarted. A later tick can attempt application-level resumption under
R9, but the initial trial excludes recovery testing and stays small (R10).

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

| Principle | Design mechanism | Current status | Notes |
|---|---|---|---|
| I. Open source, public-ready | Public tooling and artifacts | No design conflict identified | PowerShell, PSGallery Az modules, Bicep and a public GitHub plan source; no internal feeds. |
| II. Subscription boundary, least privilege | Dedicated UAMI and scoped roles | Live enforcement and policy review pending | Compute, state and records stay in the hosting subscription. Exact actions are in [operator-role.md](contracts/operator-role.md). Run Command permits arbitrary guest scripts; the storage endpoint is public and identity-authenticated. |
| III. CLI and shared core are the product | Separate server-side PowerShell module | **Named exception approval pending** | Versioned contracts do not satisfy shared-core implementation. The execution ADR proposes a trial-only exception, revisited at M1 exit or before expansion, whichever comes first. |
| IV. Honest state, safe failure | Assessment-based outcomes | Implemented; live evidence pending | `unverified`, `notReached` and `rebootHeld` are explicit. Stale health and interrupted-run gaps remain documented in the trial procedure. |
| V. Durable, idempotent operations | Deterministic keys, ETags, lock and progress markers | **Recovery gaps; not a full pass** | Hung Azure work can outlive the lease. A recorded restart can remain unissued, and window changes can prevent resumption. Manual inspection bounds the trial; it does not prove durability or constitute an approved exception. |
| VI. Trusted runtime configuration | Same-revision tag and digest verification; no fallback | Publisher-risk acceptance pending | The mechanism implements the clarification choice. The trust ADR separately requires explicit acceptance that a publisher can replace both plan and digest. |
| VII. Attributable, auditable | Tagged infrastructure and per-VM records | Live enforcement and retention review pending | Taggable resources carry attribution. `vmresults` has intended read/insert-only operator access; `runs` remains mutable. Neither is immutable storage. |
| VIII. Azure-native first | Native patch APIs, custom policy orchestration | Operating owner pending | R2 justifies orchestration. R18 is still a draft operating record with no named owner. |
| IX. Evidence over assertion | Local unit, contract and scenario checks | **Live M1 evidence pending** | Local checks do not establish Automation imports, role enforcement, VM-agent behavior, recovery or capacity. |
| Workflow: decision before critical-path build | Historical experiment waiver; merged ADR proposals | Formal architecture review pending | The 2026-12-08 review authorizes trial technology and scope, not acceptance of every requirement or the proposed ADR exceptions. |
| Security: no public IP, least privilege, no VM content | No VM provisioning or network resources; metadata-only records | Live identity and policy review pending | A public storage service endpoint is not a VM public IP and is not private network isolation. |

**Gate result**: Not a full M1 pass. The human-authorized trial scope remains as recorded in
[spec.md](spec.md), with the operational controls in the trial procedure. The merged ADRs are
still proposed. Named shared-core exception approval, an explicit bounded durability exception
or remediation, publisher-risk acceptance, identity review and operating ownership remain
human review items. No approver or waiver is inferred from merge.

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

**Structure Decision**: The operator lives under a single `src/insub-maintenance/` root,
separate from the Rust client workspace. This keeps maintenance packaging self-contained
without selecting a layout for other capabilities.

- The module holds all logic.
- The runbook is a thin entry point that builds the real adapter and calls
  `Invoke-MaintenanceRun`.
- Tests inject a fake adapter.

## Complexity Tracking

| Gap or exception | Rationale and alternatives | Boundary and review status |
|---|---|---|
| III: operator logic outside the shared core and CLI | Automation hosts the existing PowerShell operator without a client running. Rehosting would introduce a different packaging and integration path; the Rust client workspace does not provide maintenance orchestration. | The execution ADR proposes a maintenance-trial-only exception, reviewed at M1 exit or before expansion, whichever comes first. Named Tuxlet Team approval is not recorded here. Versioned contracts support future clients but do not close this gap. |
| V: incomplete recovery guarantees | Retain the implemented coordination store rather than replace it before live observation. Keep a few disposable VMs, fixed inputs, and inspection after interrupted or hung jobs. | The state ADR lists recovery gaps but does not record a bounded principle V exception. Any exception needs a human-recorded approver, reason, scope and expiry; manual controls alone are not compliance. |
| IX: no controlled live evidence | Local checks cannot establish the real Azure integration. No deployment is authorized by this cleanup. | Use the initial trial procedure first; the broader acceptance work remains in quickstart.md. M1 success criteria remain unproven until recorded live evidence exists. |
| Workflow: historical build before decision | The original speedrun used experiment assumptions. The subsequent human review authorizes trial scope and the merged ADRs record the proposed architecture. | The original experiment waiver is not a general implementation or deployment approval. Preserve the ADR review gates. |
| VI: trust anchor in the same repository as the plans | Tag plus index permits publisher-driven changes without changing the operator pin. Commit-only pinning requires administrator changes for each revision; signing needs a separate trust-root design. | The mechanism was chosen at clarification. The trust ADR still requires explicit human acceptance of publisher compromise risk for the trial; revisit before expansion. |
