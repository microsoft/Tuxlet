#Requires -Version 7.4
<#
.SYNOPSIS
    Azure Automation entry point for the hourly Tuxlet maintenance tick.
.DESCRIPTION
    Runs as the operator user-assigned managed identity. Reads the administrator's Automation
    variables (contracts/admin-settings.md), then calls Invoke-MaintenanceRun with an adapter
    factory that names the exported New-AzureAdapter, so every runspace builds its own Azure
    adapter (research R10).

    Writes one summary line and never writes a token. Throws when the plan is rejected or
    unavailable, so the Automation job shows Failed.

    SubscriptionId is supplied by the deployed schedule (or by the administrator for a
    manual job). Never infer it from an Automation sandbox's inherited/default Az context.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidatePattern('^[0-9a-fA-F]{8}-(?:[0-9a-fA-F]{4}-){3}[0-9a-fA-F]{12}$')]
    [string]$SubscriptionId
)

$ErrorActionPreference = 'Stop'

function Get-OptionalAutomationVariable {
    param([Parameter(Mandatory)] [string]$Name)

    try {
        Get-AutomationVariable -Name $Name
    }
    catch {
        $null
    }
}

$operatorClientId = Get-AutomationVariable -Name 'OperatorClientId'
$null = Disable-AzContextAutosave -Scope Process
$null = Connect-AzAccount -Identity -AccountId $operatorClientId -Subscription $SubscriptionId -Scope Process
$context = Set-AzContext -SubscriptionId $SubscriptionId -Scope Process

if ([string]$context.Subscription.Id -ne $SubscriptionId) {
    throw 'The operator identity context does not match the requested hosting subscription.'
}

$config = @{
    SubscriptionId  = $subscriptionId
    PlanRepo        = Get-AutomationVariable -Name 'PlanRepo'
    PlanTag         = Get-AutomationVariable -Name 'PlanTag'
    PlanPath        = Get-AutomationVariable -Name 'PlanPath'
    DigestIndexPath = Get-AutomationVariable -Name 'DigestIndexPath'
    DeploymentId    = Get-AutomationVariable -Name 'DeploymentId'
}
foreach ($name in 'TagOwner', 'TagDeployment', 'TagSetupState') {
    $value = Get-OptionalAutomationVariable -Name $name
    if ($value) {
        $config[$name] = $value
    }
}

Import-Module Tuxlet.Maintenance
$factory = @{
    ModulePath = (Get-Module Tuxlet.Maintenance | Select-Object -First 1).Path
    Command    = 'New-AzureAdapter'
    Arguments  = @{
        SubscriptionId   = $subscriptionId
        TableEndpoint    = Get-AutomationVariable -Name 'StorageTableEndpoint'
        OperatorClientId = $operatorClientId
    }
}

# research R10: VMs are processed in up to 10 parallel runspaces (tasks.md T049).
$record = Invoke-MaintenanceRun -AdapterFactory $factory -Config $config -ThrottleLimit 10

if ($null -eq $record) {
    Write-Output 'No run due: outside the maintenance window, already completed, or owned by another job.'
    return
}

$summary = "Run $($record['runId']): $($record['status'])"
if ($record['statusReason']) {
    $summary += " ($($record['statusReason']))"
}
$counts = $record['counts']
if ($counts -is [System.Collections.IDictionary]) {
    $summary += '; ' + (@('considered', 'succeeded', 'rebootHeld', 'failed', 'unverified', 'skipped', 'notReached' | ForEach-Object { "$_=$($counts[$_])" }) -join ' ')
}
Write-Output $summary

if ($record['status'] -in 'rejected', 'unavailable') {
    throw "Maintenance run $($record['status']): $($record['statusReason'])"
}
