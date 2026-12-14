# Initial integration trial

Use this procedure to deploy and exercise the maintenance operator on a few disposable,
existing Linux VMs. It is for the administrator running the trial, with Azure subscription,
RBAC and Automation experience. It does not establish production readiness or full M1
acceptance.

The human cleanup review on 2026-12-08 authorized the technology choices for main and this
trial scope; see the [spec review record](../../specs/001-insub-maintenance-operator/spec.md).
That review did not authorize this session to perform Azure operations. Execute the live
steps only with separate authorization for the target subscription.

The merged maintenance ADRs remain **proposed**. See the
[plan's constitution check](../../specs/001-insub-maintenance-operator/plan.md#constitution-check)
for the outstanding approval and evidence gaps; merging the proposals did not record their
acceptance or approve a constitution exception.

## Trial boundaries

- Deploy only the operator, its identity, storage, permissions and Automation resources.
  VM creation belongs to the Tuxlet CLI. The current CLI workspace does not implement VM
  provisioning; existing CLI-created test VMs are a prerequisite, not something this
  procedure provisions.
- Use an isolated test subscription and a unique deployment ID. The operator discovers VMs
  across that subscription. Maintenance is opt-out for owned, eligible VMs: inventory the
  matching deployment tags before running, not just the intended test resource group.
- Start with a few disposable Ubuntu 22.04/24.04 VMs with known non-kernel updates. Use the
  ownership and setup tags defined in [administrator settings](../../specs/001-insub-maintenance-operator/contracts/admin-settings.md).
  Prevent independent guest patching as described in
  [research R13](../../specs/001-insub-maintenance-operator/research.md).
- Keep the plan tag, plan window and administrator window unchanged from the first tick
  until the run is complete. Do not exercise crash recovery or lease takeover in this trial.
- Keep each job well below Automation's three-hour cloud-job limit. PowerShell jobs stopped
  at that limit are not automatically restarted; see [research R10](../../specs/001-insub-maintenance-operator/research.md#r10-scale-and-time-fr-023-sc-010).
- Leave scheduling unattached until package imports, permissions and a manual tick work.
  Stop and inspect any interrupted or hung job; do not launch a replacement while Azure
  patching or restart operations might still be active.

## Prepare inputs and artifacts

Run commands from the repository root in PowerShell 7.4 or later. Local checks need Pester,
PSScriptAnalyzer, Bash, standalone Bicep and the Az cmdlet versions listed in the
[operator README](README.md#run-the-tests).

```powershell
pwsh -NoProfile -File src\insub-maintenance\tests\Invoke-Tests.ps1 -RequireAllTests
$findings = @(Invoke-ScriptAnalyzer -Path src\insub-maintenance -Recurse `
    -Settings src\insub-maintenance\PSScriptAnalyzerSettings.psd1)
$findings
if ($findings.Count -gt 0) { throw 'Resolve analyzer findings before the trial.' }

New-Item -ItemType Directory -Path .local -Force | Out-Null
.\src\insub-maintenance\infra\New-MaintenancePackage.ps1 `
    -OutputPath .local\Tuxlet.Maintenance.zip
```

The package builder refuses to overwrite an existing archive and reports its SHA-256.
Publish the archive and `runbooks\Start-TuxletMaintenance.ps1` to immutable HTTPS URLs
reachable by Automation. Record their hashes and source commit. Artifact upload and hosting
are administrator prerequisites, not implemented by the templates. Do not publish private
configuration or credentials; do not commit signed URLs.

Publish a valid plan and digest index to a public test repository, with the paths matching
the configured `planPath` and `digestIndexPath`. If using the samples unchanged, their paths
in that repository must be `plans/linux-patching.json` and `plans/digests.json`. Protect the
release tag. Record its resolved commit and the plan's raw-byte SHA-256. A digest index in
the same repository does not protect against a compromised publisher.

Use `infra\main.bicepparam.example` to prepare an ignored local parameter file, for example
`.local\maintenance.bicepparam`. Change its `using` line to:

```bicep
using '../src/insub-maintenance/infra/main.bicep'
```

Set `ownerId`, administrator object IDs, region, deployment ID (at most 34 characters),
`moduleContentUri`, `runbookContentUri` and the plan settings. Keep `scheduleEnabled = false`.
The templates do not enforce artifact URL immutability; check the URLs yourself. Use a
commit SHA in raw GitHub URLs, not a branch or moving tag.

Record a before snapshot for each VM using the test administrator/harness identity: power
state, boot time, kernel version and packages, pending updates, tags and patch mode. Do not
give the operator extra permissions to gather trial evidence.

## Deploy and check readiness

The administrator needs Azure CLI sign-in and subscription deployment permissions, including
creating the resources, custom roles and role assignments in the template. The target region
must support Automation PowerShell 7.4 and have the required Azure resource providers
registered. Run these commands only after deployment authorization:

```powershell
$subscriptionId = '<hosting-subscription-guid>'
$location = '<azure-region>'

az deployment sub create --subscription $subscriptionId --location $location `
    --name tuxlet-maint-trial `
    --template-file src\insub-maintenance\infra\main.bicep `
    --parameters .local\maintenance.bicepparam
if ($LASTEXITCODE -ne 0) { throw 'Operator deployment failed; inspect remaining resources.' }

$outputs = az deployment sub show --subscription $subscriptionId `
    --name tuxlet-maint-trial --query properties.outputs --output json | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { throw 'Could not read operator deployment outputs.' }
$rg = $outputs.resourceGroupName.value
$aa = $outputs.automationAccountName.value
$accountUrl = "https://management.azure.com/subscriptions/$subscriptionId/resourceGroups/$rg/providers/Microsoft.Automation/automationAccounts/$aa"

az rest --method get `
    --url "$accountUrl/runtimeEnvironments/tuxlet-powershell-7-4/packages?api-version=2024-10-23" `
    --query "value[].{name:name,state:properties.provisioningState,version:properties.version,error:properties.error}" `
    --output json
az rest --method get `
    --url "$accountUrl/runbooks/Start-TuxletMaintenance?api-version=2024-10-23" `
    --query "properties.{state:state,runtime:runtimeEnvironment}" --output json
```

Require successful imports of `Az.Accounts` 5.5.3, `Az.Compute` 11.9.0,
`Az.ResourceGraph` 1.3.0, `Az.Resources` 10.2.0 and `Tuxlet.Maintenance` 0.1.0.
The runbook must be published and bound to `tuxlet-powershell-7-4`. Deployment completion
alone does not prove import completion or RBAC propagation. Inspect the deployed role
assignments against the [operator role contract](../../specs/001-insub-maintenance-operator/contracts/operator-role.md);
do not work around propagation failures with broader permissions.

The local manual-run commands below additionally need `Az.Accounts` and `Az.Automation`.
Authenticate as the trial administrator and select the hosting subscription explicitly.
The runbook itself authenticates with its deployed user-assigned managed identity.

```powershell
Connect-AzAccount -Subscription $subscriptionId
Start-AzAutomationRunbook -ResourceGroupName $rg -AutomationAccountName $aa `
    -Name Start-TuxletMaintenance -Parameters @{ SubscriptionId = $subscriptionId }
```

A manual tick can patch and restart eligible VMs if a maintenance window is open. Outside a
window, a successful job with no run record is expected; it does not prove patching works.
Inspect job output/errors and both tables before proceeding.

## Exercise the full path

Use separate VMs for the eligible patch/restart path, an SSH-held reboot, and negative
controls (disabled, stopped, unowned or mismatched deployment). Reboot tests require known
non-kernel updates that actually request a reboot, not merely any pending update.

1. During the fixed maintenance window, run a manual tick. Confirm trusted plan identity,
   an audited result for each discovered VM, assessment-based verification of eligible
   updates, and unchanged snapshots for negative controls. Confirm kernel packages remain
   unchanged. A completed run does not mean every VM succeeded: inspect each outcome.
2. Keep an interactive SSH terminal open on the reboot-test VM. Confirm the result is
   `rebootHeld` and the boot time does not change. Unreadable session state must also hold
   the reboot.
3. Close that SSH session and wait for the next maintenance window. A tick in a completed
   run's window deliberately does not revisit the VM. Confirm exactly one restart in the
   next run and a successful post-restart assessment.
4. Between completed runs, point the test tag to a plan whose digest does not match the
   index. Confirm rejection, no VM changes, and a health record describing the failure.
   Restore the valid plan before enabling ongoing scheduling.
5. After successful manual checks, set `scheduleEnabled = true` in the local parameter
   file and repeat the deployment command. Confirm the hourly job runs with all developer
   clients closed. Record its job ID and table results.

Record input revisions, effective window, job/run IDs, per-VM outcomes, boot times and
before/after package snapshots in the test subscription. Do not copy VM content or secrets
into the repository. The broader [live acceptance scenarios](../../specs/001-insub-maintenance-operator/quickstart.md#part-b-controlled-live-runs-m1-gate-not-yet-demonstrated)
remain separate work, including scale and recovery testing.

## Stop, inspect and clean up

Disable the actual schedule before changing inputs or cleaning up:

```powershell
Set-AzAutomationSchedule -ResourceGroupName $rg -AutomationAccountName $aa `
    -Name tuxlet-maint-hourly -IsEnabled $false
```

Redeploying with `scheduleEnabled = false` does **not** disable or detach an existing
schedule. Disabling scheduling does not stop a running job or cancel Azure operations
already submitted. Inspect those separately before permitting another run.

Export the relevant run and VM rows first. Remove only trial-owned operator resources,
custom role definitions, role assignments, temporary grants and published test artifacts;
subscription-level role definitions/assignments may outlive deletion of the operator
resource group. Remove test VMs through their normal Tuxlet lifecycle, not operator teardown.
Confirm the inventory of trial resources and grants is empty, retaining evidence in the
hosting subscription according to the agreed retention policy.

## Known limits, not trial acceptance claims

| Limit | Trial handling |
| --- | --- |
| A moved plan/window can change the run ID used to locate an interrupted run. Resume-plan rejection has no dedicated audit row. | Keep inputs fixed while a run is active; do not use this trial to claim recovery coverage. |
| A hung patch call can outlive the run lease; interruption near the window end can leave a run `inProgress`. | Disable scheduling and inspect both the job and Azure operations before restarting. |
| A crash during the final health write can leave health stale despite completed run rows. | Compare health with the run and VM rows directly. |
| A recorded restart marker prevents a second restart, but a crash before the actual restart request can leave it unissued. | Verify boot time and assessment; do not infer a restart from the marker alone. |
| Fairness for VMs not reached within a window is not guaranteed. | Keep the trial small; 50-VM capacity and rotation are not demonstrated. |
| Automation imports, table-scoped roles, parallel Az sessions, guest package exclusions and Run Command behavior have not been proven live. | Treat these as trial observations to record, not guarantees supplied by local tests. |
| Active alerting, detached/agent session protection, kernel fixes, retention policy and broader support-access acceptance are outside this trial. | Do not use the operator for production maintenance or claim the M1 exit gate is met. |
