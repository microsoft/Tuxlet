BeforeAll {
    $root = Join-Path $PSScriptRoot '..\..'
    Import-Module (Join-Path $root 'Tuxlet.Maintenance\Tuxlet.Maintenance.psd1') -Force
    Import-Module (Join-Path $root 'tests\Fakes\FakeAdapter.psm1') -Force
    Import-Module (Join-Path $root 'tests\Fakes\ScenarioFixture.psm1') -Force

    $script:rebootPatch = @(@{ Name = 'libc6'; Classification = 'Security'; RequiresReboot = $true })

    function New-Us4State {
        [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Test helper; builds in-memory objects only.')]
        param([int]$SshSessions = 0, [hashtable]$FakeOptions = @{})
        $state = New-FakeState
        Publish-ScenarioPlan -State $state
        $options = @{ SshSessions = $SshSessions }
        foreach ($key in $FakeOptions.Keys) { $options[$key] = $FakeOptions[$key] }
        Add-ScenarioVm -State $state -Name 'vm-reboot' -PendingPatches $script:rebootPatch -FakeOptions $options
        $state
    }

    function Get-Vm($State, [string]$Name = 'vm-reboot') {
        $State['Vms'][(Get-ScenarioVmId -Name $Name)]
    }

    function Get-RestartCount($State, [string]$Name = 'vm-reboot') {
        $id = Get-ScenarioVmId -Name $Name
        @(Get-ScenarioMutation -State $State -Method RestartVm | Where-Object { $_.VmId -eq $id }).Count
    }

    function Set-NextWindow {
        [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Test helper; changes the fake clock only.')]
        param($State, [string]$Date)
        $State['Now'] = [DateTimeOffset]::Parse("$($Date)T03:00:00Z", [Globalization.CultureInfo]::InvariantCulture)
    }

    function Get-Result($State, [string]$Stamp = '20261128T0200Z', [string]$Name = 'vm-reboot') {
        (Get-ScenarioVmResult -State $State -RunId (Get-ScenarioRunId -Stamp $Stamp))[$Name]
    }

    function Assert-Held($Result, [string]$SessionState) {
        $Result.outcome | Should -Be 'rebootHeld'
        $Result.stage | Should -Be 'sessionCheck'
        $Result.rebootStatus | Should -Be 'held'
        $Result.sessionState | Should -Be $SessionState
        $Result.reason | Should -Not -BeNullOrEmpty
    }
}

Describe 'US4: reboots wait for active sessions' {
    It 'scenario 1: an open SSH session holds the reboot and the VM is patched but not restarted' {
        $state = New-Us4State -SshSessions 1

        $run = Invoke-ScenarioRun -State $state

        $result = Get-Result $state
        Assert-Held $result 'open'
        $result.reason | Should -Be 'interactive session open'
        $result.action | Should -Be 'patch'
        $result.updatesApplied | Should -Be 1
        $result.verification | Should -Be 'assessment'
        Get-RestartCount $state | Should -Be 0
        @(Get-ScenarioMutation -State $state -Method RunSessionCheck).Count | Should -Be 1
        (Get-Vm $state)['BootCount'] | Should -Be 0
        (Get-Vm $state)['RebootPending'] | Should -BeTrue
        $run.counts.rebootHeld | Should -Be 1
    }

    It 'scenario 2: a held reboot completes once at the next window without reinstalling' {
        $state = New-Us4State -SshSessions 1
        $null = Invoke-ScenarioRun -State $state
        (Get-Vm $state)['SshSessions'] = 0
        Set-NextWindow $state '2026-12-05'
        $installsBefore = @(Get-ScenarioMutation -State $state -Method InstallPatches).Count

        $null = Invoke-ScenarioRun -State $state

        $result = Get-Result $state '20261205T0200Z'
        $result.outcome | Should -Be 'succeeded'
        $result.rebootStatus | Should -Be 'rebooted'
        $result.action | Should -Be 'rebootOnly'
        $result.updatesApplied | Should -Be 0
        $result.sessionState | Should -Be 'none'
        $result.verification | Should -Be 'assessment'
        Get-RestartCount $state | Should -Be 1
        @(Get-ScenarioMutation -State $state -Method InstallPatches).Count | Should -Be $installsBefore
        (Get-Vm $state)['BootCount'] | Should -Be 1
        (Get-Vm $state)['RebootPending'] | Should -BeFalse
    }

    It 'scenario 3: with no open session the VM is rebooted once and verified' {
        $state = New-Us4State -SshSessions 0

        $null = Invoke-ScenarioRun -State $state

        $result = Get-Result $state
        $result.outcome | Should -Be 'succeeded'
        $result.stage | Should -BeNullOrEmpty
        $result.rebootStatus | Should -Be 'rebooted'
        $result.action | Should -Be 'patchAndReboot'
        $result.updatesApplied | Should -Be 1
        $result.sessionState | Should -Be 'none'
        $result.verification | Should -Be 'assessment'
        Get-RestartCount $state | Should -Be 1
        (Get-Vm $state)['BootCount'] | Should -Be 1
        (Get-Vm $state)['PowerState'] | Should -Be 'running'
    }

    It 'scenario 4: a session that stays open holds the reboot at every window and never forces it' {
        $state = New-Us4State -SshSessions 1

        foreach ($window in @(@{ Date = $null; Stamp = '20261128T0200Z' }, @{ Date = '2026-12-05'; Stamp = '20261205T0200Z' }, @{ Date = '2026-12-12'; Stamp = '20261212T0200Z' })) {
            if ($window.Date) { Set-NextWindow $state $window.Date }
            $null = Invoke-ScenarioRun -State $state
            Assert-Held (Get-Result $state $window.Stamp) 'open'
        }

        (Get-Result $state '20261205T0200Z').action | Should -Be 'none'
        Get-RestartCount $state | Should -Be 0
        @(Get-ScenarioMutation -State $state -Method InstallPatches).Count | Should -Be 1
        @(Get-ScenarioMutation -State $state -Method RunSessionCheck).Count | Should -Be 3
        (Get-Vm $state)['BootCount'] | Should -Be 0
    }

    It 'scenario 5: a session check that <Case> holds the reboot with sessionState unknown' -TestCases @(
        @{ Case = 'throws'; Fault = 'Throw'; Options = @{} }
        @{ Case = 'times out'; Fault = 'Timeout'; Options = @{} }
        @{ Case = 'returns garbage'; Fault = $null; Options = @{ SessionCheckOutput = 'user1 pts/0' } }
        @{ Case = 'returns nothing'; Fault = $null; Options = @{ SessionCheckOutput = '' } }
        @{ Case = 'takes over 60 seconds'; Fault = $null; Options = @{ SessionCheckSeconds = 61 } }
    ) {
        param($Fault, $Options)
        $state = New-Us4State -FakeOptions $Options
        if ($Fault) { Add-FakeFault -State $state -Method RunSessionCheck -Mode $Fault }

        $null = Invoke-ScenarioRun -State $state

        $result = Get-Result $state
        Assert-Held $result 'unknown'
        $result.reason | Should -Be 'session state unknown'
        Get-RestartCount $state | Should -Be 0
        (Get-Vm $state)['BootCount'] | Should -Be 0
    }

    It 'FR-011: issues at most one RestartVm per VM per run, even when a run is ticked again' {
        $state = New-Us4State
        Add-ScenarioVm -State $state -Name 'vm-reboot-2' -PendingPatches $script:rebootPatch
        Add-ScenarioVm -State $state -Name 'vm-reboot-3' -PendingPatches $script:rebootPatch -FakeOptions @{ RestartSeconds = 90 }

        $null = Invoke-ScenarioRun -State $state
        $state['Now'] = ([DateTimeOffset]$state['Now']).AddHours(1)
        $null = Invoke-ScenarioRun -State $state

        $restarts = @(Get-ScenarioMutation -State $state -Method RestartVm)
        $restarts.Count | Should -Be 3
        @($restarts | Group-Object VmId | Where-Object Count -GT 1) | Should -BeNullOrEmpty
        foreach ($name in 'vm-reboot', 'vm-reboot-2', 'vm-reboot-3') {
            (Get-Result $state -Name $name).outcome | Should -Be 'succeeded'
        }
    }

    It 'polls every 30 seconds until a slow restart returns to running' {
        $state = New-Us4State -FakeOptions @{ RestartSeconds = 95 }

        $null = Invoke-ScenarioRun -State $state

        $result = Get-Result $state
        $result.outcome | Should -Be 'succeeded'
        $result.rebootStatus | Should -Be 'rebooted'
        $sleeps = @(Get-ScenarioCall -State $state -Method Sleep)
        $sleeps.Count | Should -Be 4
        @($sleeps.Target | Sort-Object -Unique) | Should -Be '30'
    }

    It 'a VM that is not running 10 minutes after the restart is failed at the reboot stage' {
        $state = New-Us4State -FakeOptions @{ RestartSeconds = -1 }
        $issued = [DateTimeOffset]$state['Now']

        $null = Invoke-ScenarioRun -State $state

        $result = Get-Result $state
        $result.outcome | Should -Be 'failed'
        $result.stage | Should -Be 'reboot'
        $result.reason | Should -Be 'observed state: starting'
        $result.rebootStatus | Should -Be 'failed'
        $result.verification | Should -Be 'powerState'
        Get-RestartCount $state | Should -Be 1
        $polled = @(Get-ScenarioCall -State $state -Method GetPowerState | Where-Object { $_.At -gt $issued })
        ([DateTimeOffset]$polled[-1].At - $issued).TotalMinutes | Should -BeGreaterOrEqual 10
        ([DateTimeOffset]$polled[-1].At - $issued).TotalMinutes | Should -BeLessThan 11
    }

    It 're-assessment failing after the reboot gives unverified with rebootStatus rebooted' {
        $state = New-Us4State
        # Pre-install and post-install assessments succeed; the post-reboot one fails.
        Add-FakeFault -State $state -Method AssessPatches -Mode Throw -Skip 2

        $null = Invoke-ScenarioRun -State $state

        $result = Get-Result $state
        $result.outcome | Should -Be 'unverified'
        $result.rebootStatus | Should -Be 'rebooted'
        $result.verification | Should -Be 'powerState'
        $result.action | Should -Be 'patchAndReboot'
        Get-RestartCount $state | Should -Be 1
    }

    It 'a restart error fails the VM at the reboot stage without a second restart' {
        $state = New-Us4State
        Add-FakeFault -State $state -Method RestartVm -Mode Throw

        $null = Invoke-ScenarioRun -State $state

        $result = Get-Result $state
        $result.outcome | Should -Be 'failed'
        $result.stage | Should -Be 'reboot'
        $result.rebootStatus | Should -Be 'unknown'
        @(Get-ScenarioCall -State $state -Method RestartVm).Count | Should -Be 1
    }

    It 'writes the rebootIssuedAt marker before RestartVm' {
        $state = New-Us4State

        $null = Invoke-ScenarioRun -State $state

        $log = @(Get-ScenarioMutation -State $state)
        $restartAt = [array]::FindIndex([object[]]$log, [Predicate[object]] { param($entry) $entry.Method -eq 'RestartVm' })
        $restartAt | Should -BeGreaterThan 0
        $marker = $log[$restartAt - 1]
        $marker.Method | Should -Be 'TableUpsert'
        $marker.Table | Should -Be 'runs'
        $marker.RowKey | Should -BeLike 'progress:*'
        $row = Get-ScenarioRow -State $state -Table 'runs' -PartitionKey $marker.PartitionKey -RowKey $marker.RowKey
        $row['RebootIssuedAt'] | Should -Not -BeNullOrEmpty
    }
}
