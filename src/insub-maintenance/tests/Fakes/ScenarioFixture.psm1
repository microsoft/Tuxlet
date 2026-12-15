# Shared helpers for scenario tests: a trusted plan published on the fake GitHub routes, owned
# VMs, the adapter factory and mutation-log accessors. Import after FakeAdapter.psm1.

Import-Module (Join-Path $PSScriptRoot 'FakeAdapter.psm1')

$script:SampleRoot = Join-Path $PSScriptRoot '..\..\samples'

$script:Scenario = @{
    SubscriptionId = '00000000-0000-0000-0000-000000000000'
    DeploymentId   = 'tuxlet-test'
    OwnerId        = '00000000-0000-0000-0000-0000000000b1'
    Repo           = 'contoso/tuxlet-plans'
    Tag            = 'maintenance-stable'
    Commit         = '1111111111111111111111111111111111111111'
    PlanPath       = 'plans/linux-patching.json'
    IndexPath      = 'plans/digests.json'
}

function Get-ScenarioConstant {
    <#
    .SYNOPSIS
        Returns the scenario constants (subscription, deployment, owner, repo, tag, commit, paths).
    #>
    [CmdletBinding()]
    [OutputType([hashtable])]
    param()
    $script:Scenario.Clone()
}

function New-ScenarioConfig {
    <#
    .SYNOPSIS
        Returns administrator settings for Invoke-MaintenanceRun. Overrides replace or add keys.
    #>
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Test helper; builds in-memory objects only.')]
    [CmdletBinding()]
    [OutputType([hashtable])]
    param([hashtable]$Override = @{})
    $config = @{
        SubscriptionId  = $script:Scenario.SubscriptionId
        PlanRepo        = $script:Scenario.Repo
        PlanTag         = $script:Scenario.Tag
        PlanPath        = $script:Scenario.PlanPath
        DigestIndexPath = $script:Scenario.IndexPath
        DeploymentId    = $script:Scenario.DeploymentId
    }
    foreach ($key in $Override.Keys) { $config[$key] = $Override[$key] }
    $config
}

function New-ScenarioPlanContent {
    <#
    .SYNOPSIS
        Returns plan bytes: the sample plan unchanged, or the sample plan with top-level keys
        replaced by Override.
    #>
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Test helper; builds in-memory objects only.')]
    [CmdletBinding()]
    [OutputType([byte[]])]
    param([hashtable]$Override)
    $sample = [System.IO.File]::ReadAllBytes((Join-Path $script:SampleRoot 'plan.json'))
    if (-not $Override) { return , $sample }
    $plan = ConvertFrom-Json -InputObject ([System.Text.Encoding]::UTF8.GetString($sample)) -AsHashtable
    foreach ($key in $Override.Keys) { $plan[$key] = $Override[$key] }
    , [System.Text.UTF8Encoding]::new($false).GetBytes(($plan | ConvertTo-Json -Depth 10))
}

function Get-ScenarioDigest {
    <#
    .SYNOPSIS
        Returns the lowercase hex SHA-256 of the bytes.
    #>
    [CmdletBinding()]
    [OutputType([string])]
    param([Parameter(Mandatory)][byte[]]$Bytes)
    [Convert]::ToHexString([System.Security.Cryptography.SHA256]::HashData($Bytes)).ToLowerInvariant()
}

function Get-ScenarioRawUrl {
    <#
    .SYNOPSIS
        Returns the raw.githubusercontent.com URL for a repo, commit and path.
    #>
    [CmdletBinding()]
    [OutputType([string])]
    param([string]$Repo = $script:Scenario.Repo, [Parameter(Mandatory)][string]$Sha, [Parameter(Mandatory)][string]$Path)
    "https://raw.githubusercontent.com/$Repo/$Sha/$Path"
}

function Publish-ScenarioPlan {
    <#
    .SYNOPSIS
        Serves a plan and digest index at a commit on the fake GitHub routes and points the tag
        at that commit. By default the index lists the plan's digest, so the plan is trusted.
    .PARAMETER IndexDigest
        The digest written into the index (default: the plan's real digest).
    .PARAMETER NoTag
        Serve the files at the commit without moving the tag.
    #>
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Test helper; changes fake state only.')]
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)] $State,
        [byte[]]$PlanBytes = (New-ScenarioPlanContent),
        [string]$Repo = $script:Scenario.Repo,
        [string]$Tag = $script:Scenario.Tag,
        [string]$Sha = $script:Scenario.Commit,
        [string]$IndexDigest,
        [switch]$NoTag
    )
    if (-not $IndexDigest) { $IndexDigest = Get-ScenarioDigest -Bytes $PlanBytes }
    $index = @{ schemaVersion = 1; entries = @(@{ path = $script:Scenario.PlanPath; sha256 = $IndexDigest }) } | ConvertTo-Json -Depth 5
    Set-FakeHttpRoute -State $State -Url (Get-ScenarioRawUrl -Repo $Repo -Sha $Sha -Path $script:Scenario.PlanPath) -Bytes $PlanBytes
    Set-FakeHttpRoute -State $State -Url (Get-ScenarioRawUrl -Repo $Repo -Sha $Sha -Path $script:Scenario.IndexPath) -Text $index
    if (-not $NoTag) {
        $refs = New-GitRefsAdvertisement -HeadSha ('9' * 40) -Branches @{ main = '9' * 40 } -LightweightTags @{ $Tag = $Sha }
        Set-FakeHttpRoute -State $State -Url "https://github.com/$Repo.git/info/refs?service=git-upload-pack" -Bytes $refs
    }
}

