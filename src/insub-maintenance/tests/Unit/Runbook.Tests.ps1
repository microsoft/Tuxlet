BeforeAll {
    $script:sourceRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
    $script:runbook = Join-Path $sourceRoot 'runbooks\Start-TuxletMaintenance.ps1'
    $script:savedModulePath = $env:PSModulePath
    $env:PSModulePath = $sourceRoot + [IO.Path]::PathSeparator + $env:PSModulePath
    Import-Module (Join-Path $sourceRoot 'Tuxlet.Maintenance\Tuxlet.Maintenance.psd1') -Force

    # Stand-ins for the Automation sandbox and Az.Accounts; each test mocks them.
    $script:stubs = @{
        'Get-AutomationVariable'    = 'param([string]$Name)'
        'Disable-AzContextAutosave' = 'param([string]$Scope)'
        'Connect-AzAccount'         = 'param([switch]$Identity, [string]$AccountId, [string]$Subscription, [string]$Scope)'
        'Set-AzContext'             = 'param([string]$SubscriptionId, [string]$Scope)'
        'Get-AzContext'             = 'param()'
    }
    foreach ($name in $stubs.Keys) {
        Set-Item -Path "function:global:$name" -Value ([scriptblock]::Create("[CmdletBinding()] $($stubs[$name]) throw 'stub $name must be mocked'"))
    }

    # Mock bodies run beneath the runbook's script scope, so they reach test state through these
    # uniquely named variables rather than $script:.
    $script:runbookTestState = @{}
    $script:subscriptionId = '00000000-0000-0000-0000-000000000000'
    $script:automationVariables = @{
        OperatorClientId     = '00000000-0000-0000-0000-0000000000c1'
        StorageTableEndpoint = 'https://example.table.core.windows.net'
        PlanRepo             = 'contoso/tuxlet-plans'
        PlanTag              = 'maintenance-stable'
        PlanPath             = 'plans/linux-patching.json'
        DigestIndexPath      = 'plans/digests.json'
        DeploymentId         = 'tuxlet-test'
        TagOwner             = 'custom-owner'
    }
}

AfterAll {
    foreach ($name in $stubs.Keys) {
        Remove-Item -Path "function:global:$name" -ErrorAction SilentlyContinue
    }
    $env:PSModulePath = $savedModulePath
}

