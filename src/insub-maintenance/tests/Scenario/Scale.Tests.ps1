BeforeAll {
    $root = Join-Path $PSScriptRoot '..\..'
    Import-Module (Join-Path $root 'Tuxlet.Maintenance\Tuxlet.Maintenance.psd1') -Force
    Import-Module (Join-Path $root 'tests\Fakes\FakeAdapter.psm1') -Force
    Import-Module (Join-Path $root 'tests\Fakes\ScenarioFixture.psm1') -Force

    $script:paths = @{
        Module  = (Resolve-Path (Join-Path $root 'Tuxlet.Maintenance\Tuxlet.Maintenance.psd1')).ProviderPath
        Fake    = (Resolve-Path (Join-Path $root 'tests\Fakes\FakeAdapter.psm1')).ProviderPath
        Fixture = (Resolve-Path (Join-Path $root 'tests\Fakes\ScenarioFixture.psm1')).ProviderPath
    }
    $script:windowStart = [DateTimeOffset]::new(2026, 11, 28, 2, 0, 0, [TimeSpan]::Zero)
    # Sample plan: Sat 02:00 UTC for 4 hours, perVmTimeoutMinutes 45.
    $script:cutoff = $script:windowStart.AddHours(4).AddMinutes(-45)
    $script:vmMethods = 'GetPowerState', 'AssessPatches', 'InstallPatches', 'RunSessionCheck', 'RestartVm'
    $script:names = @(1..50 | ForEach-Object { 'vm{0:d2}' -f $_ })

    function New-ScaleState {
        [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Test helper; builds in-memory objects only.')]
        param([int]$InstallMinutes = 40)
        $state = New-FakeState -Now $script:windowStart
        Publish-ScenarioPlan -State $state
        foreach ($name in $script:names) {
            Add-ScenarioVm -State $state -Name $name -FakeOptions @{ InstallMinutes = $InstallMinutes }
        }
        , $state
    }

    function Get-VmCall($State, [string]$Name) {
        $id = Get-ScenarioVmId -Name $Name
        @(Get-ScenarioCall -State $State -Method $script:vmMethods | Where-Object { $_.Target -eq $id })
    }

    function Assert-OneResultPerVm($Results) {
        $Results.Count | Should -Be $script:names.Count
        foreach ($name in $script:names) {
            $Results.ContainsKey($name) | Should -BeTrue -Because "$name needs exactly one result"
        }
    }
}

Describe 'SC-010: 50 VMs and the window cutoff' {
    It 'ThrottleLimit 1: no VM starts after windowEnd - perVmTimeout, and the rest are notReached / "window ended"' {
        $state = New-ScaleState

        $run = Invoke-ScenarioRun -State $state -ThrottleLimit 1

        $run.status | Should -Be 'completed'
        $run.counts.considered | Should -Be 50
        $run.counts.succeeded | Should -Be 5
        $run.counts.notReached | Should -Be 45
        $results = Get-ScenarioVmResult -State $state
        Assert-OneResultPerVm $results
        $installs = @(Get-ScenarioMutation -State $state -Method 'InstallPatches')
        $installs.Count | Should -Be 5
        foreach ($install in $installs) {
            [DateTimeOffset]$install.At | Should -BeLessOrEqual $script:cutoff
        }
        foreach ($name in $script:names[0..4]) {
            $results[$name].outcome | Should -Be 'succeeded'
        }
        foreach ($name in $script:names[5..49]) {
            $results[$name].outcome | Should -Be 'notReached'
            $results[$name].reason | Should -Be 'window ended'
            $results[$name].action | Should -Be 'none'
            [DateTimeOffset]::Parse($results[$name].recordedAt, [Globalization.CultureInfo]::InvariantCulture) | Should -BeGreaterThan $script:cutoff
            (Get-VmCall $state $name).Count | Should -Be 0 -Because 'a notReached VM is never touched'
        }
    }

    It 'the next window''s run picks up the notReached VMs' {
        $state = New-ScaleState
        $null = Invoke-ScenarioRun -State $state
        $state['Now'] = $script:windowStart.AddDays(7)

        $run = Invoke-ScenarioRun -State $state

        $run.runId | Should -Be (Get-ScenarioRunId -Stamp '20261205T0200Z')
        $run.counts.notReached | Should -Be 40
        $results = Get-ScenarioVmResult -State $state -RunId $run.runId
        Assert-OneResultPerVm $results
        foreach ($name in $script:names[0..4]) {
            $results[$name].outcome | Should -Be 'succeeded'
            $results[$name].updatesApplied | Should -Be 0
        }
        foreach ($name in $script:names[5..9]) {
            $results[$name].outcome | Should -Be 'succeeded'
            $results[$name].updatesApplied | Should -Be 2
        }
        foreach ($name in $script:names[10..49]) {
            $results[$name].outcome | Should -Be 'notReached'
        }
    }

    It 'ThrottleLimit 4: the parallel path keeps one result per VM and starts no VM after the cutoff' {
        $state = New-ScaleState

        $run = Invoke-ScenarioRun -State $state -ThrottleLimit 4

        $run.status | Should -Be 'completed'
        $results = Get-ScenarioVmResult -State $state
        Assert-OneResultPerVm $results
        @($results.Values.outcome | Where-Object { $_ -notin 'succeeded', 'notReached' }).Count | Should -Be 0
        @($results.Values | Where-Object { $_.outcome -eq 'succeeded' }).Count | Should -BeGreaterThan 0
        foreach ($name in $script:names) {
            @(Get-ScenarioMutation -State $state -Method 'InstallPatches' | Where-Object { $_.VmId -eq (Get-ScenarioVmId -Name $name) }).Count | Should -BeLessOrEqual 1
            if ($results[$name].outcome -eq 'notReached') {
                (Get-VmCall $state $name).Count | Should -Be 0
                [DateTimeOffset]::Parse($results[$name].recordedAt, [Globalization.CultureInfo]::InvariantCulture) | Should -BeGreaterThan $script:cutoff
            }
        }
        # The fake clock is shared, so another worker's install can move it between this worker's
        # cutoff check and its own install: at most (ThrottleLimit - 1) installs of 40 minutes.
        foreach ($install in @(Get-ScenarioMutation -State $state -Method 'InstallPatches')) {
            [DateTimeOffset]$install.At | Should -BeLessOrEqual $script:cutoff.AddMinutes(3 * 40)
        }
        $run.counts.succeeded + $run.counts.notReached | Should -Be 50
        $lock = Get-ScenarioRow -State $state -Table 'runs' -PartitionKey 'lock' -RowKey 'subscription'
        [DateTimeOffset]::Parse($lock.expiresAt, [Globalization.CultureInfo]::InvariantCulture) | Should -BeLessOrEqual ([DateTimeOffset]$state['Now'])
    }

    It 'ThrottleLimit 4: VMs really run concurrently, each runspace with its own adapter, and all 50 succeed' {
        $state = New-ScaleState -InstallMinutes 0
        # Two installs parked at once can only happen when two runspaces work in parallel.
        Add-FakeFault -State $state -Method InstallPatches -Target (Get-ScenarioVmId -Name 'vm01') -Mode Block -Count 1 -Gate 'first' -GateTimeoutSeconds 120
        Add-FakeFault -State $state -Method InstallPatches -Target (Get-ScenarioVmId -Name 'vm02') -Mode Block -Count 1 -Gate 'second' -GateTimeoutSeconds 120
        $paths = $script:paths
        $job = 1 | ForEach-Object -AsJob -Parallel {
            $p = $using:paths
            Import-Module $p.Module
            Import-Module $p.Fake
            Import-Module $p.Fixture
            Invoke-ScenarioRun -State $using:state -ThrottleLimit 4
        }
        try {
            $null = Wait-FakeGate -State $state -Name 'first' -TimeoutSeconds 120
            $null = Wait-FakeGate -State $state -Name 'second' -TimeoutSeconds 120
        }
        finally {
            Open-FakeGate -State $state -Name 'first'
            Open-FakeGate -State $state -Name 'second'
        }
        $run = Receive-Job -Job $job -Wait -AutoRemoveJob -ErrorAction Stop

        $run.status | Should -Be 'completed'
        $run.counts.succeeded | Should -Be 50
        $results = Get-ScenarioVmResult -State $state
        Assert-OneResultPerVm $results
        @(Get-ScenarioMutation -State $state -Method 'InstallPatches').Count | Should -Be 50
        @(Get-ScenarioMutation -State $state -Method 'InstallPatches' | ForEach-Object { $_.VmId } | Sort-Object -Unique).Count | Should -Be 50
    }
}
