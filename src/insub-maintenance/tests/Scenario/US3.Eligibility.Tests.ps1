BeforeAll {
    $root = Join-Path $PSScriptRoot '..\..'
    Import-Module (Join-Path $root 'Tuxlet.Maintenance\Tuxlet.Maintenance.psd1') -Force
    Import-Module (Join-Path $root 'tests\Fakes\FakeAdapter.psm1') -Force
    Import-Module (Join-Path $root 'tests\Fakes\ScenarioFixture.psm1') -Force

    $script:runId = Get-ScenarioRunId
    # FR-008: the only methods that may change anything. AssessPatches is read-only on the VM.
    $script:allowedMutations = 'InstallPatches', 'AssessPatches', 'RunSessionCheck', 'RestartVm', 'TableInsert', 'TableReplace', 'TableUpsert'

    function New-Us3State {
        [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Test helper; builds in-memory objects only.')]
        param([byte[]]$PlanBytes = (New-ScenarioPlanContent))
        $state = New-FakeState
        Publish-ScenarioPlan -State $state -PlanBytes $PlanBytes
        Add-ScenarioVm -State $state -Name 'vm-ok'
        $state
    }

    function Remove-VmTag {
        [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Test helper; changes fake state only.')]
        param($State, [string]$Name, [string]$Tag)
        $null = $State['Vms'][(Get-ScenarioVmId -Name $Name)]['Tags'].TryRemove($Tag, [ref]$null)
    }

    function Get-VmSnapshot($State, [string]$Name) {
        $vm = $State['Vms'][(Get-ScenarioVmId -Name $Name)]
        @{
            PowerState = $vm['PowerState']
            BootCount  = $vm['BootCount']
            Pending    = @($vm['PendingPatches'].Keys | Sort-Object) -join ','
            Deleted    = $vm['Deleted']
        }
    }

    # A skipped VM keeps its update state, power state and boot count, and the mutation log has
    # no entry for it.
    function Assert-Untouched($State, [string]$Name, [hashtable]$Before) {
        $after = Get-VmSnapshot $State $Name
        foreach ($key in $Before.Keys) { $after[$key] | Should -Be $Before[$key] -Because "$Name $key" }
        $id = Get-ScenarioVmId -Name $Name
        @(Get-ScenarioMutation -State $State | Where-Object { $_.VmId -eq $id }) | Should -BeNullOrEmpty
    }

    function Assert-Skipped($State, [string]$Name, [string]$Reason) {
        $result = (Get-ScenarioVmResult -State $State)[$Name]
        $result | Should -Not -BeNullOrEmpty -Because "$Name needs an audit row"
        $result.outcome | Should -Be 'skipped'
        $result.reason | Should -Be $Reason
        $result.action | Should -Be 'none'
        $result
    }

    function Assert-OnlyAllowedMutation($State) {
        @(Get-ScenarioMutation -State $State | Where-Object { $_.Method -notin $script:allowedMutations }) | Should -BeNullOrEmpty
    }
}

Describe 'US3: ineligible VMs stay unchanged' {
    It 'scenario 1: a <PowerState> VM is skipped as notRunning and stays <PowerState>' -TestCases @(
        @{ PowerState = 'stopped' }
        @{ PowerState = 'deallocated' }
    ) {
        $state = New-Us3State
        Add-ScenarioVm -State $state -Name 'vm-off' -PowerState $PowerState
        $before = Get-VmSnapshot $state 'vm-off'

        $run = Invoke-ScenarioRun -State $state

        $null = Assert-Skipped $state 'vm-off' 'notRunning'
        Assert-Untouched $state 'vm-off' $before
        (Get-ScenarioVmResult -State $state)['vm-ok'].outcome | Should -Be 'succeeded'
        $run.counts.skipped | Should -Be 1
    }

    It 'scenario 2: a VM with maintenance disabled is skipped as disabled' {
        $state = New-Us3State
        Add-ScenarioVm -State $state -Name 'vm-disabled' -Tags @{ 'tuxlet-maintenance' = 'disabled' }
        $before = Get-VmSnapshot $state 'vm-disabled'

        $null = Invoke-ScenarioRun -State $state

        $null = Assert-Skipped $state 'vm-disabled' 'disabled'
        Assert-Untouched $state 'vm-disabled' $before
        (Get-ScenarioVmResult -State $state)['vm-ok'].outcome | Should -Be 'succeeded'
    }

    It 'scenario 2: a subscription with maintenance disabled skips every VM as disabled' {
        $state = New-Us3State
        Add-ScenarioVm -State $state -Name 'vm2'
        $state['SubscriptionTags']['tuxlet-maintenance'] = ' Disabled '
        $before = @{ 'vm-ok' = Get-VmSnapshot $state 'vm-ok'; vm2 = Get-VmSnapshot $state 'vm2' }

        $run = Invoke-ScenarioRun -State $state

        foreach ($name in 'vm-ok', 'vm2') {
            $null = Assert-Skipped $state $name 'disabled'
            Assert-Untouched $state $name $before[$name]
        }
        $run.status | Should -Be 'completed'
        $run.counts.skipped | Should -Be 2
    }

    It 'scenario 3: <Case> is skipped as unowned' -TestCases @(
        @{ Case = 'a VM with no owner tag'; Remove = 'tuxlet-owner'; Tags = @{} }
        @{ Case = 'a VM with an empty owner tag'; Remove = $null; Tags = @{ 'tuxlet-owner' = ' ' } }
        @{ Case = 'a VM of another deployment'; Remove = $null; Tags = @{ 'tuxlet-deployment' = 'someone-else' } }
        @{ Case = 'a VM whose deployment differs only by case'; Remove = $null; Tags = @{ 'tuxlet-deployment' = 'TUXLET-TEST' } }
        @{ Case = 'edge missing attribution: an owner but no deployment'; Remove = 'tuxlet-deployment'; Tags = @{} }
    ) {
        $state = New-Us3State
        Add-ScenarioVm -State $state -Name 'vm-unowned' -Tags $Tags
        if ($Remove) { Remove-VmTag $state 'vm-unowned' $Remove }
        $before = Get-VmSnapshot $state 'vm-unowned'

        $null = Invoke-ScenarioRun -State $state

        $null = Assert-Skipped $state 'vm-unowned' 'unowned'
        Assert-Untouched $state 'vm-unowned' $before
    }

    It 'scenario 4: <Case> is skipped as <Reason>' -TestCases @(
        @{ Case = 'an unsupported OS'; Reason = 'ineligible:unsupportedOs'; Arguments = @{ ImageReference = @{ Publisher = 'RedHat'; Offer = 'RHEL'; Sku = '9-lvm' } } }
        @{ Case = 'setup still running'; Reason = 'ineligible:setupIncomplete'; Arguments = @{ Tags = @{ 'tuxlet-setup-state' = 'customizing' } } }
        @{ Case = 'platform automatic patching'; Reason = 'ineligible:platformAutoPatching'; Arguments = @{ FakeOptions = @{ PatchMode = 'AutomaticByPlatform' } } }
    ) {
        $state = New-Us3State
        Add-ScenarioVm -State $state -Name 'vm-x' @Arguments
        $before = Get-VmSnapshot $state 'vm-x'

        $null = Invoke-ScenarioRun -State $state

        $null = Assert-Skipped $state 'vm-x' $Reason
        Assert-Untouched $state 'vm-x' $before
        (Get-ScenarioVmResult -State $state)['vm-ok'].outcome | Should -Be 'succeeded'
    }

    It 'scenario 4: a VM with no setup-state tag is skipped as ineligible:setupIncomplete' {
        $state = New-Us3State
        Add-ScenarioVm -State $state -Name 'vm-new'
        Remove-VmTag $state 'vm-new' 'tuxlet-setup-state'
        $before = Get-VmSnapshot $state 'vm-new'

        $null = Invoke-ScenarioRun -State $state

        $null = Assert-Skipped $state 'vm-new' 'ineligible:setupIncomplete'
        Assert-Untouched $state 'vm-new' $before
    }

    It 'scenario 4: honours Config.TagSetupState' {
        $state = New-Us3State
        Add-ScenarioVm -State $state -Name 'vm-custom' -Tags @{ 'contoso-setup' = 'ready' }
        Remove-VmTag $state 'vm-custom' 'tuxlet-setup-state'

        $null = Invoke-ScenarioRun -State $state -Config (New-ScenarioConfig -Override @{ TagSetupState = 'contoso-setup' })

        $results = Get-ScenarioVmResult -State $state
        $results['vm-custom'].outcome | Should -Be 'succeeded'
        $results['vm-ok'].reason | Should -Be 'ineligible:setupIncomplete'
    }

    It 'scenario 4: a VM the plan does not target is skipped as ineligible:notTargeted' {
        $state = New-Us3State -PlanBytes (New-ScenarioPlanContent -Override @{ targets = @{ deploymentIds = @('another-deployment') } })
        $before = Get-VmSnapshot $state 'vm-ok'

        $null = Invoke-ScenarioRun -State $state

        $null = Assert-Skipped $state 'vm-ok' 'ineligible:notTargeted'
        Assert-Untouched $state 'vm-ok' $before
    }

    It 'scenario 5: a VM stopped after the listing is skipped as notRunning and never started' {
        $state = New-Us3State
        Add-ScenarioVm -State $state -Name 'vm-stopping' -PowerState 'stopped' -FakeOptions @{ GraphPowerState = 'running' }
        $before = Get-VmSnapshot $state 'vm-stopping'

        $null = Invoke-ScenarioRun -State $state

        $result = Assert-Skipped $state 'vm-stopping' 'notRunning'
        $result.stage | Should -Be 'eligibility'
        Assert-Untouched $state 'vm-stopping' $before
        @(Get-ScenarioCall -State $state -Method GetPowerState | Where-Object { $_.Target -eq (Get-ScenarioVmId -Name 'vm-stopping') }).Count | Should -Be 1
    }

    It 'scenario 5: a VM deleted after the listing is skipped as notRunning (deleted) and never recreated' {
        $state = New-Us3State
        Add-ScenarioVm -State $state -Name 'vm-gone' -FakeOptions @{ Deleted = $true }
        $before = Get-VmSnapshot $state 'vm-gone'

        $null = Invoke-ScenarioRun -State $state

        $result = Assert-Skipped $state 'vm-gone' 'notRunning:deleted'
        $result.stage | Should -Be 'eligibility'
        Assert-Untouched $state 'vm-gone' $before
        (Get-ScenarioVmResult -State $state)['vm-ok'].outcome | Should -Be 'succeeded'
    }

    It 'scenario 5: a VM <After> during install is failed with the observed state and left <After>' -TestCases @(
        @{ After = 'stopped'; Observed = 'observed state: stopped' }
        @{ After = 'deallocated'; Observed = 'observed state: deallocated' }
        @{ After = 'deleted'; Observed = 'observed state: deleted' }
    ) {
        $state = New-Us3State
        Add-ScenarioVm -State $state -Name 'vm-lost' -FakeOptions @{ AfterInstall = $After }

        $null = Invoke-ScenarioRun -State $state

        $result = (Get-ScenarioVmResult -State $state)['vm-lost']
        $result.outcome | Should -Be 'failed'
        $result.stage | Should -Be 'install'
        $result.reason | Should -Be $Observed
        $vm = $state['Vms'][(Get-ScenarioVmId -Name 'vm-lost')]
        if ($After -eq 'deleted') { $vm['Deleted'] | Should -BeTrue } else { $vm['PowerState'] | Should -Be $After }
        $vm['BootCount'] | Should -Be 0
        @(Get-ScenarioMutation -State $state | Where-Object { $_.VmId -eq (Get-ScenarioVmId -Name 'vm-lost') }).Method | Should -Be @('InstallPatches')
    }

    It 'edge invalid enablement setting at VM scope: skipped as disabled:settingInvalid' {
        $state = New-Us3State
        Add-ScenarioVm -State $state -Name 'vm-typo' -Tags @{ 'tuxlet-maintenance' = 'enabeld' }
        $before = Get-VmSnapshot $state 'vm-typo'

        $run = Invoke-ScenarioRun -State $state

        $null = Assert-Skipped $state 'vm-typo' 'disabled:settingInvalid'
        Assert-Untouched $state 'vm-typo' $before
        (Get-ScenarioVmResult -State $state)['vm-ok'].outcome | Should -Be 'succeeded'
        $run['statusReason'] | Should -BeNullOrEmpty
    }

    It 'an explicit enabled setting at <Scope> scope keeps the VM eligible' -TestCases @(
        @{ Scope = 'VM' }
        @{ Scope = 'subscription' }
    ) {
        $state = New-Us3State
        if ($Scope -eq 'VM') { $state['Vms'][(Get-ScenarioVmId -Name 'vm-ok')]['Tags']['tuxlet-maintenance'] = 'Enabled' }
        else { $state['SubscriptionTags']['tuxlet-maintenance'] = 'enabled' }

        $null = Invoke-ScenarioRun -State $state

        (Get-ScenarioVmResult -State $state)['vm-ok'].outcome | Should -Be 'succeeded'
    }

    It 'edge invalid enablement setting at subscription scope: every VM is disabled:settingInvalid and the run says so' {
        $state = New-Us3State
        Add-ScenarioVm -State $state -Name 'vm2'
        $state['SubscriptionTags']['tuxlet-maintenance'] = 'sometimes'
        $before = @{ 'vm-ok' = Get-VmSnapshot $state 'vm-ok'; vm2 = Get-VmSnapshot $state 'vm2' }

        $run = Invoke-ScenarioRun -State $state

        foreach ($name in 'vm-ok', 'vm2') {
            $null = Assert-Skipped $state $name 'disabled:settingInvalid'
            Assert-Untouched $state $name $before[$name]
        }
        $run.status | Should -Be 'completed'
        $run.statusReason | Should -Be 'subscription maintenance setting invalid'
        (Get-ScenarioRow -State $state -Table 'runs' -PartitionKey $script:runId -RowKey 'run').statusReason | Should -Be 'subscription maintenance setting invalid'
    }

    It 'precedence: a VM that is disabled and stopped reports disabled' {
        $state = New-Us3State
        Add-ScenarioVm -State $state -Name 'vm-both' -PowerState 'stopped' -Tags @{ 'tuxlet-maintenance' = 'disabled' }

        $null = Invoke-ScenarioRun -State $state

        $null = Assert-Skipped $state 'vm-both' 'disabled'
    }

    It 'precedence: an invalid setting outranks not running, and a VM disabled outranks a subscription typo' {
        $state = New-Us3State
        Add-ScenarioVm -State $state -Name 'vm-typo-off' -PowerState 'stopped' -Tags @{ 'tuxlet-maintenance' = '?' }

        $null = Invoke-ScenarioRun -State $state
        $null = Assert-Skipped $state 'vm-typo-off' 'disabled:settingInvalid'

        $state = New-Us3State
        $state['SubscriptionTags']['tuxlet-maintenance'] = 'nope'
        Add-ScenarioVm -State $state -Name 'vm-off' -Tags @{ 'tuxlet-maintenance' = 'disabled' }
        $null = Invoke-ScenarioRun -State $state
        $null = Assert-Skipped $state 'vm-off' 'disabled'
    }

    It 'FR-008: a run over every category changes nothing except through the allowed methods' {
        $state = New-Us3State
        Add-ScenarioVm -State $state -Name 'vm-stopped' -PowerState 'stopped'
        Add-ScenarioVm -State $state -Name 'vm-deallocated' -PowerState 'deallocated'
        Add-ScenarioVm -State $state -Name 'vm-disabled' -Tags @{ 'tuxlet-maintenance' = 'disabled' }
        Add-ScenarioVm -State $state -Name 'vm-typo' -Tags @{ 'tuxlet-maintenance' = 'off' }
        Add-ScenarioVm -State $state -Name 'vm-other' -Tags @{ 'tuxlet-deployment' = 'someone-else' }
        Add-ScenarioVm -State $state -Name 'vm-rhel' -ImageReference @{ Publisher = 'RedHat'; Offer = 'RHEL'; Sku = '9' }
        Add-ScenarioVm -State $state -Name 'vm-setup' -Tags @{ 'tuxlet-setup-state' = 'provisioning' }
        Add-ScenarioVm -State $state -Name 'vm-auto' -FakeOptions @{ PatchMode = 'AutomaticByPlatform' }
        Add-ScenarioVm -State $state -Name 'vm-stopping' -PowerState 'stopped' -FakeOptions @{ GraphPowerState = 'running' }
        Add-ScenarioVm -State $state -Name 'vm-gone' -FakeOptions @{ Deleted = $true }
        Add-ScenarioVm -State $state -Name 'vm-lost' -FakeOptions @{ AfterInstall = 'deallocated' }
        Add-ScenarioVm -State $state -Name 'vm-reboot' -PendingPatches @(@{ Name = 'libc6'; Classification = 'Security'; RequiresReboot = $true })
        Add-ScenarioVm -State $state -Name 'vm-session' -PendingPatches @(@{ Name = 'libc6'; Classification = 'Security'; RequiresReboot = $true }) -FakeOptions @{ SshSessions = 1 }
        $skippedNames = 'vm-stopped', 'vm-deallocated', 'vm-disabled', 'vm-typo', 'vm-other', 'vm-rhel', 'vm-setup', 'vm-auto', 'vm-stopping', 'vm-gone'
        $before = @{}
        foreach ($name in $skippedNames) { $before[$name] = Get-VmSnapshot $state $name }

        $run = Invoke-ScenarioRun -State $state

        $run.counts.considered | Should -Be 14
        $run.counts.skipped | Should -Be $skippedNames.Count
        foreach ($name in $skippedNames) { Assert-Untouched $state $name $before[$name] }
        Assert-OnlyAllowedMutation $state
        @(Get-ScenarioMutation -State $state -Method RestartVm).VmId | Should -Be @(Get-ScenarioVmId -Name 'vm-reboot')
        foreach ($vm in $state['Vms'].Values) {
            if ($vm['Name'] -in 'vm-stopped', 'vm-stopping') { $vm['PowerState'] | Should -Be 'stopped' }
            if ($vm['Name'] -eq 'vm-deallocated') { $vm['PowerState'] | Should -Be 'deallocated' }
        }
    }

    It 'FR-008: the adapter contract and the Azure adapter offer no way to start, stop, create or delete a VM' {
        $root = Join-Path $PSScriptRoot '..\..'
        $contract = InModuleScope Tuxlet.Maintenance { (Get-Command Assert-MaintenanceAdapter).ScriptBlock.ToString() }
        $required = [regex]::Match($contract, '\$required = @\(([^)]*)\)').Groups[1].Value
        $required | Should -Match "'RestartVm'"
        $required | Should -Not -Match "'(Start|Stop|Deallocate|Create|New|Delete|Remove|Resize|Redeploy)[A-Za-z]*'"
        $azure = Get-Content -Raw (Join-Path $root 'Tuxlet.Maintenance\Private\Adapters\New-AzureAdapter.ps1')
        $azure | Should -Not -Match '\b(Start|Stop|New|Remove|Update|Set)-AzVM\b|\bInvoke-AzVMReimage\b|\bSet-AzVMRunCommand\b'
        $readOnly = 'Now', 'Sleep', 'GetIdentity', 'GetSubscriptionTags', 'GetVms', 'HttpGet', 'GetPowerState', 'TableGet', 'TableQuery'
        $called = foreach ($command in Get-ChildItem (Join-Path $root 'Tuxlet.Maintenance') -Recurse -Filter '*.ps1') {
            [regex]::Matches((Get-Content -Raw $command.FullName), '\$Adapter\.(\w+)\(') | ForEach-Object { $_.Groups[1].Value }
        }
        @($called).Count | Should -BeGreaterThan 0
        @($called | Sort-Object -Unique | Where-Object { $_ -notin @($readOnly) + @($script:allowedMutations) }) | Should -BeNullOrEmpty
    }
}
