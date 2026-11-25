BeforeAll {
    $root = Join-Path $PSScriptRoot '..\..'
    Import-Module (Join-Path $root 'Tuxlet.Maintenance\Tuxlet.Maintenance.psd1') -Force
    Import-Module (Join-Path $root 'tests\Fakes\FakeAdapter.psm1') -Force

    $script:subscription = '00000000-0000-0000-0000-000000000000'
    $script:runId = "$($script:subscription):20261128T0200Z"
    $script:otherRunId = "$($script:subscription):20261121T0200Z"
    $script:vmPrefix = "/subscriptions/$($script:subscription)/resourceGroups/rg-dev/providers/Microsoft.Compute/virtualMachines"

    function Invoke-InModule([string]$Command, [hashtable]$Arguments) {
        InModuleScope Tuxlet.Maintenance -Parameters @{ Command = $Command; Arguments = $Arguments } {
            param($Command, $Arguments)
            & $Command @Arguments
        }
    }

    function Get-RunFixture([string]$RunId = $script:runId, [string]$Status = 'inProgress', [string]$TrustResult = 'trusted') {
        @{
            schemaVersion       = 1
            runId               = $RunId
            startedAt           = '2026-11-28T02:00:00.0000000Z'
            actingIdentity      = '00000000-0000-0000-0000-0000000000a1'
            planRepo            = 'contoso/tuxlet-plans'
            planTag             = 'v1.0.0'
            planRevision        = '1' * 40
            planDigest          = 'a' * 64
            trustResult         = $TrustResult
            windowSource        = 'default'
            windowSettingStatus = 'absent'
            status              = $Status
        }
    }

    function Get-VmFixture([string]$Name, [string]$Outcome = 'succeeded') {
        $record = @{
            schemaVersion         = 1
            runId                 = $script:runId
            recordedAt            = '2026-11-28T02:30:00.0000000Z'
            actingIdentity        = '00000000-0000-0000-0000-0000000000a1'
            trustResult           = 'trusted'
            vmId                  = "$script:vmPrefix/$Name"
            action                = 'patch'
            outcome               = $Outcome
            reason                = 'test'
            updatesApplied        = 1
            kernelUpdatesWithheld = 0
            rebootStatus          = 'notRequired'
            verification          = 'assessment'
        }
        switch ($Outcome) {
            'failed' { $record.stage = 'install'; $record.verification = 'none'; $record.rebootStatus = 'unknown' }
            'rebootHeld' { $record.rebootStatus = 'held'; $record.sessionState = 'open'; $record.verification = 'none' }
        }
        $record
    }

    function Get-MutationList($State) {
        @($State['MutationLog'].ToArray())
    }

    function Write-LockRow($State, [string]$RunId, [string]$HolderId, [DateTimeOffset]$ExpiresAt) {
        $adapter = New-FakeAdapter -State $State
        $null = $adapter.TableUpsert('runs', @{
                PartitionKey = 'lock'; RowKey = 'subscription'
                runId = $RunId; holderId = $HolderId
                acquiredAt = '2026-11-28T02:00:00.0000000Z'; heartbeatAt = '2026-11-28T02:00:00.0000000Z'
                expiresAt = $ExpiresAt.ToString('o')
            })
    }
}

Describe 'VM results' {
    It 'inserts once and returns Exists on re-insert' {
        $state = New-FakeState
        $adapter = New-FakeAdapter -State $state
        $record = Get-VmFixture -Name 'vm1'

        Invoke-InModule Add-VmResult @{ Adapter = $adapter; Record = $record } | Should -Be 'Created'
        Invoke-InModule Add-VmResult @{ Adapter = $adapter; Record = $record } | Should -Be 'Exists'

        $row = Invoke-InModule Get-VmResult @{ Adapter = $adapter; RunId = $script:runId; VmId = $record.vmId.ToUpperInvariant() }
        $row.outcome | Should -Be 'succeeded'
        $row.vmId | Should -BeExactly $record.vmId
    }

    It 'rejects an invalid record before any TableInsert' {
        $state = New-FakeState
        $adapter = New-FakeAdapter -State $state
        $record = Get-VmFixture -Name 'vm1' -Outcome 'failed'
        $record.Remove('stage')

        { Invoke-InModule Add-VmResult @{ Adapter = $adapter; Record = $record } } | Should -Throw '*vm-result*'
        Get-MutationList $state | Should -BeNullOrEmpty
    }
}

