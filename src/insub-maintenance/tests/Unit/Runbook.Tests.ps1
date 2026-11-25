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
        'Connect-AzAccount'         = 'param([switch]$Identity, [string]$AccountId)'
        'Get-AzContext'             = 'param()'
    }
    foreach ($name in $stubs.Keys) {
        Set-Item -Path "function:global:$name" -Value ([scriptblock]::Create("[CmdletBinding()] $($stubs[$name]) throw 'stub $name must be mocked'"))
    }

    # Mock bodies run beneath the runbook's script scope, so they reach test state through these
    # uniquely named variables rather than $script:.
    $script:runbookTestState = @{}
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
        Mock Get-AzContext { [pscustomobject]@{ Subscription = [pscustomobject]@{ Id = '00000000-0000-0000-0000-000000000000' } } }
    }

    It 'signs in as the operator identity and passes the admin settings and an adapter factory' {
        Mock Invoke-MaintenanceRun {
            $runbookTestState['Factory'] = $AdapterFactory; $runbookTestState['Config'] = $Config; $runbookTestState['ThrottleLimit'] = $ThrottleLimit
            @{ runId = '00000000-0000-0000-0000-000000000000:20250104T0200Z'; status = 'completed'; counts = @{ considered = 2; succeeded = 1; rebootHeld = 0; failed = 1; unverified = 0; skipped = 0; notReached = 0 } }
        }

        $output = & $runbook

        $output | Should -Be 'Run 00000000-0000-0000-0000-000000000000:20250104T0200Z: completed; considered=2 succeeded=1 rebootHeld=0 failed=1 unverified=0 skipped=0 notReached=0'
        Should -Invoke Connect-AzAccount -Times 1 -Exactly -ParameterFilter { $Identity -and $AccountId -eq '00000000-0000-0000-0000-0000000000c1' }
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
        $null = & $runbook
        Mock -ModuleName Tuxlet.Maintenance Import-AzureAdapterModule { }
        Mock -ModuleName Tuxlet.Maintenance Get-AzContext { [pscustomobject]@{ Account = 'managed-identity' } }

        $adapter = InModuleScope Tuxlet.Maintenance -Parameters @{ F = $runbookTestState.Factory } { param($F) New-AdapterFromFactory -Factory $F }

        $adapter.PSObject.TypeNames | Should -Contain 'Tuxlet.Maintenance.AzureAdapter'
    }

    It 'reports when no run is due' {
        Mock Invoke-MaintenanceRun { $null }
        & $runbook | Should -BeLike 'No run due*'
    }

    It 'throws on a <Status> plan so the job shows Failed' -TestCases @(@{ Status = 'rejected' }, @{ Status = 'unavailable' }) {
        Mock Invoke-MaintenanceRun { @{ runId = '00000000-0000-0000-0000-000000000000:20250104T0200Z'; status = $Status; statusReason = 'plan untrusted: digest not listed' } }.GetNewClosure()

        { & $runbook } | Should -Throw "Maintenance run ${Status}: plan untrusted: digest not listed"
    }
}