function Add-ScenarioVm {
    <#
    .SYNOPSIS
        Adds an owned, supported, running Ubuntu VM in resource group rg-dev. Extra parameters
        are passed to Add-FakeVm; Tags are merged over the ownership tags.
    #>
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)] $State,
        [Parameter(Mandatory)] [string]$Name,
        [hashtable[]]$PendingPatches = @(
            @{ Name = 'openssl'; Classification = 'Security' }
            @{ Name = 'curl'; Classification = 'Critical' }
        ),
        [hashtable]$Tags = @{},
        [string]$PowerState = 'running',
        [hashtable]$ImageReference,
        # Extra Add-FakeVm parameters, for example @{ SshSessions = 1; RestartSeconds = 90 }.
        [hashtable]$FakeOptions = @{}
    )
    $allTags = @{ 'tuxlet-owner' = $script:Scenario.OwnerId; 'tuxlet-deployment' = $script:Scenario.DeploymentId; 'tuxlet-setup-state' = 'ready' }
    foreach ($key in $Tags.Keys) { $allTags[$key] = $Tags[$key] }
    $arguments = @{
        State          = $State
        Id             = Get-ScenarioVmId -Name $Name
        PowerState     = $PowerState
        Tags           = $allTags
        PendingPatches = $PendingPatches
    }
    if ($ImageReference) { $arguments['ImageReference'] = $ImageReference }
    foreach ($key in $FakeOptions.Keys) { $arguments[$key] = $FakeOptions[$key] }
    $null = Add-FakeVm @arguments
}

function Get-ScenarioVmId {
    <#
    .SYNOPSIS
        Returns the resource ID of a scenario VM.
    #>
    [CmdletBinding()]
    [OutputType([string])]
    param([Parameter(Mandatory)][string]$Name)
    "/subscriptions/$($script:Scenario.SubscriptionId)/resourceGroups/rg-dev/providers/Microsoft.Compute/virtualMachines/$Name"
}

function New-ScenarioFactory {
    <#
    .SYNOPSIS
        Returns the -AdapterFactory hashtable that builds fake adapters over the state.
    #>
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Test helper; builds in-memory objects only.')]
    [CmdletBinding()]
    [OutputType([hashtable])]
    param([Parameter(Mandatory)] $State, [string]$Label)
    $arguments = @{ State = $State }
    if ($Label) { $arguments['Label'] = $Label }
    @{
        ModulePath = (Resolve-Path (Join-Path $PSScriptRoot 'FakeAdapter.psm1')).ProviderPath
        Command    = 'New-FakeAdapter'
        Arguments  = $arguments
    }
}

function Invoke-ScenarioRun {
    <#
    .SYNOPSIS
        Runs Invoke-MaintenanceRun over the fake state. Label tags the adapter's log entries.
    #>
    [CmdletBinding()]
    param([Parameter(Mandatory)] $State, [hashtable]$Config = (New-ScenarioConfig), [string]$Label, [int]$ThrottleLimit = 1)
    Invoke-MaintenanceRun -AdapterFactory (New-ScenarioFactory -State $State -Label $Label) -Config $Config -ThrottleLimit $ThrottleLimit
}

function Get-ScenarioRunId {
    <#
    .SYNOPSIS
        Returns '<subscription>:<stamp>', for example Get-ScenarioRunId 20261128T0200Z.
    #>
    [CmdletBinding()]
    [OutputType([string])]
    param([string]$Stamp = '20261128T0200Z')
    "$($script:Scenario.SubscriptionId):$Stamp"
}

function Get-ScenarioMutation {
    <#
    .SYNOPSIS
        Returns mutation-log entries, optionally only those of the given methods.
    #>
    [CmdletBinding()]
    param([Parameter(Mandatory)] $State, [string[]]$Method)
    $entries = @($State['MutationLog'].ToArray())
    if ($Method) { $entries = @($entries | Where-Object { $_.Method -in $Method }) }
    $entries
}

function Get-ScenarioCall {
    <#
    .SYNOPSIS
        Returns call-log entries, optionally only those of the given methods.
    #>
    [CmdletBinding()]
    param([Parameter(Mandatory)] $State, [string[]]$Method)
    $entries = @($State['Calls'].ToArray())
    if ($Method) { $entries = @($entries | Where-Object { $_.Method -in $Method }) }
    $entries
}

function Get-ScenarioRow {
    <#
    .SYNOPSIS
        Returns one table row, or every row of a partition when RowKey is omitted.
    #>
    [CmdletBinding()]
    param([Parameter(Mandatory)] $State, [Parameter(Mandatory)][string]$Table, [Parameter(Mandatory)][string]$PartitionKey, [string]$RowKey)
    $adapter = New-FakeAdapter -State $State
    if ($RowKey) { return $adapter.TableGet($Table, $PartitionKey, $RowKey) }
    $adapter.TableQuery($Table, $PartitionKey) | Where-Object { $null -ne $_ }
}

function Get-ScenarioVmResult {
    <#
    .SYNOPSIS
        Returns the vmresults rows of a run keyed by VM name.
    #>
    [CmdletBinding()]
    [OutputType([hashtable])]
    param([Parameter(Mandatory)] $State, [string]$RunId = (Get-ScenarioRunId))
    $results = @{}
    foreach ($row in (Get-ScenarioRow -State $State -Table 'vmresults' -PartitionKey $RunId)) {
        $results[($row['vmId'] -split '/')[-1]] = $row
    }
    $results
}

Export-ModuleMember -Function Get-ScenarioConstant, New-ScenarioConfig, New-ScenarioPlanContent, Get-ScenarioDigest,
Get-ScenarioRawUrl, Publish-ScenarioPlan, Add-ScenarioVm, Get-ScenarioVmId, New-ScenarioFactory, Invoke-ScenarioRun,
Get-ScenarioRunId, Get-ScenarioMutation, Get-ScenarioCall, Get-ScenarioRow, Get-ScenarioVmResult