Describe 'Run records' {
    It 'rejects an invalid run record before any TableInsert' {
        $state = New-FakeState
        $adapter = New-FakeAdapter -State $state
        $record = Get-RunFixture
        $record.runId = 'not-a-run-id'

        { Invoke-InModule New-RunRecord @{ Adapter = $adapter; Record = $record } } | Should -Throw '*run-record*'
        { Invoke-InModule Add-TerminalRunRecord @{ Adapter = $adapter; Kind = 'missed'; Record = (Get-RunFixture -Status 'missed' -TrustResult 'notEvaluated') + @{ bogus = 1 } } } | Should -Throw
        Get-MutationList $state | Should -BeNullOrEmpty
    }

    It 'returns the existing run row when the run row already exists' {
        $state = New-FakeState
        $adapter = New-FakeAdapter -State $state
        $first = Invoke-InModule New-RunRecord @{ Adapter = $adapter; Record = (Get-RunFixture) }
        $second = Invoke-InModule New-RunRecord @{ Adapter = $adapter; Record = (Get-RunFixture) }

        $first.status | Should -Be 'inProgress'
        $second.ETag | Should -BeExactly $first.ETag
    }

    It 'completes with counts computed from vmresults' {
        $state = New-FakeState
        $adapter = New-FakeAdapter -State $state
        $run = Invoke-InModule New-RunRecord @{ Adapter = $adapter; Record = (Get-RunFixture) }
        foreach ($vm in @(@('vm1', 'succeeded'), @('vm2', 'succeeded'), @('vm3', 'failed'), @('vm4', 'rebootHeld'))) {
            $null = Invoke-InModule Add-VmResult @{ Adapter = $adapter; Record = (Get-VmFixture -Name $vm[0] -Outcome $vm[1]) }
        }
        $state['Now'] = [DateTimeOffset]::new(2026, 11, 28, 4, 0, 0, [TimeSpan]::Zero)

        $completed = Invoke-InModule Complete-RunRecord @{ Adapter = $adapter; RunRecord = $run }

        $completed.status | Should -Be 'completed'
        $completed.endedAt | Should -Be '2026-11-28T04:00:00.0000000Z'
        $completed.counts.considered | Should -Be 4
        $completed.counts.succeeded | Should -Be 2
        $completed.counts.failed | Should -Be 1
        $completed.counts.rebootHeld | Should -Be 1
        $completed.counts.notReached | Should -Be 0
    }

    It 'fails to complete with a stale ETag' {
        $state = New-FakeState
        $adapter = New-FakeAdapter -State $state
        $run = Invoke-InModule New-RunRecord @{ Adapter = $adapter; Record = (Get-RunFixture) }
        $null = Invoke-InModule Complete-RunRecord @{ Adapter = $adapter; RunRecord = $run }

        { Invoke-InModule Complete-RunRecord @{ Adapter = $adapter; RunRecord = $run } } | Should -Throw '*PreconditionFailed*'
    }

    It 'writes trust, missed and skipped rows without touching the run row' {
        $state = New-FakeState
        $adapter = New-FakeAdapter -State $state
        $run = Invoke-InModule New-RunRecord @{ Adapter = $adapter; Record = (Get-RunFixture) }

        $terminal = @(
            @{ Kind = 'trust'; Record = (Get-RunFixture -Status 'rejected' -TrustResult 'untrusted') }
            @{ Kind = 'missed'; Record = (Get-RunFixture -Status 'missed' -TrustResult 'notEvaluated') }
            @{ Kind = 'skipped'; Record = (Get-RunFixture -Status 'skipped' -TrustResult 'notEvaluated') }
        )
        foreach ($item in $terminal) {
            Invoke-InModule Add-TerminalRunRecord @{ Adapter = $adapter; Kind = $item.Kind; Record = $item.Record } | Should -Be 'Created'
            Invoke-InModule Add-TerminalRunRecord @{ Adapter = $adapter; Kind = $item.Kind; Record = $item.Record } | Should -Be 'Exists'
        }

        $after = $adapter.TableGet('runs', $script:runId, 'run')
        $after.ETag | Should -BeExactly $run.ETag
        $after.status | Should -Be 'inProgress'
        Get-MutationList $state | Where-Object { $_.RowKey -eq 'run' -and $_.Method -ne 'TableInsert' } | Should -BeNullOrEmpty
        @(Get-MutationList $state | Where-Object { $_.RowKey -in 'trust', 'missed', 'skipped' } | ForEach-Object Method | Sort-Object -Unique) | Should -Be @('TableInsert')
    }

    It 'rejects a terminal record whose status does not match its kind' {
        $state = New-FakeState
        $adapter = New-FakeAdapter -State $state
        { Invoke-InModule Add-TerminalRunRecord @{ Adapter = $adapter; Kind = 'trust'; Record = (Get-RunFixture -Status 'missed') } } | Should -Throw
        Get-MutationList $state | Should -BeNullOrEmpty
    }
}

