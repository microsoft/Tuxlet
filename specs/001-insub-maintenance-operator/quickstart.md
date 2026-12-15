# Quickstart: validating the In-sub Maintenance Operator

This guide shows how to prove the feature works. Field contracts are in [contracts/](contracts/);
entities and state machines are in [data-model.md](data-model.md). Paths are relative to the
repository root.

For the first deployment, follow the narrower
[initial integration-trial procedure](../../src/insub-maintenance/INTEGRATION-TRIAL.md).
Part B below describes the broader M1 acceptance work, not a prerequisite for merging the
trial implementation.

## Part A: Local validation (no Azure)

### Prerequisites

- PowerShell 7.4 or later (`pwsh`).
- Pester 5.2 or later: `Install-Module Pester -MinimumVersion 5.2 -Scope CurrentUser`.
- PSScriptAnalyzer: `Install-Module PSScriptAnalyzer -Scope CurrentUser`.
- Bicep CLI 0.49.2, standalone and on PATH.
- Bash, with `awk`, for executing the VM-side script tests.
- For the real cmdlet signature check: Az.Accounts 5.5.3 or later and Az.Compute 11.9.0.

The Az modules do not authenticate or contact Azure during local tests. Without Az.Compute
or Bicep, some tests are skipped; a missing Bash also skips shell execution tests.
The merge check rejects skips.

### A1. Contracts and samples

```powershell
pwsh -NoProfile -Command "Invoke-Pester -Path src/insub-maintenance/tests/Contract -Output Detailed"
```

**Expected**:

- `samples/plan.json` and `samples/digests.json` validate against their schemas.
- The digest in `samples/digests.json` matches the SHA-256 of `samples/plan.json`.
- The runtime copies in `Tuxlet.Maintenance/Schemas/` are byte-identical to
  `specs/001-insub-maintenance-operator/contracts/*.schema.json`.
- Every record the fake run produces validates against `run-record`, `vm-result` or `health`.

### A2. Unit and scenario tests

```powershell
pwsh -NoProfile -File src/insub-maintenance/tests/Invoke-Tests.ps1 -RequireAllTests
```

**Expected**: everything passes. The scenario suites map to the spec as follows.

| Suite | Spec coverage |
|---|---|
| `US1.LaptopOffRun.Tests.ps1` | Story 1 scenarios 1–4, FR-012–FR-014 (kernel exclusion and withheld count) |
| `US2.PlanTrust.Tests.ps1` | Story 2 scenarios 1–4, edge case "Tag moved", FR-004–FR-006 |
| `US3.Eligibility.Tests.ps1` | Story 3 scenarios 1–5, FR-007–FR-009, edge cases for settings, setup and attribution |
| `US4.RebootHold.Tests.ps1` | Story 4 scenarios 1–5, FR-010, FR-011 |
| `US5.Health.Tests.ps1` | Story 5 scenarios 1–2, FR-020, missed-run derivation |
| `Recovery.Tests.ps1` | FR-003, FR-021, SC-006 (injected restarts, 409/412, lost responses, overlapping runs) |
| `Scale.Tests.ps1` | FR-023, SC-010 (50 fake VMs, short window, not-reached carry-over) |

Every scenario test asserts that the fake adapter's mutation log contains **only** the expected
calls. For example, a rejected plan produces zero `InstallPatches`, `RestartVm` and
`RunSessionCheck` calls.

### A3. Lint

```powershell
pwsh -NoProfile -Command "Invoke-ScriptAnalyzer -Path src/insub-maintenance -Recurse -Severity Warning,Error"
```

**Expected**: no errors or warnings.

### A4. Infrastructure

```powershell
bicep build src/insub-maintenance/infra/main.bicep --stdout > $null
bicep lint src/insub-maintenance/infra/main.bicep
```

**Expected**:

- The build succeeds and lint reports no errors.
- The template creates no public IP or network resources.
- The custom role's actions match [operator-role.md](contracts/operator-role.md) exactly.

## Part B: Controlled live runs (M1 gate; not yet demonstrated)

These need separate authorization to deploy into the platform-owned test subscription
(constitution IX). Until they run, SC-001–SC-004, SC-006, SC-009 and SC-010 are **unproven**.

### Recorded inputs

| Input | Value |
|---|---|
| Plan repository | A test plan repo with a protected tag `maintenance-test` |
| Plan | `samples/plan.json` with a known digest |
| Test VMs (Ubuntu 22.04 and 24.04), all running with pending updates unless stated | **E1–E3**: owned, enabled, eligible. **E4**: eligible, with a pinned `pts` SSH session held open. **S1**: stopped. **S2**: tagged `tuxlet-maintenance=disabled`. **S3**: no `tuxlet-owner`. **S4**: `tuxlet-deployment=other`. **S5**: `tuxlet-setup-state=running`. **S6**: `patchMode=AutomaticByPlatform`. |
| Before snapshot | For every VM: power state, last boot time (`uptime -s`), `uname -r`, installed kernel package list, pending update list. Taken by the **test harness identity**, not the operator. |

### Live scenarios

1. **Laptop-off run (SC-001, SC-002, SC-009).** Close every developer client. Set the window to
   start at the next hour, and wait.
   - **Expected**: E1–E3 are `succeeded` with `verification=assessment`. E4 is `rebootHeld` with
     `sessionState=open`. S1–S6 are skipped with their reasons, and their snapshots are
     unchanged. `uname -r` and the kernel package list are unchanged on every VM.
     `kernelUpdatesWithheld` is at least 0 and matches the harness count.
2. **Held reboot completes (SC-004).** Close E4's session and wait for the next maintenance
   window. Another tick in the completed run's window is deliberately a no-op.
   - **Expected**: E4 reboots exactly once (boot time changes once) and is `succeeded` with
     `rebootStatus=rebooted`.
3. **Tampered plan (SC-003).** Move the tag to a commit whose plan bytes differ from the index.
   - **Expected**: the run is `rejected` with `trustResult=untrusted`, there are zero VM
     changes, and the health row shows `planTrustStatus=untrusted`.
4. **Unavailable plan (SC-003).** Observe a controlled network failure or HTTP 429/5xx from
   the plan endpoint in an authorized test environment. A nonexistent repository may return
   HTTP 404, which is rejected as untrusted, not unavailable; it does not prove this case.
   - **Expected**: the run is `unavailable` with zero VM changes, distinct from untrusted.
5. **Forced restart (SC-006).** Stop the Automation job during E2's install, then let the next
   tick resume.
   - **Expected**: one VM result per VM, no second reboot, and no duplicate rows.
6. **Access (SC-005).** Read the tables as an administrator (allowed), as a developer identity
   (denied), and as support without and then with an active time-bound grant (denied, then
   allowed).
7. **Health and missed runs (SC-007).** Within 15 minutes of the run ending, an administrator
   answers "did it run, what happened per VM, why skipped or failed" from the tables alone.
   Disable the schedule past `nextDueBy`.
   - **Expected**: readers show the run as missed.

### Cleanup

Delete the test VMs, the role assignments, the time-bound grants and the test plan tag. Keep
the exported table rows as recorded evidence. Confirm that no resources tagged
`tuxlet-deployment=tuxlet-m1-test` remain.
