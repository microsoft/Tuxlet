# Tuxlet in-sub maintenance operator

> [!WARNING]
> **Experiment branch; not an accepted design.** This code was written on an experiment
> branch to test the spec workflow. It has not been reviewed or approved, and it has not run
> against Azure. Do not deploy it.

The operator runs in a hosting subscription as an Azure Automation runbook. Each hourly tick
trusts a maintenance plan pinned to a Git tag, decides whether a maintenance window is due,
then patches owned and enabled Linux dev VMs. It holds reboots while an SSH session is open and
writes an audit record for each run and each VM to Table storage.

- What it must do: [spec](../../specs/001-insub-maintenance-operator/spec.md)
- How it is built: [plan](../../specs/001-insub-maintenance-operator/plan.md)
- How to validate it: [quickstart](../../specs/001-insub-maintenance-operator/quickstart.md)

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

You need PowerShell 7.4 or later and Pester 5.2 or later. No Azure access is used.

```powershell
pwsh -NoProfile -File src/insub-maintenance/tests/Invoke-Tests.ps1
```

The script exits 1 if any test fails. To lint:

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