Describe 'Internal rows' {
    It 'writes lock and progress rows without schema validation' {
        Mock -ModuleName Tuxlet.Maintenance Test-ContractRecord { }
        Mock -ModuleName Tuxlet.Maintenance Test-ContractJson { @{ Valid = $true; Errors = @() } }
        $state = New-FakeState
        $adapter = New-FakeAdapter -State $state
        $vmId = "$script:vmPrefix/vm1"
        $rebootAt = [DateTimeOffset]::new(2026, 11, 28, 2, 40, 0, [TimeSpan]::Zero)

        Invoke-InModule Enter-RunLock @{ Adapter = $adapter; RunId = $script:runId; HolderId = 'job-1'; LeaseMinutes = 20 } | Should -Be 'Acquired'
        Invoke-InModule Set-ProgressMarker @{ Adapter = $adapter; RunId = $script:runId; VmId = $vmId; Stage = 'reboot'; RebootIssuedAt = $rebootAt }

        $marker = Invoke-InModule Get-ProgressMarker @{ Adapter = $adapter; RunId = $script:runId; VmId = $vmId }
        $marker.Stage | Should -Be 'reboot'
        [DateTimeOffset]::Parse($marker.RebootIssuedAt) | Should -Be $rebootAt
        $adapter.TableGet('runs', 'lock', 'subscription').holderId | Should -Be 'job-1'
        Invoke-InModule Set-ProgressMarker @{ Adapter = $adapter; RunId = $script:runId; VmId = "$script:vmPrefix/vm2"; Stage = 'install' }
        (Invoke-InModule Get-ProgressMarker @{ Adapter = $adapter; RunId = $script:runId; VmId = "$script:vmPrefix/vm2" }).RebootIssuedAt | Should -BeNullOrEmpty
        Should -Invoke -ModuleName Tuxlet.Maintenance Test-ContractRecord -Times 0 -Exactly
        Should -Invoke -ModuleName Tuxlet.Maintenance Test-ContractJson -Times 0 -Exactly
    }
}

