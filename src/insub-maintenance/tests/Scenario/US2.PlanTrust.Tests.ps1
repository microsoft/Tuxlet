BeforeAll {
    $root = Join-Path $PSScriptRoot '..\..'
    Import-Module (Join-Path $root 'Tuxlet.Maintenance\Tuxlet.Maintenance.psd1') -Force
    Import-Module (Join-Path $root 'tests\Fakes\FakeAdapter.psm1') -Force
    Import-Module (Join-Path $root 'tests\Fakes\ScenarioFixture.psm1') -Force

    $script:constants = Get-ScenarioConstant
    $script:approvedSha = $constants.Commit
    $script:movedSha = '2' * 40
    $script:adminTag = 'Sat 02:00 4h UTC'

    function New-Us2State {
        [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Test helper; builds in-memory objects only.')]
        param([DateTimeOffset]$Now = [DateTimeOffset]::new(2026, 11, 28, 3, 0, 0, [TimeSpan]::Zero), [string]$WindowTag)
        $state = New-FakeState -Now $Now
        if ($WindowTag) { $state['SubscriptionTags']['tuxlet-maintenance-window'] = $WindowTag }
        Add-ScenarioVm -State $state -Name 'vm1'
        Add-ScenarioVm -State $state -Name 'vm2'
        $state
    }

    function Publish-UntrustedAtMovedTag($State) {
        # The approved revision stays served; the tag now points at a commit whose index does
        # not list the plan served there.
        Publish-ScenarioPlan -State $State -NoTag
        $tampered = New-ScenarioPlanContent -Override @{ updateClasses = @('Critical', 'Security', 'Other') }
        Publish-ScenarioPlan -State $State -Sha $movedSha -PlanBytes $tampered -IndexDigest (Get-ScenarioDigest -Bytes (New-ScenarioPlanContent))
    }

    function Assert-NoVmWork($State) {
        @(Get-ScenarioMutation -State $State -Method 'InstallPatches', 'RestartVm', 'RunSessionCheck').Count | Should -Be 0
        @(Get-ScenarioCall -State $State -Method 'GetVms').Count | Should -Be 0
        @(Get-ScenarioMutation -State $State | Where-Object { $_.Table -eq 'vmresults' -or $_.PartitionKey -eq 'lock' -or $_.RowKey -eq 'run' }).Count | Should -Be 0
    }

    function Get-RawFetch($State) {
        @(Get-ScenarioCall -State $State -Method 'HttpGet' | Where-Object { $_.Target -like 'https://raw.githubusercontent.com/*' } | ForEach-Object Target)
    }

    function Assert-TrustRecord($State, [string]$RunId, [string]$Status, [string]$TrustResult, [string]$Reason) {
        $row = Get-ScenarioRow -State $State -Table 'runs' -PartitionKey $RunId -RowKey 'trust'
        $row | Should -Not -BeNullOrEmpty
        $row.status | Should -Be $Status
        $row.trustResult | Should -Be $TrustResult
        $row.trustReason | Should -Be $Reason
        $row.statusReason | Should -Be "plan ${TrustResult}: $Reason"
        $row.endedAt | Should -Be $row.startedAt
        Get-ScenarioRow -State $State -Table 'runs' -PartitionKey $RunId -RowKey 'run' | Should -BeNullOrEmpty
        $row
    }
}

Describe 'US2: untrusted or tampered plans are rejected' {
    It 'scenario 1: a plan whose digest is not in the index is rejected as untrusted' {
        $state = New-Us2State -WindowTag $adminTag
        Publish-ScenarioPlan -State $state -IndexDigest ('0' * 64)

        $record = Invoke-ScenarioRun -State $state

        $record.status | Should -Be 'rejected'
        $null = Assert-TrustRecord $state (Get-ScenarioRunId) 'rejected' 'untrusted' 'digest not in index'
        Assert-NoVmWork $state
    }

    It 'scenario 2: a plan published only in a different repository is never fetched' {
        $state = New-Us2State -WindowTag $adminTag
        Publish-ScenarioPlan -State $state -Repo 'fabrikam/tuxlet-plans'

        $record = Invoke-ScenarioRun -State $state

        $record.status | Should -Be 'rejected'
        $null = Assert-TrustRecord $state (Get-ScenarioRunId) 'rejected' 'untrusted' 'tag not found'
        @(Get-ScenarioCall -State $state -Method 'HttpGet' | Where-Object { $_.Target -like '*fabrikam*' }).Count | Should -Be 0
        Assert-NoVmWork $state
    }

    It 'scenario 2: a tag resolving to a commit without the approved plan is rejected' {
        $state = New-Us2State -WindowTag $adminTag
        Publish-ScenarioPlan -State $state -NoTag
        Publish-ScenarioPlan -State $state -Sha $movedSha
        Set-FakeHttpRoute -State $state -Url (Get-ScenarioRawUrl -Sha $movedSha -Path $constants.PlanPath) -Status 404

        $record = Invoke-ScenarioRun -State $state

        $record.status | Should -Be 'rejected'
        $record.planRevision | Should -Be $movedSha
        $null = Assert-TrustRecord $state (Get-ScenarioRunId) 'rejected' 'untrusted' 'plan not found'
        Get-RawFetch $state | Should -Not -Match $approvedSha
        Assert-NoVmWork $state
    }

    It 'scenario 3: an unreachable plan source is unavailable, distinct from untrusted' {
        $state = New-Us2State -WindowTag $adminTag
        Publish-ScenarioPlan -State $state
        Set-FakeHttpRoute -State $state -Url (Get-ScenarioRawUrl -Sha $approvedSha -Path $constants.PlanPath) -Status 503

        $record = Invoke-ScenarioRun -State $state

        $record.status | Should -Be 'unavailable'
        $null = Assert-TrustRecord $state (Get-ScenarioRunId) 'unavailable' 'unavailable' 'server error (HTTP 503)'
        Assert-NoVmWork $state
    }

    It 'scenario 4: an unavailable plan never falls back to the revision trusted last week' {
        $state = New-Us2State -Now ([DateTimeOffset]::new(2026, 11, 21, 3, 0, 0, [TimeSpan]::Zero))
        Publish-ScenarioPlan -State $state
        (Invoke-ScenarioRun -State $state).status | Should -Be 'completed'
        $installsLastWeek = @(Get-ScenarioMutation -State $state -Method 'InstallPatches').Count
        $vmListingsLastWeek = @(Get-ScenarioCall -State $state -Method 'GetVms').Count

        $state['Now'] = [DateTimeOffset]::new(2026, 11, 28, 3, 0, 0, [TimeSpan]::Zero)
        $fetchesBefore = (Get-RawFetch $state).Count
        Publish-ScenarioPlan -State $state -Sha $movedSha
        Set-FakeHttpRoute -State $state -Url (Get-ScenarioRawUrl -Sha $movedSha -Path $constants.PlanPath) -Status 503

        $record = Invoke-ScenarioRun -State $state

        $record.status | Should -Be 'unavailable'
        $record.trustReason | Should -Be 'server error (HTTP 503)'
        @(Get-RawFetch $state | Select-Object -Skip $fetchesBefore) | Should -Not -Match $approvedSha
        @(Get-ScenarioMutation -State $state -Method 'InstallPatches', 'RestartVm', 'RunSessionCheck').Count | Should -Be $installsLastWeek
        @(Get-ScenarioCall -State $state -Method 'GetVms').Count | Should -Be $vmListingsLastWeek
        Get-ScenarioRow -State $state -Table 'runs' -PartitionKey (Get-ScenarioRunId) -RowKey 'run' | Should -BeNullOrEmpty
    }

    It 'edge tag moved to unapproved content: rejected, with no fallback to the earlier commit' {
        $state = New-Us2State -WindowTag $adminTag
        Publish-UntrustedAtMovedTag $state

        $record = Invoke-ScenarioRun -State $state

        $record.status | Should -Be 'rejected'
        $record.planRevision | Should -Be $movedSha
        $null = Assert-TrustRecord $state (Get-ScenarioRunId) 'rejected' 'untrusted' 'digest not in index'
        $fetches = Get-RawFetch $state
        $fetches.Count | Should -Be 2
        $fetches | Should -Not -Match $approvedSha
        $fetches | ForEach-Object { $_ | Should -BeLike "https://raw.githubusercontent.com/$($constants.Repo)/$movedSha/*" }
        Assert-NoVmWork $state
    }

    It 'no pin: a missing plan tag is untrusted and nothing is fetched' {
        $state = New-Us2State -WindowTag $adminTag
        Publish-ScenarioPlan -State $state

        $record = Invoke-ScenarioRun -State $state -Config (New-ScenarioConfig -Override @{ PlanTag = '' })

        $record.status | Should -Be 'rejected'
        $null = Assert-TrustRecord $state (Get-ScenarioRunId) 'rejected' 'untrusted' 'no pin'
        @(Get-ScenarioCall -State $state -Method 'HttpGet').Count | Should -Be 0
        Assert-NoVmWork $state
    }

    It 'a plan with schemaVersion 2 is rejected as invalid' {
        $state = New-Us2State -WindowTag $adminTag
        Publish-ScenarioPlan -State $state -PlanBytes (New-ScenarioPlanContent -Override @{ schemaVersion = 2 })

        $record = Invoke-ScenarioRun -State $state

        $record.status | Should -Be 'rejected'
        $null = Assert-TrustRecord $state (Get-ScenarioRunId) 'rejected' 'invalid' 'plan schema invalid'
        Assert-NoVmWork $state
    }

    Context 'run ID after a trust failure' {
        It 'uses the administrator window occurrence when the window tag parses' {
            $state = New-Us2State -WindowTag $adminTag
            Publish-UntrustedAtMovedTag $state

            $record = Invoke-ScenarioRun -State $state

            $record.runId | Should -Be (Get-ScenarioRunId '20261128T0200Z')
            $row = Assert-TrustRecord $state $record.runId 'rejected' 'untrusted' 'digest not in index'
            $row.windowSource | Should -Be 'admin'
            Assert-NoVmWork $state
        }

        It 'uses the UTC day when the window tag is <Case>' -TestCases @(
            @{ Case = 'absent'; Tag = $null; SettingStatus = 'absent' }
            @{ Case = 'invalid'; Tag = 'whenever'; SettingStatus = 'invalid' }
        ) {
            $state = New-Us2State -WindowTag $Tag
            Publish-UntrustedAtMovedTag $state

            $record = Invoke-ScenarioRun -State $state

            $record.runId | Should -Be (Get-ScenarioRunId '20261128T0000Z')
            $row = Assert-TrustRecord $state $record.runId 'rejected' 'untrusted' 'digest not in index'
            $row.windowSettingStatus | Should -Be $SettingStatus
            $row.windowSource | Should -BeNullOrEmpty
            Assert-NoVmWork $state
        }

        It 'writes no record when the administrator window has no occurrence now' {
            $state = New-Us2State -WindowTag 'Wed 02:00 2h UTC'
            Publish-UntrustedAtMovedTag $state

            $record = Invoke-ScenarioRun -State $state

            $record.status | Should -Be 'rejected'
            $record.runId | Should -BeNullOrEmpty
            @(Get-ScenarioMutation -State $state).Count | Should -Be 0
            Assert-NoVmWork $state
        }

        It 'a second failing tick in the same day writes no second record' {
            $state = New-Us2State
            Publish-UntrustedAtMovedTag $state
            $first = Invoke-ScenarioRun -State $state

            $state['Now'] = [DateTimeOffset]::new(2026, 11, 28, 9, 0, 0, [TimeSpan]::Zero)
            Set-FakeHttpRoute -State $state -Url (Get-ScenarioRawUrl -Sha $movedSha -Path $constants.PlanPath) -Status 503
            $second = Invoke-ScenarioRun -State $state

            $second.runId | Should -Be $first.runId
            $second.status | Should -Be 'unavailable'
            $row = Assert-TrustRecord $state $first.runId 'rejected' 'untrusted' 'digest not in index'
            $row.startedAt | Should -Be $first.startedAt
            @(Get-ScenarioRow -State $state -Table 'runs' -PartitionKey $first.runId).Count | Should -Be 1
            Assert-NoVmWork $state
        }
    }

    It 'a rejected tick then a trusted tick in the same window keep both the trust and run rows' {
        $state = New-Us2State -Now ([DateTimeOffset]::new(2026, 11, 28, 2, 30, 0, [TimeSpan]::Zero)) -WindowTag $adminTag
        Publish-UntrustedAtMovedTag $state
        $rejected = Invoke-ScenarioRun -State $state
        Assert-NoVmWork $state

        $state['Now'] = [DateTimeOffset]::new(2026, 11, 28, 3, 0, 0, [TimeSpan]::Zero)
        Publish-ScenarioPlan -State $state
        $completed = Invoke-ScenarioRun -State $state

        $completed.runId | Should -Be $rejected.runId
        $completed.status | Should -Be 'completed'
        $completed.trustResult | Should -Be 'trusted'
        $completed.counts.succeeded | Should -Be 2
        $rows = @(Get-ScenarioRow -State $state -Table 'runs' -PartitionKey $rejected.runId | Where-Object { $_.RowKey -in 'run', 'trust' })
        $rows.RowKey | Should -Be @('run', 'trust')
        $trustRow = $rows | Where-Object RowKey -EQ 'trust'
        $trustRow.status | Should -Be 'rejected'
        $trustRow.startedAt | Should -Be $rejected.startedAt
    }
}