Describe 'Start-TuxletMaintenance runbook' {
    BeforeEach {
        $runbookTestState.Clear()
        Mock Get-AutomationVariable { if ($automationVariables.ContainsKey($Name)) { $automationVariables[$Name] } else { throw "Variable '$Name' not found." } }
        Mock Disable-AzContextAutosave { }
        Mock Connect-AzAccount { }
        Mock Set-AzContext { [pscustomobject]@{ Subscription = [pscustomobject]@{ Id = $SubscriptionId } } }
    }

    It 'signs in as the operator identity and passes the admin settings and an adapter factory' {
        Mock Invoke-MaintenanceRun {
            $runbookTestState['Factory'] = $AdapterFactory; $runbookTestState['Config'] = $Config; $runbookTestState['ThrottleLimit'] = $ThrottleLimit
            @{ runId = '00000000-0000-0000-0000-000000000000:20250104T0200Z'; status = 'completed'; counts = @{ considered = 2; succeeded = 1; rebootHeld = 0; failed = 1; unverified = 0; skipped = 0; notReached = 0 } }
        }

        $output = & $runbook -SubscriptionId $subscriptionId

        $output | Should -Be 'Run 00000000-0000-0000-0000-000000000000:20250104T0200Z: completed; considered=2 succeeded=1 rebootHeld=0 failed=1 unverified=0 skipped=0 notReached=0'
        Should -Invoke Disable-AzContextAutosave -Times 1 -Exactly -ParameterFilter { $Scope -eq 'Process' }
        Should -Invoke Connect-AzAccount -Times 1 -Exactly -ParameterFilter {
            $Identity -and $AccountId -eq '00000000-0000-0000-0000-0000000000c1' -and
            $Subscription -eq '00000000-0000-0000-0000-000000000000' -and $Scope -eq 'Process'
        }
        Should -Invoke Set-AzContext -Times 1 -Exactly -ParameterFilter { $SubscriptionId -eq '00000000-0000-0000-0000-000000000000' -and $Scope -eq 'Process' }
        $runbookTestState.ThrottleLimit | Should -Be 10
        $runbookTestState.Config['SubscriptionId'] | Should -Be '00000000-0000-0000-0000-000000000000'
        $runbookTestState.Config['PlanRepo'] | Should -Be 'contoso/tuxlet-plans'
        $runbookTestState.Config['DeploymentId'] | Should -Be 'tuxlet-test'
        $runbookTestState.Config['TagOwner'] | Should -Be 'custom-owner'
        $runbookTestState.Config.ContainsKey('TagSetupState') | Should -BeFalse
        $runbookTestState.Factory['Command'] | Should -Be 'New-AzureAdapter'
        $runbookTestState.Factory['ModulePath'] | Should -Be (Get-Module Tuxlet.Maintenance).Path
        $runbookTestState.Factory['Arguments']['TableEndpoint'] | Should -Be 'https://example.table.core.windows.net'
        $runbookTestState.Factory['Arguments']['OperatorClientId'] | Should -Be '00000000-0000-0000-0000-0000000000c1'
    }

    It 'builds a factory that New-AdapterFromFactory resolves to a valid adapter' {
        Mock Invoke-MaintenanceRun { $runbookTestState['Factory'] = $AdapterFactory; $null }
        $null = & $runbook -SubscriptionId $subscriptionId
        Mock -ModuleName Tuxlet.Maintenance Import-AzureAdapterModule { }
        Mock -ModuleName Tuxlet.Maintenance Disable-AzContextAutosave { }
        Mock -ModuleName Tuxlet.Maintenance Connect-AzAccount { }
        Mock -ModuleName Tuxlet.Maintenance Get-AzContext { [pscustomobject]@{ Account = 'managed-identity' } }

        $adapter = InModuleScope Tuxlet.Maintenance -Parameters @{ F = $runbookTestState.Factory } { param($F) New-AdapterFromFactory -Factory $F }

        $adapter.PSObject.TypeNames | Should -Contain 'Tuxlet.Maintenance.AzureAdapter'
    }

    It 'reports when no run is due' {
        Mock Invoke-MaintenanceRun { $null }
        & $runbook -SubscriptionId $subscriptionId | Should -BeLike 'No run due*'
    }

    It 'fails closed before maintenance when the selected subscription does not match' {
        Mock Set-AzContext { [pscustomobject]@{ Subscription = [pscustomobject]@{ Id = '11111111-1111-1111-1111-111111111111' } } }
        Mock Invoke-MaintenanceRun { throw 'Maintenance must not run with a mismatched context.' }

        { & $runbook -SubscriptionId $subscriptionId } | Should -Throw '*does not match the requested hosting subscription*'
        Should -Invoke Invoke-MaintenanceRun -Times 0
    }

    It 'rejects a malformed subscription identifier before sign-in' {
        { & $runbook -SubscriptionId 'not-a-subscription' } | Should -Throw '*SubscriptionId*'
        Should -Invoke Connect-AzAccount -Times 0
    }

    It 'throws on a <Status> plan so the job shows Failed' -TestCases @(@{ Status = 'rejected' }, @{ Status = 'unavailable' }) {
        Mock Invoke-MaintenanceRun { @{ runId = '00000000-0000-0000-0000-000000000000:20250104T0200Z'; status = $Status; statusReason = 'plan untrusted: digest not listed' } }.GetNewClosure()

        { & $runbook -SubscriptionId $subscriptionId } | Should -Throw "Maintenance run ${Status}: plan untrusted: digest not listed"
    }
}
