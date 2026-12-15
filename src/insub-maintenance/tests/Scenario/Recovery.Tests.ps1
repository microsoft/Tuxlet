BeforeAll {
    $root = Join-Path $PSScriptRoot '..\..'
    Import-Module (Join-Path $root 'Tuxlet.Maintenance\Tuxlet.Maintenance.psd1') -Force
    Import-Module (Join-Path $root 'tests\Fakes\FakeAdapter.psm1') -Force
    Import-Module (Join-Path $root 'tests\Fakes\ScenarioFixture.psm1') -Force

    # Parallel jobs import the same files by path, so they share the fake through the state map.
    $script:paths = @{
        Module  = (Resolve-Path (Join-Path $root 'Tuxlet.Maintenance\Tuxlet.Maintenance.psd1')).ProviderPath
        Fake    = (Resolve-Path (Join-Path $root 'tests\Fakes\FakeAdapter.psm1')).ProviderPath
        Fixture = (Resolve-Path (Join-Path $root 'tests\Fakes\ScenarioFixture.psm1')).ProviderPath
    }
    $script:runId = Get-ScenarioRunId
    $script:constants = Get-ScenarioConstant
    $script:vmMethods = 'GetVms', 'GetPowerState', 'AssessPatches', 'InstallPatches', 'RunSessionCheck', 'RestartVm'
    $script:vmNames = 'vm1', 'vm2', 'vm3', 'vm4'

    function New-RecoveryState {
        # vm2 needs a reboot after its install (no session open), so every run issues one restart.
        [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Test helper; builds in-memory objects only.')]
        param([string[]]$Names = $script:vmNames)
        $state = New-FakeState -Now ([DateTimeOffset]::new(2026, 11, 28, 3, 0, 0, [TimeSpan]::Zero))
        Publish-ScenarioPlan -State $state
        foreach ($name in $Names) {
            if ($name -eq 'vm2') {
                Add-ScenarioVm -State $state -Name $name -PendingPatches @(
                    @{ Name = 'linux-firmware'; Classification = 'Security'; RequiresReboot = $true }
                    @{ Name = 'curl'; Classification = 'Critical' }
                )
            }
            else {
                Add-ScenarioVm -State $state -Name $name
            }
        }
        , $state
    }

    function Move-Clock($State, [int]$Minutes) {
        $State['Now'] = ([DateTimeOffset]$State['Now']).AddMinutes($Minutes)
    }

    function Get-RowKey([string]$Name) {
        $bytes = [System.Text.Encoding]::UTF8.GetBytes((Get-ScenarioVmId -Name $Name).ToLowerInvariant())
        [Convert]::ToHexString([System.Security.Cryptography.SHA256]::HashData($bytes)).ToLowerInvariant()
    }

    # Counts only VM operations that reached the VM (a Throw or Timeout fault fails before applying).
    function Get-AppliedCount($State, [string]$Method, [string]$Name) {
        $id = Get-ScenarioVmId -Name $Name
        @(Get-ScenarioMutation -State $State -Method $Method | Where-Object { $_.VmId -eq $id -and $_.Fault -notin 'Throw', 'Timeout' }).Count
    }

    # The C1 / SC-006 safety invariants for one run ID.
    function Assert-RunInvariant($State, [string[]]$Names = $script:vmNames) {
        $run = Get-ScenarioRow -State $State -Table 'runs' -PartitionKey $script:runId -RowKey 'run'
        $run.status | Should -Be 'completed'
        $rows = @(Get-ScenarioRow -State $State -Table 'vmresults' -PartitionKey $script:runId)
        $rows.Count | Should -Be $Names.Count
        @($rows.vmId | Sort-Object -Unique).Count | Should -Be $Names.Count
        foreach ($name in $Names) {
            Get-AppliedCount $State 'InstallPatches' $name | Should -BeLessOrEqual 1 -Because "$name must not be patched twice"
            Get-AppliedCount $State 'RestartVm' $name | Should -BeLessOrEqual 1 -Because "$name must not be restarted twice in one run"
        }
    }

    function Start-ParallelTick {
        [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Test helper; starts in-memory jobs only.')]
        param($State, [string[]]$Labels)
        $paths = $script:paths
        $Labels | ForEach-Object -ThrottleLimit $Labels.Count -AsJob -Parallel {
            $p = $using:paths
            Import-Module $p.Module
            Import-Module $p.Fake
            Import-Module $p.Fixture
            $result = Invoke-ScenarioRun -State $using:State -Label $_
            @{ Label = $_; Result = $result }
        }
    }

    function Set-LiveLock {
        [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Test helper; writes to the in-memory fake only.')]
        param($State, [string]$RunId)
        $adapter = New-FakeAdapter -State $State -Label 'setup'
        $now = [DateTimeOffset]$State['Now']
        $null = $adapter.TableInsert('runs', @{
                PartitionKey = 'lock'
                RowKey       = 'subscription'
                runId        = $RunId
                holderId     = 'earlier-job'
                acquiredAt   = $now.AddHours(-1).ToString('o')
                heartbeatAt  = $now.ToString('o')
                expiresAt    = $now.AddMinutes(30).ToString('o')
            })
    }
}

Describe 'Durability: overlapping, restarted and concurrent runs' {
    It 'C1: a second job ticking the same run ID mid-run gets ActiveElsewhere, writes nothing and touches no VM (20 iterations)' {
        $summary = [System.Collections.Generic.List[string]]::new()
        for ($iteration = 1; $iteration -le 20; $iteration++) {
            $state = New-RecoveryState
            Add-FakeFault -State $state -Method InstallPatches -Mode Block -Count 1 -Gate 'mid-run' -GateTimeoutSeconds 120
            $job = Start-ParallelTick -State $state -Labels 'A', 'B'
            try {
                $winner = Wait-FakeGate -State $state -Name 'mid-run' -TimeoutSeconds 120
                $loser = if ($winner -eq 'A') { 'B' } else { 'A' }

                # The winner is parked inside its first install while holding the lease, so the
                # first child job to finish is the loser.
                $finished = Wait-Job -Job $job.ChildJobs -Any -Timeout 120
                $finished | Should -Not -BeNullOrEmpty -Because 'the loser must return while the winner holds the lease'
                $loserOutput = Receive-Job -Job $finished
                $loserOutput.Label | Should -Be $loser
                $loserOutput.Result | Should -BeNullOrEmpty

                # ActiveElsewhere: at most the lost lock insert (Conflict), and no VM call at all.
                $loserMutations = @(Get-ScenarioMutation -State $state | Where-Object { $_.Label -eq $loser })
                foreach ($mutation in $loserMutations) {
                    "$($mutation.Method) $($mutation.Table)/$($mutation.PartitionKey)/$($mutation.RowKey)" | Should -Be 'TableInsert runs/lock/subscription'
                }
                @(Get-ScenarioCall -State $state -Method $script:vmMethods | Where-Object { $_.Label -eq $loser }).Count | Should -Be 0
            }
            finally {
                Open-FakeGate -State $state -Name 'mid-run'
                $null = Wait-Job -Job $job -Timeout 120
            }
            $outputs = @(Receive-Job -Job $job -Wait -AutoRemoveJob -ErrorAction Stop)
            ($outputs | Where-Object { $_.Label -eq $winner }).Result.status | Should -Be 'completed'

            Assert-RunInvariant $state
            foreach ($name in $script:vmNames) {
                Get-AppliedCount $state 'InstallPatches' $name | Should -Be 1
            }
            Get-AppliedCount $state 'RestartVm' 'vm2' | Should -Be 1
            $summary.Add("$iteration`:$winner")
        }
        Write-Information "C1 gated: 20/20 iterations held the invariants; winners $($summary -join ' ')" -InformationAction Continue
    }

    It 'C1: two jobs racing the same tick never patch or restart a VM twice (20 iterations, free race)' {
        $distribution = @{}
        for ($iteration = 1; $iteration -le 20; $iteration++) {
            $state = New-RecoveryState
            $outputs = @(Start-ParallelTick -State $state -Labels 'A', 'B' | Receive-Job -Wait -AutoRemoveJob -ErrorAction Stop)

            $outputs.Count | Should -Be 2
            Assert-RunInvariant $state
            foreach ($name in $script:vmNames) {
                Get-AppliedCount $state 'InstallPatches' $name | Should -Be 1
            }
            Get-AppliedCount $state 'RestartVm' 'vm2' | Should -Be 1
            $workers = @(Get-ScenarioCall -State $state -Method 'InstallPatches' | ForEach-Object { $_.Label } | Sort-Object -Unique)
            $workers.Count | Should -Be 1 -Because 'only the job holding the lease patches'
            $shape = (@($outputs | Sort-Object { $_.Label } | ForEach-Object { if ($null -eq $_.Result) { 'null' } else { $_.Result.status } }) -join '/')
            $distribution[$shape] = 1 + [int]$distribution[$shape]
        }
        Write-Information "C1 free race (A/B results): $(($distribution.GetEnumerator() | Sort-Object Name | ForEach-Object { "$($_.Name)=$($_.Value)" }) -join ', ')" -InformationAction Continue
    }

    It 'lease expiry: B takes over after A stops renewing; A then loses its lock and starts no VM' {
        $state = New-RecoveryState
        # A's 7th read of the lock row is its renewal after VM 3 (1 in Enter-RunLock, then 2 per VM).
        Add-FakeFault -State $state -Method TableGet -Target 'runs/lock/subscription' -Label 'A' -Skip 6 -Count 1 -Mode Block -Gate 'a-stalls' -GateTimeoutSeconds 120
        $jobA = Start-ParallelTick -State $state -Labels 'A'
        try {
            Wait-FakeGate -State $state -Name 'a-stalls' -TimeoutSeconds 120 | Should -Be 'A'
            @(Get-ScenarioCall -State $state -Method 'InstallPatches' | Where-Object { $_.Label -eq 'A' }).Count | Should -Be 3
            Move-Clock $state 61

            $runB = Invoke-ScenarioRun -State $state -Label 'B'
        }
        finally {
            Open-FakeGate -State $state -Name 'a-stalls'
        }
        $outputA = Receive-Job -Job $jobA -Wait -ErrorAction Stop -WarningVariable warningsA -WarningAction SilentlyContinue
        Remove-Job -Job $jobA

        $runB.status | Should -Be 'completed'
        $lockWritesB = @(Get-ScenarioMutation -State $state | Where-Object { $_.Label -eq 'B' -and $_.Table -eq 'runs' -and $_.PartitionKey -eq 'lock' })
        $lockWritesB[0].Method | Should -Be 'TableReplace' -Because 'B takes over the expired lease rather than inserting a new lock'
        $outputA.Result | Should -BeNullOrEmpty
        @($warningsA | ForEach-Object { [string]$_ }) -join "`n" | Should -Match 'lost its lock'
        $installsA = @(Get-ScenarioCall -State $state -Method 'InstallPatches' | Where-Object { $_.Label -eq 'A' })
        $installsB = @(Get-ScenarioCall -State $state -Method 'InstallPatches' | Where-Object { $_.Label -eq 'B' })
        $installsA.Count | Should -Be 3
        $installsB.Count | Should -Be 1
        $installsB[0].Target | Should -Be (Get-ScenarioVmId -Name 'vm4')
        # Nothing A did after the gate opened touched a VM or wrote a record.
        $releaseIndex = [array]::FindLastIndex([object[]]@($state['Calls'].ToArray()), [Predicate[object]] { param($c) $c.Label -eq 'B' })
        $afterRelease = @(@($state['Calls'].ToArray()) | Select-Object -Skip ($releaseIndex + 1) | Where-Object { $_.Label -eq 'A' })
        @($afterRelease | Where-Object { $_.Method -ne 'TableGet' }).Count | Should -Be 0
        Assert-RunInvariant $state
    }

    It 'a completed run ticked again in the same window is a no-op' {
        $state = New-RecoveryState
        $first = Invoke-ScenarioRun -State $state
        $before = Get-ScenarioRow -State $state -Table 'runs' -PartitionKey $script:runId -RowKey 'run'
        $mutations = @(Get-ScenarioMutation -State $state).Count
        Move-Clock $state 60

        $second = Invoke-ScenarioRun -State $state

        $second.status | Should -Be 'completed'
        $second.runId | Should -Be $first.runId
        @(Get-ScenarioMutation -State $state).Count | Should -Be $mutations
        (Get-ScenarioRow -State $state -Table 'runs' -PartitionKey $script:runId -RowKey 'run').ETag | Should -Be $before.ETag
    }

    It 'a tag moved mid-window: the resumed run keeps the revision recorded in the run row' {
        $state = New-RecoveryState
        Add-FakeFault -State $state -Method TableInsert -Target "vmresults/$($script:runId)/$(Get-RowKey 'vm2')" -Mode Throw -Count 1
        { Invoke-ScenarioRun -State $state -Label 'A' } | Should -Throw
        $newSha = '2' * 40
        Publish-ScenarioPlan -State $state -Sha $newSha -PlanBytes (New-ScenarioPlanContent -Override @{ planId = 'linux-patching-moved' })
        Move-Clock $state 61

        $run = Invoke-ScenarioRun -State $state -Label 'B'

        $run.status | Should -Be 'completed'
        $run.planRevision | Should -Be $script:constants.Commit
        $rows = @(Get-ScenarioRow -State $state -Table 'vmresults' -PartitionKey $script:runId)
        $rows.Count | Should -Be 4
        $rows.planRevision | Sort-Object -Unique | Should -Be $script:constants.Commit
        $fetchedB = @(Get-ScenarioCall -State $state -Method 'HttpGet' | Where-Object { $_.Label -eq 'B' } | ForEach-Object { $_.Target })
        $fetchedB | Where-Object { $_ -like "*/$($script:constants.Commit)/*" } | Should -Not -BeNullOrEmpty -Because 'the recorded revision is re-verified (research R9)'
        Assert-RunInvariant $state
    }

    It 'service restart mid-run: final VMs are skipped and the VM with an install marker is re-assessed, not re-patched' {
        $state = New-RecoveryState
        # The second marker write for vm3 is 'assess', after its install: crash with the 'install' marker.
        Add-FakeFault -State $state -Method TableUpsert -Target "runs/$($script:runId)/progress:$(Get-RowKey 'vm3')" -Skip 1 -Count 1 -Mode Throw
        { Invoke-ScenarioRun -State $state -Label 'A' } | Should -Throw
        $marker = Get-ScenarioRow -State $state -Table 'runs' -PartitionKey $script:runId -RowKey "progress:$(Get-RowKey 'vm3')"
        $marker.Stage | Should -Be 'install'
        Move-Clock $state 61

        $run = Invoke-ScenarioRun -State $state -Label 'B'

        $run.status | Should -Be 'completed'
        $run.counts.considered | Should -Be 4
        $results = Get-ScenarioVmResult -State $state
        $results.vm3.outcome | Should -Be 'succeeded'
        $results.vm3.action | Should -Be 'patch'
        $results.vm3.updatesApplied | Should -Be 2
        foreach ($name in $script:vmNames) {
            Get-AppliedCount $state 'InstallPatches' $name | Should -Be 1
        }
        $callsB = @(Get-ScenarioCall -State $state | Where-Object { $_.Label -eq 'B' })
        @($callsB | Where-Object { $_.Method -eq 'AssessPatches' -and $_.Target -eq (Get-ScenarioVmId -Name 'vm3') }).Count | Should -BeGreaterThan 0
        foreach ($name in 'vm1', 'vm2') {
            @($callsB | Where-Object { $_.Target -eq (Get-ScenarioVmId -Name $name) }).Count | Should -Be 0 -Because "$name already has a final row"
        }
        @(Get-ScenarioMutation -State $state -Method 'TableInsert' | Where-Object { $_.Table -eq 'vmresults' -and $_.Fault -ne 'Throw' }).Count | Should -Be 4
        Assert-RunInvariant $state
    }

    It 'a crash after RebootIssuedAt: the resumed run never restarts again and verifies the VM' {
        $state = New-RecoveryState
        Add-FakeFault -State $state -Method TableInsert -Target "vmresults/$($script:runId)/$(Get-RowKey 'vm2')" -Mode Throw -Count 1
        { Invoke-ScenarioRun -State $state -Label 'A' } | Should -Throw
        $marker = Get-ScenarioRow -State $state -Table 'runs' -PartitionKey $script:runId -RowKey "progress:$(Get-RowKey 'vm2')"
        $marker.RebootIssuedAt | Should -Not -BeNullOrEmpty
        Get-AppliedCount $state 'RestartVm' 'vm2' | Should -Be 1
        Move-Clock $state 61

        $null = Invoke-ScenarioRun -State $state -Label 'B'

        Get-AppliedCount $state 'RestartVm' 'vm2' | Should -Be 1
        $results = Get-ScenarioVmResult -State $state
        $results.vm2.outcome | Should -Be 'succeeded'
        $results.vm2.rebootStatus | Should -Be 'rebooted'
        $results.vm2.verification | Should -Be 'assessment'
        $results.vm2.action | Should -Be 'patchAndReboot'
        $results.vm2.updatesApplied | Should -Be 2
        @(Get-ScenarioCall -State $state -Method 'GetPowerState', 'AssessPatches' | Where-Object { $_.Label -eq 'B' -and $_.Target -eq (Get-ScenarioVmId -Name 'vm2') }).Count | Should -BeGreaterThan 0
        Assert-RunInvariant $state
    }

    It 'SC-006: across 20 randomized crash points there are no duplicate rows and at most one restart per VM' {
        # The table writes of a clean run are the crash points; each iteration fails one of them
        # (before or after it applies) and then ticks again once the lease has expired.
        $reference = New-RecoveryState
        $null = Invoke-ScenarioRun -State $reference
        $writes = @(Get-ScenarioMutation -State $reference -Method 'TableInsert', 'TableReplace', 'TableUpsert')
        $seen = @{}
        $friendly = @{}
        foreach ($name in $script:vmNames) { $friendly[(Get-RowKey $name)] = $name }
        $points = foreach ($write in $writes) {
            $target = "$($write.Table)/$($write.PartitionKey)/$($write.RowKey)"
            $key = "$($write.Method) $target"
            $seen[$key] = 1 + [int]$seen[$key]
            $rowName = if ($write.RowKey -like 'progress:*') { 'progress:' + $friendly[$write.RowKey.Substring(9)] } elseif ($friendly.ContainsKey($write.RowKey)) { $friendly[$write.RowKey] } else { $write.RowKey }
            $partition = if ($write.PartitionKey -in 'lock', 'health') { $write.PartitionKey } else { 'run' }
            @{ Method = $write.Method; Target = $target; Skip = $seen[$key] - 1; Name = "$($write.Table)/$partition/$rowName" }
        }

        $report = [System.Collections.Generic.List[string]]::new()
        for ($seed = 1; $seed -le 20; $seed++) {
            $random = [System.Random]::new($seed)
            $point = $points[$random.Next($points.Count)]
            $mode = ('Throw', 'ApplyThenThrow')[$random.Next(2)]
            $state = New-RecoveryState
            Add-FakeFault -State $state -Method $point.Method -Target $point.Target -Skip $point.Skip -Count 1 -Mode $mode

            $crashed = $false
            try {
                $null = Invoke-ScenarioRun -State $state -Label 'first'
            }
            catch {
                $crashed = $true
            }
            Move-Clock $state 61
            $null = Invoke-ScenarioRun -State $state -Label 'second'

            Assert-RunInvariant $state
            $report.Add("$seed`:$mode $($point.Method) $($point.Name)#$($point.Skip)$(if ($crashed) { '' } else { ' (no crash)' })")
        }
        Write-Information "SC-006 crash points: $($report -join '; ')" -InformationAction Continue
    }

    It 'FR-021: after 3 skipped weeks there is exactly one run plus one missed record, never a replay' {
        $state = New-RecoveryState -Names 'vm1'
        $null = Invoke-ScenarioRun -State $state
        $week1 = [DateTimeOffset]$state['Now']
        $state['Now'] = $week1.AddDays(28)
        $insertsBefore = @(Get-ScenarioMutation -State $state -Method 'TableInsert').Count

        $run = Invoke-ScenarioRun -State $state
        Move-Clock $state 30
        $null = Invoke-ScenarioRun -State $state

        $run.status | Should -Be 'completed'
        $run.runId | Should -Be (Get-ScenarioRunId -Stamp '20261226T0200Z')
        $inserts = @(Get-ScenarioMutation -State $state -Method 'TableInsert' | Select-Object -Skip $insertsBefore | Where-Object { $_.Table -eq 'runs' -and $_.PartitionKey -ne 'lock' })
        @($inserts | Where-Object { $_.RowKey -eq 'run' }).PartitionKey | Should -Be $run.runId
        @($inserts | Where-Object { $_.RowKey -eq 'missed' }).Count | Should -Be 1
        foreach ($stamp in '20261205T0200Z', '20261212T0200Z', '20261219T0200Z') {
            Get-ScenarioRow -State $state -Table 'runs' -PartitionKey (Get-ScenarioRunId -Stamp $stamp) -RowKey 'run' | Should -BeNullOrEmpty
            @(Get-ScenarioRow -State $state -Table 'vmresults' -PartitionKey (Get-ScenarioRunId -Stamp $stamp)).Count | Should -Be 0
        }
    }

    It 'Edge "Overlapping runs": a live lock for another run ID gives one skipped record and no VM work' {
        $state = New-RecoveryState
        Set-LiveLock -State $state -RunId (Get-ScenarioRunId -Stamp '20261121T0200Z')

        $skipped = Invoke-ScenarioRun -State $state -Label 'A'
        Move-Clock $state 10
        $again = Invoke-ScenarioRun -State $state -Label 'B'

        $skipped.status | Should -Be 'skipped'
        $skipped.statusReason | Should -Be 'previous run active'
        $row = Get-ScenarioRow -State $state -Table 'runs' -PartitionKey $script:runId -RowKey 'skipped'
        $row.status | Should -Be 'skipped'
        $row.statusReason | Should -Be 'previous run active'
        $again.status | Should -Be 'skipped'
        Get-ScenarioRow -State $state -Table 'runs' -PartitionKey $script:runId -RowKey 'run' | Should -BeNullOrEmpty
        @(Get-ScenarioCall -State $state -Method $script:vmMethods).Count | Should -Be 0
        @(Get-ScenarioMutation -State $state -Method 'TableUpsert' | Where-Object { $_.PartitionKey -eq 'health' }).Count | Should -Be 1 -Because 'the second tick finds the record already written'
        (Get-ScenarioRow -State $state -Table 'runs' -PartitionKey 'lock' -RowKey 'subscription').holderId | Should -Be 'earlier-job'
    }
}
