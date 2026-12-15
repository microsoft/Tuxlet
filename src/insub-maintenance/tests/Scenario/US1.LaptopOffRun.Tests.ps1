BeforeAll {
    $root = Join-Path $PSScriptRoot '..\..'
    Import-Module (Join-Path $root 'Tuxlet.Maintenance\Tuxlet.Maintenance.psd1') -Force
    Import-Module (Join-Path $root 'tests\Fakes\FakeAdapter.psm1') -Force
    Import-Module (Join-Path $root 'tests\Fakes\ScenarioFixture.psm1') -Force

    $script:vmResultSchema = Join-Path $root 'Tuxlet.Maintenance\Schemas\vm-result.schema.json'
    $script:runId = Get-ScenarioRunId
    $script:constants = Get-ScenarioConstant
    $script:vmMethods = 'InstallPatches', 'RestartVm', 'RunSessionCheck'

    function New-Us1State {
        [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Test helper; builds in-memory objects only.')]
        param([int]$VmCount = 3, [byte[]]$PlanBytes = (New-ScenarioPlanContent), [DateTimeOffset]$Now = [DateTimeOffset]::new(2026, 11, 28, 3, 0, 0, [TimeSpan]::Zero))
        $state = New-FakeState -Now $Now
        Publish-ScenarioPlan -State $state -PlanBytes $PlanBytes
        for ($i = 1; $i -le $VmCount; $i++) { Add-ScenarioVm -State $state -Name "vm$i" }
        $state
    }

    function Test-LockReleased($State) {
        $lock = Get-ScenarioRow -State $State -Table 'runs' -PartitionKey 'lock' -RowKey 'subscription'
        $null -eq $lock -or [DateTimeOffset]::Parse($lock.expiresAt) -le [DateTimeOffset]$State['Now']
    }

    function Get-PendingName($State, [string]$Name) {
        @($State['Vms'][(Get-ScenarioVmId -Name $Name)]['PendingPatches'].Keys | Sort-Object)
    }
}

Describe 'US1: scheduled patching with the laptop off' {
    It 'scenario 1: patches and verifies every eligible VM' {
        $state = New-Us1State

        $run = Invoke-ScenarioRun -State $state

        $run.status | Should -Be 'completed'
        $run.runId | Should -Be $script:runId
        $run.counts.considered | Should -Be 3
        $run.counts.succeeded | Should -Be 3
        $results = Get-ScenarioVmResult -State $state
        foreach ($name in 'vm1', 'vm2', 'vm3') {
            $results[$name].outcome | Should -Be 'succeeded'
            $results[$name].verification | Should -Be 'assessment'
            $results[$name].updatesApplied | Should -Be 2
            $results[$name].rebootStatus | Should -Be 'notRequired'
            Get-PendingName $state $name | Should -BeNullOrEmpty
        }
        @(Get-ScenarioMutation -State $state -Method InstallPatches).Count | Should -Be 3
        Test-LockReleased $state | Should -BeTrue
    }

    It 'records the plan provenance and window on the run record' {
        $state = New-Us1State -VmCount 1

        $null = Invoke-ScenarioRun -State $state

        $row = Get-ScenarioRow -State $state -Table 'runs' -PartitionKey $script:runId -RowKey 'run'
        $row.actingIdentity | Should -Be '00000000-0000-0000-0000-0000000000a1'
        $row.planRepo | Should -Be $script:constants.Repo
        $row.planTag | Should -Be $script:constants.Tag
        $row.planRevision | Should -Be $script:constants.Commit
        $row.planDigest | Should -Be (Get-ScenarioDigest -Bytes (New-ScenarioPlanContent))
        $row.trustResult | Should -Be 'trusted'
        $row.windowSource | Should -Be 'default'
        $row.windowSettingStatus | Should -Be 'absent'
        $row.endedAt | Should -Not -BeNullOrEmpty
    }

    It 'scenario 2: an install error fails only that VM and never restarts or stops it' {
        $state = New-Us1State
        Add-FakeFault -State $state -Method InstallPatches -Target (Get-ScenarioVmId -Name 'vm2') -Mode Throw

        $run = Invoke-ScenarioRun -State $state

        $results = Get-ScenarioVmResult -State $state
        $results.vm2.outcome | Should -Be 'failed'
        $results.vm2.stage | Should -Be 'install'
        $results.vm1.outcome | Should -Be 'succeeded'
        $results.vm3.outcome | Should -Be 'succeeded'
        $run.counts.failed | Should -Be 1
        $state['Vms'][(Get-ScenarioVmId -Name 'vm2')]['PowerState'] | Should -Be 'running'
        $state['Vms'][(Get-ScenarioVmId -Name 'vm2')]['BootCount'] | Should -Be 0
        @(Get-ScenarioMutation -State $state | Where-Object { $_.Method -notin 'InstallPatches', 'TableInsert', 'TableReplace', 'TableUpsert' }) | Should -BeNullOrEmpty
    }

    It 'scenario 3: a failed assessment after install is unverified, never succeeded' {
        $state = New-Us1State
        Add-FakeFault -State $state -Method AssessPatches -Target (Get-ScenarioVmId -Name 'vm1') -Mode Throw

        $null = Invoke-ScenarioRun -State $state

        $results = Get-ScenarioVmResult -State $state
        $results.vm1.outcome | Should -Be 'unverified'
        $results.vm1.verification | Should -Be 'none'
        $results.vm2.outcome | Should -Be 'succeeded'
    }

    It 'scenario 4: writes exactly one audit row per VM with every FR-015 field' {
        $state = New-Us1State
        Add-ScenarioVm -State $state -Name 'vm-stopped' -PowerState 'stopped'

        $null = Invoke-ScenarioRun -State $state

        $rows = Get-ScenarioRow -State $state -Table 'vmresults' -PartitionKey $script:runId
        $rows.Count | Should -Be 4
        @($rows | ForEach-Object { $_.vmId } | Sort-Object -Unique).Count | Should -Be 4
        @(Get-ScenarioMutation -State $state -Method TableInsert | Where-Object { $_.Table -eq 'vmresults' }).Count | Should -Be 4
        foreach ($row in $rows) {
            foreach ($field in 'runId', 'recordedAt', 'actingIdentity', 'planRepo', 'planRevision', 'trustResult', 'vmId',
                'ownerId', 'deploymentId', 'action', 'outcome', 'reason', 'rebootStatus', 'verification', 'sessionState') {
                $row[$field] | Should -Not -BeNullOrEmpty -Because "$field is an FR-015 field ($($row.vmId))"
            }
            $row.ContainsKey('stage') | Should -BeTrue
            $row.updatesApplied | Should -BeOfType [int]
            $row.kernelUpdatesWithheld | Should -BeOfType [int]
            $row.ownerId | Should -Be $script:constants.OwnerId
            $row.deploymentId | Should -Be $script:constants.DeploymentId
            $record = @{}
            foreach ($key in $row.Keys) { if ($key -notin 'PartitionKey', 'RowKey', 'ETag') { $record[$key] = $row[$key] } }
            Test-Json -Json ($record | ConvertTo-Json -Depth 5) -SchemaFile $script:vmResultSchema | Should -BeTrue
        }
        $skipped = Get-ScenarioVmResult -State $state
        $skipped['vm-stopped'].outcome | Should -Be 'skipped'
        $skipped['vm-stopped'].reason | Should -Be 'notRunning'
        $skipped['vm-stopped'].action | Should -Be 'none'
        $skipped['vm1'].action | Should -Be 'patch'
    }

    It 'edge per-VM time limit: an install timeout fails the VM as timed out and the run continues' {
        $state = New-Us1State
        Add-FakeFault -State $state -Method InstallPatches -Target (Get-ScenarioVmId -Name 'vm1') -Mode Timeout

        $run = Invoke-ScenarioRun -State $state

        $results = Get-ScenarioVmResult -State $state
        $results.vm1.outcome | Should -Be 'failed'
        $results.vm1.stage | Should -Be 'install'
        $results.vm1.reason | Should -Be 'timed out'
        $results.vm2.outcome | Should -Be 'succeeded'
        $results.vm3.outcome | Should -Be 'succeeded'
        $run.status | Should -Be 'completed'
        @(Get-ScenarioMutation -State $state -Method InstallPatches).Count | Should -Be 3
    }

    It 'edge lost result: an install that applies then throws is classified by re-assessment' {
        $state = New-Us1State -VmCount 1
        Add-FakeFault -State $state -Method InstallPatches -Mode ApplyThenThrow

        $null = Invoke-ScenarioRun -State $state

        $result = (Get-ScenarioVmResult -State $state).vm1
        $result.outcome | Should -Be 'succeeded'
        $result.verification | Should -Be 'assessment'
        $result.updatesApplied | Should -Be 2
    }

    It 'edge empty plan: a plan that targets no deployment changes nothing and still completes the run' {
        $state = New-Us1State -PlanBytes (New-ScenarioPlanContent -Override @{ targets = @{ deploymentIds = @('another-deployment') } })

        $run = Invoke-ScenarioRun -State $state

        $run.status | Should -Be 'completed'
        $run.counts.succeeded | Should -Be 0
        $run.counts.skipped | Should -Be 3
        @((Get-ScenarioVmResult -State $state).Values | Where-Object { $_.reason -ne 'ineligible:notTargeted' }) | Should -BeNullOrEmpty
        Get-ScenarioMutation -State $state -Method $script:vmMethods | Should -BeNullOrEmpty
    }

    It 'edge empty plan: a subscription with no VMs completes the run with considered=0' {
        $state = New-Us1State -VmCount 0

        $run = Invoke-ScenarioRun -State $state

        $run.status | Should -Be 'completed'
        $run.counts.considered | Should -Be 0
        Get-ScenarioRow -State $state -Table 'runs' -PartitionKey $script:runId -RowKey 'run' | Should -Not -BeNullOrEmpty
    }

    It 'edge telemetry outage: the run aborts before any VM work when the run record cannot be written' {
        $state = New-Us1State
        Add-FakeFault -State $state -Method TableInsert -Target 'runs/*/run' -Mode Throw

        { Invoke-ScenarioRun -State $state } | Should -Throw

        Get-ScenarioMutation -State $state -Method InstallPatches | Should -BeNullOrEmpty
        Get-ScenarioCall -State $state -Method GetVms, AssessPatches | Should -BeNullOrEmpty
        Test-LockReleased $state | Should -BeTrue
    }

    It 'outside the window: writes no record and makes no mutations' {
        $state = New-Us1State -Now ([DateTimeOffset]::new(2026, 11, 28, 6, 0, 0, [TimeSpan]::Zero))

        Invoke-ScenarioRun -State $state | Should -BeNullOrEmpty

        Get-ScenarioMutation -State $state | Should -BeNullOrEmpty
        Get-ScenarioCall -State $state -Method GetVms | Should -BeNullOrEmpty
    }

    It 'FR-012 / SC-009: never installs kernel packages and counts them as withheld' {
        $state = New-Us1State -VmCount 0
        Add-ScenarioVm -State $state -Name 'vm-kernel' -PendingPatches @(
            @{ Name = 'openssl'; Classification = 'Security' }
            @{ Name = 'linux-image-6.8.0-1010-azure'; Classification = 'Security' }
            @{ Name = 'linux-azure'; Classification = 'Security' }
            @{ Name = 'kernel'; Classification = 'Critical' }
            @{ Name = 'kernel-core'; Classification = 'Security' }
        )

        $null = Invoke-ScenarioRun -State $state

        Get-PendingName $state 'vm-kernel' | Should -Be @('kernel', 'kernel-core', 'linux-azure', 'linux-image-6.8.0-1010-azure')
        $result = (Get-ScenarioVmResult -State $state)['vm-kernel']
        $result.outcome | Should -Be 'succeeded' -Because $result.reason
        $result.kernelUpdatesWithheld | Should -Be 4
        $result.updatesApplied | Should -Be 1
    }

    It 'FR-013: leaves patches outside the plan classes pending' {
        $state = New-Us1State -VmCount 0
        Add-ScenarioVm -State $state -Name 'vm-other' -PendingPatches @(
            @{ Name = 'openssl'; Classification = 'Security' }
            @{ Name = 'vim'; Classification = 'Other' }
        )

        $null = Invoke-ScenarioRun -State $state

        Get-PendingName $state 'vm-other' | Should -Be @('vim')
        (Get-ScenarioVmResult -State $state)['vm-other'].outcome | Should -Be 'succeeded'
    }

    It 'reboots a VM that needs it once the session check finds no open session (US4 replaces the US1 hold)' {
        $state = New-Us1State -VmCount 0
        Add-ScenarioVm -State $state -Name 'vm-reboot' -PendingPatches @(@{ Name = 'libc6'; Classification = 'Security'; RequiresReboot = $true })

        $null = Invoke-ScenarioRun -State $state

        $result = (Get-ScenarioVmResult -State $state)['vm-reboot']
        $result.outcome | Should -Be 'succeeded'
        $result.rebootStatus | Should -Be 'rebooted'
        $result.action | Should -Be 'patchAndReboot'
        @(Get-ScenarioMutation -State $state -Method RestartVm).Count | Should -Be 1
    }
}
