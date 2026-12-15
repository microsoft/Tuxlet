BeforeAll {
    $root = Join-Path $PSScriptRoot '..\..'
    Import-Module (Join-Path $root 'Tuxlet.Maintenance\Tuxlet.Maintenance.psd1') -Force
    Import-Module (Join-Path $root 'tests\Fakes\FakeAdapter.psm1') -Force
    Import-Module (Join-Path $root 'tests\Fakes\ScenarioFixture.psm1') -Force

    $script:healthSchema = Join-Path $root 'Tuxlet.Maintenance\Schemas\health.schema.json'
    $script:constants = Get-ScenarioConstant
    $script:week1 = [DateTimeOffset]::new(2026, 11, 28, 3, 0, 0, [TimeSpan]::Zero)

    function New-Us5State {
        [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Test helper; builds in-memory objects only.')]
        param([DateTimeOffset]$Now = $script:week1)
        $state = New-FakeState -Now $Now
        Publish-ScenarioPlan -State $state
        Add-ScenarioVm -State $state -Name 'vm1'
        Add-ScenarioVm -State $state -Name 'vm2' -Tags @{ 'tuxlet-setup-state' = 'provisioning' }
        $state
    }

    function Get-HealthRow($State) {
        Get-ScenarioRow -State $State -Table 'runs' -PartitionKey 'health' -RowKey 'subscription'
    }

    function Get-Health($State) {
        Get-MaintenanceHealth -AdapterFactory (New-ScenarioFactory -State $State)
    }

    function Assert-HealthSchema($Row) {
        $record = @{}
        foreach ($key in $Row.Keys) {
            if ($key -notin 'PartitionKey', 'RowKey', 'Timestamp', 'ETag') { $record[$key] = $Row[$key] }
        }
        Test-Json -Json ($record | ConvertTo-Json -Depth 5) -SchemaFile $script:healthSchema | Should -BeTrue
    }
}

Describe 'US5: run health and reports' {
    It 'scenario 1: the report shows start and end, revision, trust result and per-VM outcomes with reasons' {
        $state = New-Us5State
        $run = Invoke-ScenarioRun -State $state

        $report = Get-MaintenanceRunReport -AdapterFactory (New-ScenarioFactory -State $state)

        $report.RunId | Should -Be (Get-ScenarioRunId)
        $report.Run.status | Should -Be 'completed'
        $report.Run.startedAt | Should -Be $run.startedAt
        $report.Run.endedAt | Should -Be $run.endedAt
        $report.Run.planRevision | Should -Be $constants.Commit
        $report.Run.trustResult | Should -Be 'trusted'
        @($report.Records.Keys) | Should -Not -Contain 'progress'
        $byVm = @{}
        foreach ($result in $report.VmResults) { $byVm[($result.vmId -split '/')[-1]] = $result }
        $byVm.Keys.Count | Should -Be 2
        $byVm['vm1'].outcome | Should -Be 'succeeded'
        $byVm['vm1'].reason | Should -Not -BeNullOrEmpty
        $byVm['vm2'].outcome | Should -Be 'skipped'
        $byVm['vm2'].reason | Should -Be 'ineligible:setupIncomplete'
    }

    It 'reports a named run and returns nothing before any run' {
        $state = New-Us5State
        Get-MaintenanceRunReport -AdapterFactory (New-ScenarioFactory -State $state) | Should -BeNullOrEmpty
        $health = Get-Health $state
        $health.NeverRun | Should -BeTrue
        $health.Missed | Should -BeFalse

        $null = Invoke-ScenarioRun -State $state
        $report = Get-MaintenanceRunReport -AdapterFactory (New-ScenarioFactory -State $state) -RunId (Get-ScenarioRunId)

        $report.Run.runId | Should -Be (Get-ScenarioRunId)
    }

    It 'scenario 2 and SC-007: Missed is true exactly when now > nextDueBy, without running the service' {
        $state = New-Us5State
        $run = Invoke-ScenarioRun -State $state
        $health = Get-Health $state
        $health.NeverRun | Should -BeFalse
        $health.lastSuccessfulRunEndedAt | Should -Be $run.endedAt
        $dueBy = [DateTimeOffset]::Parse($health.nextDueBy, [Globalization.CultureInfo]::InvariantCulture)
        $dueBy | Should -Be ([DateTimeOffset]::Parse($run.endedAt, [Globalization.CultureInfo]::InvariantCulture).AddDays(7))
        $mutations = $state['MutationLog'].Count
        $vmReads = @(Get-ScenarioCall -State $state -Method 'GetVms').Count

        $state['Now'] = $dueBy
        (Get-Health $state).Missed | Should -BeFalse
        $state['Now'] = $dueBy.AddSeconds(1)
        (Get-Health $state).Missed | Should -BeTrue

        $state['MutationLog'].Count | Should -Be $mutations
        @(Get-ScenarioCall -State $state -Method 'GetVms').Count | Should -Be $vmReads
    }

    It 'SC-007: the run end and the health update are written in the tick of the last VM result, within 15 minutes' {
        $state = New-Us5State
        $run = Invoke-ScenarioRun -State $state

        $lastResult = @(Get-ScenarioVmResult -State $state).Values | ForEach-Object { [DateTimeOffset]::Parse($_.recordedAt, [Globalization.CultureInfo]::InvariantCulture) } |
            Sort-Object | Select-Object -Last 1
        $runRow = Get-ScenarioRow -State $state -Table 'runs' -PartitionKey $run.runId -RowKey 'run'
        $health = Get-HealthRow $state
        foreach ($time in $runRow.endedAt, $health.updatedAt) {
            $gap = [DateTimeOffset]::Parse($time, [Globalization.CultureInfo]::InvariantCulture) - $lastResult
            $gap | Should -BeGreaterOrEqual ([TimeSpan]::Zero)
            $gap | Should -BeLessOrEqual ([TimeSpan]::FromMinutes(15))
        }
        $health.lastRunId | Should -Be $run.runId
        $health.lastRunStatus | Should -Be 'completed'
        Assert-HealthSchema $health
    }

    It 'updates health after a rejected run, keeping the last success and nextDueBy' {
        $state = New-Us5State
        $null = Invoke-ScenarioRun -State $state
        $before = Get-HealthRow $state
        $state['Now'] = $week1.AddDays(7)
        Publish-ScenarioPlan -State $state -IndexDigest ('0' * 64)

        $record = Invoke-ScenarioRun -State $state

        $record.status | Should -Be 'rejected'
        $health = Get-HealthRow $state
        $health.lastRunId | Should -Be $record.runId
        $health.lastRunStatus | Should -Be 'rejected'
        $health.planTrustStatus | Should -Be 'untrusted'
        $health.lastSuccessfulRunEndedAt | Should -Be $before.lastSuccessfulRunEndedAt
        $health.nextDueBy | Should -Be $before.nextDueBy
        [DateTimeOffset]::Parse($health.updatedAt, [Globalization.CultureInfo]::InvariantCulture) | Should -Be ([DateTimeOffset]$state['Now'])
        Assert-HealthSchema $health
    }

    It 'updates health after an unavailable run' {
        $state = New-Us5State
        Set-FakeHttpRoute -State $state -Url (Get-ScenarioRawUrl -Sha $constants.Commit -Path $constants.PlanPath) -Status 503

        $record = Invoke-ScenarioRun -State $state

        $record.status | Should -Be 'unavailable'
        $health = Get-HealthRow $state
        $health.lastRunStatus | Should -Be 'unavailable'
        $health.planTrustStatus | Should -Be 'unavailable'
        $health.lastSuccessfulRunEndedAt | Should -BeNullOrEmpty
        $health.nextDueBy | Should -BeNullOrEmpty
        Assert-HealthSchema $health
        (Get-Health $state).NeverRun | Should -BeTrue
    }

    It 'updates health for a skipped run record' {
        $state = New-Us5State
        $run = Invoke-ScenarioRun -State $state
        $adapter = New-FakeAdapter -State $state
        $skipped = @{} + $run
        $skipped['status'] = 'skipped'
        $skipped['statusReason'] = 'previous run still active'
        $skipped['runId'] = Get-ScenarioRunId -Stamp '20261205T0200Z'
        $before = Get-HealthRow $state

        InModuleScope Tuxlet.Maintenance -Parameters @{ A = $adapter; R = $skipped } { param($A, $R) $null = Update-HealthRow -Adapter $A -RunRecord $R -Plan $null }

        $health = Get-HealthRow $state
        $health.lastRunStatus | Should -Be 'skipped'
        $health.lastRunId | Should -Be $skipped.runId
        $health.lastSuccessfulRunEndedAt | Should -Be $before.lastSuccessfulRunEndedAt
        $health.nextDueBy | Should -Be $before.nextDueBy
        Assert-HealthSchema $health
    }

    It 'writes exactly one missed record at the start of a run after a gap, and none on a second tick' {
        $state = New-Us5State
        $null = Invoke-ScenarioRun -State $state
        $dueBy = [DateTimeOffset]::Parse((Get-HealthRow $state).nextDueBy, [Globalization.CultureInfo]::InvariantCulture)
        $state['Now'] = $week1.AddDays(14)

        $run = Invoke-ScenarioRun -State $state
        $state['Now'] = ([DateTimeOffset]$state['Now']).AddMinutes(15)
        $null = Invoke-ScenarioRun -State $state

        $run.status | Should -Be 'completed'
        $missedWrites = @(Get-ScenarioMutation -State $state -Method 'TableInsert' | Where-Object { $_.RowKey -eq 'missed' })
        $missedWrites.Count | Should -Be 1
        $missedRunId = "$($constants.SubscriptionId):$($dueBy.ToString('yyyyMMddTHHmm'))Z"
        $missedWrites[0].PartitionKey | Should -Be $missedRunId
        $missed = Get-ScenarioRow -State $state -Table 'runs' -PartitionKey $missedRunId -RowKey 'missed'
        $missed.status | Should -Be 'missed'
        $missed.statusReason | Should -Match '^no completed run by '
        @(Get-ScenarioRow -State $state -Table 'vmresults' -PartitionKey $missedRunId).Count | Should -Be 0
        (Get-Health $state).Missed | Should -BeFalse
    }

    It 'writes no missed record when the next run starts before nextDueBy' {
        $state = New-Us5State
        $null = Invoke-ScenarioRun -State $state
        $state['Now'] = $week1.AddDays(7)

        $null = Invoke-ScenarioRun -State $state

        @(Get-ScenarioMutation -State $state -Method 'TableInsert' | Where-Object { $_.RowKey -eq 'missed' }).Count | Should -Be 0
    }

    # Scenario 3 (access denial) is enforced by RBAC, not by module code, so it is not
    # unit-testable here. T050 (role assignments) and quickstart live scenario 6 cover it.
}
