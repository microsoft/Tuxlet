# Tuxlet in-sub maintenance operator

> [!IMPORTANT]
> **Initial integration trial, not production-ready.** The technology choices are authorized
> for main and a controlled trial; successful operation against Azure and full M1 acceptance
> remain unproven. Start with the [integration-trial procedure](INTEGRATION-TRIAL.md).

The operator runs in a hosting subscription as an Azure Automation runbook. Each hourly tick
trusts a maintenance plan pinned to a Git tag, decides whether a maintenance window is due,
then patches owned and enabled Linux dev VMs. It holds reboots while an SSH session is open and
writes an audit record for each run and each VM to Table storage.

- What it must do: [spec](../../specs/001-insub-maintenance-operator/spec.md)
- How it is built: [plan](../../specs/001-insub-maintenance-operator/plan.md)
- How to validate it: [quickstart](../../specs/001-insub-maintenance-operator/quickstart.md)

The merged maintenance ADRs describe the proposed
[execution model](../../docs/adr/2026-12-09-maintenance-operator-execution.md),
[plan trust](../../docs/adr/2026-12-09-maintenance-plan-trust.md), and
[state and identity boundary](../../docs/adr/2026-12-09-maintenance-state-and-identity.md).
They remain marked **proposed**. The plan's
[constitution check](../../specs/001-insub-maintenance-operator/plan.md#constitution-check)
distinguishes the authorized trial scope from outstanding architecture and exception reviews.

The operator deploys only its own supporting infrastructure. It never creates the VMs it
maintains; VM creation belongs to the Tuxlet CLI. The current
[CLI workspace](../crates/tux/README.md) provides the client foundation, not VM provisioning.

## Layout

| Path | Contents |
|------|----------|
| `Tuxlet.Maintenance/Public/` | `Invoke-MaintenanceRun`, the entry point for one tick. |
| `Tuxlet.Maintenance/Private/Adapters/` | The Azure adapter: every Az, REST, clock and sleep call. |
| `Tuxlet.Maintenance/Private/Trust/` | Tag resolution, plan fetch and trust checks. |
| `Tuxlet.Maintenance/Private/Schedule/` | Window occurrence, run ID and the missed-run check. |
| `Tuxlet.Maintenance/Private/Eligibility/` | Which VMs are owned, enabled and in scope. |
| `Tuxlet.Maintenance/Private/Patching/` | Per-VM assess, install, session check and reboot. |
| `Tuxlet.Maintenance/Private/Records/` | Run lock, run and VM records, progress markers, health row. |
| `Tuxlet.Maintenance/Schemas/` | Copies of the record and plan contracts, kept byte-identical by tests. |
| `Tuxlet.Maintenance/VmScripts/` | Copy of the script sent to VMs with Run Command. |
| `runbooks/` | The Automation runbook and the VM-side session check script. |
| `infra/` | Bicep for the identity, roles, Table storage and Automation account. |
| `samples/` | A sample plan and digest index. |
| `tests/` | Pester suites (`Unit`, `Contract`, `Scenario`) and the fake adapter (`Fakes`). |

## Run the tests

You need PowerShell 7.4 or later and Pester 5.2 or later. No Azure access is used. A complete
merge check also needs Bash, Bicep, Az.Accounts 5.5.3 or later, and Az.Compute 11.9.0.
The Az modules are used to verify real cmdlet signatures, not to authenticate.

```powershell
pwsh -NoProfile -File src/insub-maintenance/tests/Invoke-Tests.ps1 -RequireAllTests
```

The script exits 1 if any test fails or is skipped. Omit `-RequireAllTests` for a partial
developer run that reports unavailable optional tools as skips. CI uses PowerShell 7.4 and
requires every check to run. To lint:

```powershell
Invoke-ScriptAnalyzer -Path src/insub-maintenance -Recurse -Settings src/insub-maintenance/PSScriptAnalyzerSettings.psd1
```

## The adapter rule

Only files under `Tuxlet.Maintenance/Private/Adapters/` may call Az cmdlets, web cmdlets,
`Get-Date` or `Start-Sleep`. Everything else reaches Azure, the clock and waits through an
adapter object, so the tests can swap in `tests/Fakes/FakeAdapter.psm1`.
`tests/Unit/AdapterBoundary.Tests.ps1` enforces the rule.

Parallel VM processing passes only plain data to each runspace. Each runspace builds its own
adapter from the factory hashtable.

## Operating record

The actions the operator takes, the permissions they need and how each one fails are drafted in
[research R18, "Operating record draft"](../../specs/001-insub-maintenance-operator/research.md#r18-operating-record-draft-fr-022).
The operator's role is defined in
[contracts/operator-role.md](../../specs/001-insub-maintenance-operator/contracts/operator-role.md).