Describe 'Run lock' {
    BeforeAll {
        $script:now = [DateTimeOffset]::new(2026, 11, 28, 3, 0, 0, [TimeSpan]::Zero)
    }

    It 'returns Acquired when there is no lock' {
        $state = New-FakeState -Now $script:now
        $adapter = New-FakeAdapter -State $state

        Invoke-InModule Enter-RunLock @{ Adapter = $adapter; RunId = $script:runId; HolderId = 'job-1'; LeaseMinutes = 20 } | Should -Be 'Acquired'
        $row = $adapter.TableGet('runs', 'lock', 'subscription')
        $row.runId | Should -Be $script:runId
        [DateTimeOffset]::Parse($row.expiresAt) | Should -Be $script:now.AddMinutes(20)
    }

    It 'returns Acquired over an expired lock with a different run ID' {
        $state = New-FakeState -Now $script:now
        Write-LockRow $state $script:otherRunId 'job-old' $script:now.AddMinutes(-1)
        $adapter = New-FakeAdapter -State $state

        Invoke-InModule Enter-RunLock @{ Adapter = $adapter; RunId = $script:runId; HolderId = 'job-1'; LeaseMinutes = 20 } | Should -Be 'Acquired'
        $adapter.TableGet('runs', 'lock', 'subscription').runId | Should -Be $script:runId
    }

    It 'returns TakenOver for an expired lock with the same run ID' {
        $state = New-FakeState -Now $script:now
        Write-LockRow $state $script:runId 'job-old' $script:now
        $adapter = New-FakeAdapter -State $state

        Invoke-InModule Enter-RunLock @{ Adapter = $adapter; RunId = $script:runId; HolderId = 'job-2'; LeaseMinutes = 20 } | Should -Be 'TakenOver'
        $adapter.TableGet('runs', 'lock', 'subscription').holderId | Should -Be 'job-2'
    }

    It 'returns ActiveElsewhere for an unexpired lock with the same run ID and another holder' {
        $state = New-FakeState -Now $script:now
        Write-LockRow $state $script:runId 'job-1' $script:now.AddMinutes(5)
        $adapter = New-FakeAdapter -State $state

        Invoke-InModule Enter-RunLock @{ Adapter = $adapter; RunId = $script:runId; HolderId = 'job-2'; LeaseMinutes = 20 } | Should -Be 'ActiveElsewhere'
        $adapter.TableGet('runs', 'lock', 'subscription').holderId | Should -Be 'job-1'
    }

    It 'returns HeldByOther for an unexpired lock with a different run ID' {
        $state = New-FakeState -Now $script:now
        Write-LockRow $state $script:otherRunId 'job-old' $script:now.AddMinutes(5)
        $adapter = New-FakeAdapter -State $state

        Invoke-InModule Enter-RunLock @{ Adapter = $adapter; RunId = $script:runId; HolderId = 'job-1'; LeaseMinutes = 20 } | Should -Be 'HeldByOther'
        $adapter.TableGet('runs', 'lock', 'subscription').runId | Should -Be $script:otherRunId
    }

    It 'returns HeldByOther when a rival replaces the expired lock first' {
        $state = New-FakeState -Now $script:now
        Write-LockRow $state $script:otherRunId 'job-old' $script:now.AddMinutes(-1)
        $rival = New-FakeAdapter -State $state
        $adapter = New-FakeAdapter -State $state
        $adapter | Add-Member -NotePropertyName Rival -NotePropertyValue $rival
        $adapter | Add-Member -Force -MemberType ScriptMethod -Name TableGet -Value {
            param([string]$table, [string]$pk, [string]$rk)
            $row = $this.Rival.TableGet($table, $pk, $rk)
            $winner = @{}
            foreach ($key in $row.Keys) { if ($key -ne 'ETag') { $winner[$key] = $row[$key] } }
            $winner['holderId'] = 'job-rival'
            $winner['expiresAt'] = '2026-11-28T03:20:00.0000000Z'
            $null = $this.Rival.TableReplace($table, $winner, $row['ETag'])
            $row
        }

        Invoke-InModule Enter-RunLock @{ Adapter = $adapter; RunId = $script:runId; HolderId = 'job-1'; LeaseMinutes = 20 } | Should -Be 'HeldByOther'
        $rival.TableGet('runs', 'lock', 'subscription').holderId | Should -Be 'job-rival'
    }

    Context 'when a rival job for the same run ID wins the write race' {
        BeforeAll {
            # Returns an adapter whose first TableGet lets a rival job write the lock row before
            # this job writes. Rival is @{ RunId; Insert = [bool]; HolderId; ExpiresAt }.
            function New-RacingAdapter {
                [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Test helper; builds in-memory objects only.')]
                param($State, [hashtable]$Rival)
                $rivalAdapter = New-FakeAdapter -State $State
                $adapter = New-FakeAdapter -State $State
                $adapter | Add-Member -NotePropertyName RivalAdapter -NotePropertyValue $rivalAdapter
                $adapter | Add-Member -NotePropertyName Rival -NotePropertyValue $Rival
                $adapter | Add-Member -NotePropertyName Raced -NotePropertyValue $false
                $adapter | Add-Member -Force -MemberType ScriptMethod -Name TableGet -Value {
                    param([string]$table, [string]$pk, [string]$rk)
                    $row = $this.RivalAdapter.TableGet($table, $pk, $rk)
                    if (-not $this.Raced) {
                        $this.Raced = $true
                        $winner = @{
                            PartitionKey = 'lock'; RowKey = 'subscription'
                            runId = $this.Rival.RunId; holderId = $this.Rival.HolderId
                            acquiredAt = '2026-11-28T03:00:00.0000000Z'; heartbeatAt = '2026-11-28T03:00:00.0000000Z'
                            expiresAt = $this.Rival.ExpiresAt
                        }
                        if ($this.Rival.Insert) { $null = $this.RivalAdapter.TableInsert($table, $winner) }
                        else { $null = $this.RivalAdapter.TableReplace($table, $winner, $row['ETag']) }
                    }
                    $row
                }
                $adapter
            }
        }

        It 'returns ActiveElsewhere when the rival inserts a live lock first' {
            $state = New-FakeState -Now $script:now
            $adapter = New-RacingAdapter $state @{ RunId = $script:runId; Insert = $true; HolderId = 'job-rival'; ExpiresAt = '2026-11-28T03:20:00.0000000Z' }

            Invoke-InModule Enter-RunLock @{ Adapter = $adapter; RunId = $script:runId; HolderId = 'job-1'; LeaseMinutes = 20 } | Should -Be 'ActiveElsewhere'
            $adapter.RivalAdapter.TableGet('runs', 'lock', 'subscription').holderId | Should -Be 'job-rival'
        }

        It 'returns ActiveElsewhere when the rival takes over the expired lock first' {
            $state = New-FakeState -Now $script:now
            Write-LockRow $state $script:runId 'job-dead' $script:now.AddMinutes(-1)
            $adapter = New-RacingAdapter $state @{ RunId = $script:runId; Insert = $false; HolderId = 'job-rival'; ExpiresAt = '2026-11-28T03:20:00.0000000Z' }

            Invoke-InModule Enter-RunLock @{ Adapter = $adapter; RunId = $script:runId; HolderId = 'job-1'; LeaseMinutes = 20 } | Should -Be 'ActiveElsewhere'
            $adapter.RivalAdapter.TableGet('runs', 'lock', 'subscription').holderId | Should -Be 'job-rival'
        }

        It 'retries the takeover once when the rival lease has already expired' {
            $state = New-FakeState -Now $script:now
            Write-LockRow $state $script:runId 'job-dead' $script:now.AddMinutes(-1)
            $adapter = New-RacingAdapter $state @{ RunId = $script:runId; Insert = $false; HolderId = 'job-rival'; ExpiresAt = '2026-11-28T02:59:00.0000000Z' }

            Invoke-InModule Enter-RunLock @{ Adapter = $adapter; RunId = $script:runId; HolderId = 'job-1'; LeaseMinutes = 20 } | Should -Be 'TakenOver'
            $adapter.RivalAdapter.TableGet('runs', 'lock', 'subscription').holderId | Should -Be 'job-1'
            @(Get-MutationList $state | Where-Object { $_.Method -eq 'TableReplace' -and $_.PartitionKey -eq 'lock' }).Count | Should -Be 3
        }
    }

    It 'renews for the holder and returns false after another holder takes over' {
        $state = New-FakeState -Now $script:now
        $adapter = New-FakeAdapter -State $state
        $null = Invoke-InModule Enter-RunLock @{ Adapter = $adapter; RunId = $script:runId; HolderId = 'job-1'; LeaseMinutes = 20 }

        $state['Now'] = $script:now.AddMinutes(10)
        Invoke-InModule Update-RunLock @{ Adapter = $adapter; HolderId = 'job-1'; LeaseMinutes = 20 } | Should -BeTrue
        [DateTimeOffset]::Parse($adapter.TableGet('runs', 'lock', 'subscription').expiresAt) | Should -Be $script:now.AddMinutes(30)

        $state['Now'] = $script:now.AddMinutes(31)
        Invoke-InModule Enter-RunLock @{ Adapter = $adapter; RunId = $script:runId; HolderId = 'job-2'; LeaseMinutes = 20 } | Should -Be 'TakenOver'
        Invoke-InModule Update-RunLock @{ Adapter = $adapter; HolderId = 'job-1'; LeaseMinutes = 20 } | Should -BeFalse
    }

    It 'releases the lock so the next run acquires it' {
        $state = New-FakeState -Now $script:now
        $adapter = New-FakeAdapter -State $state
        $null = Invoke-InModule Enter-RunLock @{ Adapter = $adapter; RunId = $script:otherRunId; HolderId = 'job-1'; LeaseMinutes = 20 }

        Invoke-InModule Exit-RunLock @{ Adapter = $adapter; HolderId = 'job-1' } | Should -BeTrue
        [DateTimeOffset]::Parse($adapter.TableGet('runs', 'lock', 'subscription').expiresAt) | Should -Be $script:now
        Invoke-InModule Enter-RunLock @{ Adapter = $adapter; RunId = $script:runId; HolderId = 'job-2'; LeaseMinutes = 20 } | Should -Be 'Acquired'
    }
}
