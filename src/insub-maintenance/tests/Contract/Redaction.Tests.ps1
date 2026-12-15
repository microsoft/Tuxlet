BeforeDiscovery {
    # Must match the keys of $script:scenarios below.
    $script:scenarioNames = @(
        'happy path with a reboot'
        'install and restart errors carrying credential-shaped text'
        'session checks that echo user names or find a session'
        'plan trust rejected'
        'plan fetch fails with credential-shaped text'
        'missed run after skipped weeks'
        'skipped run while a previous run is active'
        'VMs not reached before the window ends'
        'resumed run after a crash'
        'parallel run with a failing install'
    )
}

BeforeAll {
    $root = Join-Path $PSScriptRoot '..\..'
    Import-Module (Join-Path $root 'Tuxlet.Maintenance\Tuxlet.Maintenance.psd1') -Force
    Import-Module (Join-Path $root 'tests\Fakes\FakeAdapter.psm1') -Force
    Import-Module (Join-Path $root 'tests\Fakes\ScenarioFixture.psm1') -Force

    $script:schemaRoot = (Resolve-Path (Join-Path $root 'Tuxlet.Maintenance\Schemas')).ProviderPath
    $script:runId = Get-ScenarioRunId
    # FR-016: no credential shapes and none of the fake SSH user names, in any record or stream.
    $script:forbidden = '(?i:bearer|sig=|alice|bob|carol)|eyJ'
    $script:secret = 'AuthorizationFailed for Bearer eyJhbGciOiJub25lIn0.eyJzdWIiOiJ4In0.c2ln at https://acct.blob.core.windows.net/c/x?sv=2024&sig=c2VjcmV0'
    $script:lockKeys = 'runId', 'holderId', 'acquiredAt', 'heartbeatAt', 'expiresAt'
    $script:progressKeys = 'Stage', 'RebootIssuedAt', 'PendingInScopeBefore', 'UpdatesApplied', 'Action'
    $script:rebootPatches = @(
        @{ Name = 'linux-firmware'; Classification = 'Security'; RequiresReboot = $true }
        @{ Name = 'curl'; Classification = 'Critical' }
    )

    function New-RedactionState {
        [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Test helper; builds in-memory objects only.')]
        param([switch]$NoPlan)
        $state = New-FakeState -Now ([DateTimeOffset]::new(2026, 11, 28, 3, 0, 0, [TimeSpan]::Zero))
        if (-not $NoPlan) { Publish-ScenarioPlan -State $state }
        , $state
    }

    function Get-RowKey([string]$Name) {
        $bytes = [System.Text.Encoding]::UTF8.GetBytes((Get-ScenarioVmId -Name $Name).ToLowerInvariant())
        [Convert]::ToHexString([System.Security.Cryptography.SHA256]::HashData($bytes)).ToLowerInvariant()
    }

    # Runs one tick with every stream merged into the output, and returns the text of all of it.
    function Invoke-CapturedRun($State, [int]$ThrottleLimit = 1) {
        $text = [System.Collections.Generic.List[string]]::new()
        try {
            $items = Invoke-MaintenanceRun -AdapterFactory (New-ScenarioFactory -State $State) -Config (New-ScenarioConfig) -ThrottleLimit $ThrottleLimit -Verbose *>&1
            foreach ($item in $items) {
                $text.Add($(if ($item -is [System.Collections.IDictionary]) { ConvertTo-Json -InputObject $item -Depth 10 -Compress } else { "$item" }))
            }
        }
        catch {
            $text.Add("$_")
        }
        $text -join "`n"
    }

    function Get-StateEntity($State) {
        foreach ($table in $State['Tables'].Keys) {
            foreach ($stored in $State['Tables'][$table].Values) {
                $record = @{}
                foreach ($key in $stored.Keys) {
                    if ($key -notin 'PartitionKey', 'RowKey', 'ETag', 'Timestamp') { $record[$key] = $stored[$key] }
                }
                [pscustomobject]@{ Table = $table; PartitionKey = [string]$stored['PartitionKey']; RowKey = [string]$stored['RowKey']; Record = $record }
            }
        }
    }

    # Every row is a contract record that validates, or an internal row with known keys only.
    function Assert-EntityShape($Entity) {
        $where = "$($Entity.Table)/$($Entity.PartitionKey)/$($Entity.RowKey)"
        $schema = if ($Entity.Table -eq 'vmresults') { 'vm-result' }
        elseif ($Entity.PartitionKey -eq 'health') { 'health' }
        elseif ($Entity.RowKey -in 'run', 'trust', 'missed', 'skipped') { 'run-record' }
        if ($schema) {
            $json = ConvertTo-Json -InputObject $Entity.Record -Depth 10
            $errors = $null
            $valid = Test-Json -Json $json -SchemaFile (Join-Path $script:schemaRoot "$schema.schema.json") -ErrorVariable errors -ErrorAction SilentlyContinue
            $valid | Should -BeTrue -Because "$where must match $schema ($($errors -join '; '))"
            return
        }
        $allowed = if ($Entity.PartitionKey -eq 'lock') { $script:lockKeys }
        elseif ($Entity.RowKey -like 'progress:*') { $script:progressKeys }
        else { throw "Unexpected row $where" }
        foreach ($key in $Entity.Record.Keys) {
            $key | Should -BeIn $allowed -Because "$where is an internal row"
        }
    }

    $script:scenarios = [ordered]@{
        'happy path with a reboot' = {
            $s = New-RedactionState
            Add-ScenarioVm -State $s -Name 'vm1'
            Add-ScenarioVm -State $s -Name 'vm2' -PendingPatches $script:rebootPatches
            , $s; Invoke-CapturedRun $s
        }
        'install and restart errors carrying credential-shaped text' = {
            $s = New-RedactionState
            Add-ScenarioVm -State $s -Name 'vm1'
            Add-ScenarioVm -State $s -Name 'vm2' -PendingPatches $script:rebootPatches
            Add-FakeFault -State $s -Method InstallPatches -Target (Get-ScenarioVmId -Name 'vm1') -Mode Throw -Message $script:secret
            Add-FakeFault -State $s -Method RestartVm -Target (Get-ScenarioVmId -Name 'vm2') -Mode Throw -Message $script:secret
            , $s; Invoke-CapturedRun $s
        }
        'session checks that echo user names or find a session' = {
            $s = New-RedactionState
            Add-ScenarioVm -State $s -Name 'vm1' -PendingPatches $script:rebootPatches -FakeOptions @{ SessionCheckOutput = '{"sshSessions":0,"users":["alice","bob"]}' }
            Add-ScenarioVm -State $s -Name 'vm2' -PendingPatches $script:rebootPatches
            Add-ScenarioVm -State $s -Name 'vm3' -PendingPatches $script:rebootPatches -FakeOptions @{ SshSessions = 2 }
            Add-FakeFault -State $s -Method RunSessionCheck -Target (Get-ScenarioVmId -Name 'vm2') -Mode Throw -Message 'who: carol pts/0 from 192.0.2.7'
            , $s; Invoke-CapturedRun $s
        }
        'plan trust rejected' = {
            $s = New-RedactionState -NoPlan
            Publish-ScenarioPlan -State $s -IndexDigest ('0' * 64)
            Add-ScenarioVm -State $s -Name 'vm1'
            , $s; Invoke-CapturedRun $s
        }
        'plan fetch fails with credential-shaped text' = {
            $s = New-RedactionState
            Add-ScenarioVm -State $s -Name 'vm1'
            Add-FakeFault -State $s -Method HttpGet -Mode Throw -Message $script:secret
            , $s; Invoke-CapturedRun $s
        }
        'missed run after skipped weeks' = {
            $s = New-RedactionState
            Add-ScenarioVm -State $s -Name 'vm1'
            $first = Invoke-CapturedRun $s
            $s['Now'] = ([DateTimeOffset]$s['Now']).AddDays(28)
            , $s; $first; Invoke-CapturedRun $s
        }
        'skipped run while a previous run is active' = {
            $s = New-RedactionState
            Add-ScenarioVm -State $s -Name 'vm1'
            $now = [DateTimeOffset]$s['Now']
            $null = (New-FakeAdapter -State $s).TableInsert('runs', @{
                    PartitionKey = 'lock'; RowKey = 'subscription'; runId = (Get-ScenarioRunId -Stamp '20261121T0200Z'); holderId = 'earlier-job'
                    acquiredAt = $now.AddHours(-1).ToString('o'); heartbeatAt = $now.ToString('o'); expiresAt = $now.AddMinutes(30).ToString('o')
                })
            , $s; Invoke-CapturedRun $s
        }
        'VMs not reached before the window ends' = {
            $s = New-RedactionState
            foreach ($name in 'vm1', 'vm2', 'vm3') { Add-ScenarioVm -State $s -Name $name -FakeOptions @{ InstallMinutes = 200 } }
            , $s; Invoke-CapturedRun $s
        }
        'resumed run after a crash' = {
            $s = New-RedactionState
            foreach ($name in 'vm1', 'vm2', 'vm3') { Add-ScenarioVm -State $s -Name $name }
            Add-FakeFault -State $s -Method TableUpsert -Target "runs/$($script:runId)/progress:$(Get-RowKey 'vm2')" -Skip 1 -Count 1 -Mode Throw -Message $script:secret
            $first = Invoke-CapturedRun $s
            $s['Now'] = ([DateTimeOffset]$s['Now']).AddMinutes(61)
            , $s; $first; Invoke-CapturedRun $s
        }
        'parallel run with a failing install' = {
            $s = New-RedactionState
            foreach ($name in 'vm1', 'vm2', 'vm3') { Add-ScenarioVm -State $s -Name $name }
            Add-FakeFault -State $s -Method InstallPatches -Target (Get-ScenarioVmId -Name 'vm2') -Mode Throw -Message $script:secret
            , $s; Invoke-CapturedRun $s -ThrottleLimit 3
        }
    }

    $script:results = [ordered]@{}
    foreach ($name in $script:scenarios.Keys) {
        $output = @(& $script:scenarios[$name])
        $script:results[$name] = @{ State = $output[0]; Text = (@($output | Select-Object -Skip 1) -join "`n") }
    }
}

Describe 'Records and output are schema-valid and free of secrets (FR-016)' {
    It 'runs the same scenarios that were discovered' -TestCases @(@{ Names = $script:scenarioNames }) {
        @($script:results.Keys) | Should -Be $Names
    }

    It 'covers every record kind across the scenarios' {
        $kinds = foreach ($result in $script:results.Values) {
            foreach ($entity in Get-StateEntity $result.State) {
                if ($entity.Table -eq 'vmresults') { "vm-result:$($entity.Record['outcome'])" }
                elseif ($entity.RowKey -like 'progress:*') { 'progress' }
                else { $entity.RowKey }
            }
        }
        $kinds = @($kinds | Sort-Object -Unique)
        foreach ($expected in 'run', 'trust', 'missed', 'skipped', 'subscription', 'progress', 'vm-result:succeeded', 'vm-result:failed', 'vm-result:rebootHeld', 'vm-result:notReached') {
            $kinds | Should -Contain $expected
        }
    }

    It 'the credential-shaped error text reached the code under test' {
        $text = $script:results['install and restart errors carrying credential-shaped text'].Text
        $results = Get-ScenarioVmResult -State $script:results['install and restart errors carrying credential-shaped text'].State
        $results.vm1.outcome | Should -Be 'failed'
        $results.vm1.reason | Should -Match 'redacted'
        $results.vm2.reason | Should -Match 'redacted'
        $text | Should -Not -BeNullOrEmpty
    }

    It '<_>: every written entity validates against its schema' -ForEach $script:scenarioNames {
        $entities = @(Get-StateEntity $script:results[$_].State)
        $entities.Count | Should -BeGreaterThan 0
        foreach ($entity in $entities) {
            Assert-EntityShape $entity
        }
    }

    It '<_>: no record or output stream holds a token, signature or SSH user name' -ForEach $script:scenarioNames {
        $result = $script:results[$_]
        foreach ($entity in Get-StateEntity $result.State) {
            ConvertTo-Json -InputObject $entity.Record -Depth 10 -Compress | Should -Not -Match $script:forbidden -Because "$($entity.Table)/$($entity.PartitionKey)/$($entity.RowKey)"
        }
        $result.Text | Should -Not -Match $script:forbidden
    }
}
