BeforeAll {
    $root = Join-Path $PSScriptRoot '..\..'
    Import-Module (Join-Path $root 'Tuxlet.Maintenance\Tuxlet.Maintenance.psd1') -Force
    Import-Module (Join-Path $root 'tests\Fakes\FakeAdapter.psm1') -Force

    $script:canonical = Join-Path $root 'runbooks\vm-scripts\get-ssh-session-count.sh'
    $script:moduleCopy = Join-Path $root 'Tuxlet.Maintenance\VmScripts\get-ssh-session-count.sh'
    $script:stubRoot = Join-Path $root 'tests\Fakes\vm-script-stubs'
    $script:bashReady = $false
    if (Get-Command bash -CommandType Application -ErrorAction SilentlyContinue) {
        try { $script:bashReady = (bash -c 'echo ready' 2>$null) -eq 'ready' } catch { $script:bashReady = $false }
    }
    $script:vmId = '/subscriptions/00000000-0000-0000-0000-000000000000/resourceGroups/rg-dev/providers/Microsoft.Compute/virtualMachines/vm1'

    function ConvertFrom-Output([AllowNull()][AllowEmptyString()][string]$Output) {
        InModuleScope Tuxlet.Maintenance -Parameters @{ Output = $Output } {
            param($Output)
            ConvertFrom-SessionCheckOutput -Output $Output
        }
    }

    function Get-State($State) {
        InModuleScope Tuxlet.Maintenance -Parameters @{ State = $State; VmId = $script:vmId } {
            param($State, $VmId)
            Get-SessionState -Adapter (New-FakeAdapter -State $State) -Vm @{ Id = $VmId }
        }
    }

    # Runs the script under bash with stub who/loginctl functions (see the driver).
    function Invoke-SessionScript([string]$Mode) {
        if (-not $script:bashReady) {
            Set-ItResult -Skipped -Because 'bash is not available, so the script is not executed here'
            return
        }
        Push-Location $script:stubRoot
        try {
            $output = @(bash ./run-session-check.sh ../../../runbooks/vm-scripts/get-ssh-session-count.sh $Mode 2>$null)
            @{ Output = ($output -join "`n"); ExitCode = $LASTEXITCODE }
        }
        finally {
            Pop-Location
        }
    }
}

Describe 'ConvertFrom-SessionCheckOutput' {
    It 'reads <Output> as <Expected>' -TestCases @(
        @{ Output = '{"sshSessions":0}'; Expected = 'none' }
        @{ Output = "{`"sshSessions`":0}`n"; Expected = 'none' }
        @{ Output = '{"sshSessions":2}'; Expected = 'open' }
        @{ Output = '{ "sshSessions" : 1 }'; Expected = 'open' }
    ) {
        ConvertFrom-Output $Output | Should -Be $Expected
    }

    It 'treats <Case> as unknown' -TestCases @(
        @{ Case = 'null output'; Output = $null }
        @{ Case = 'empty output'; Output = '' }
        @{ Case = 'whitespace'; Output = "  `n" }
        @{ Case = 'non-JSON'; Output = 'sshSessions=0' }
        @{ Case = 'a negative count'; Output = '{"sshSessions":-1}' }
        @{ Case = 'a fractional count'; Output = '{"sshSessions":0.5}' }
        @{ Case = 'a string count'; Output = '{"sshSessions":"0"}' }
        @{ Case = 'extra fields'; Output = '{"sshSessions":0,"users":["alice"]}' }
        @{ Case = 'two results'; Output = "{`"sshSessions`":0}`n{`"sshSessions`":1}" }
        @{ Case = 'another key'; Output = '{"sessions":0}' }
    ) {
        ConvertFrom-Output $Output | Should -Be 'unknown'
    }
}

Describe 'Get-SessionState' {
    BeforeEach {
        $script:state = New-FakeState
        $null = Add-FakeVm -State $script:state -Id $script:vmId
    }

    It 'returns none or open from the VM session count' {
        Get-State $script:state | Should -Be 'none'
        $script:state['Vms'][$script:vmId]['SshSessions'] = 2
        Get-State $script:state | Should -Be 'open'
    }

    It 'sends the module copy of the script with LF line endings' {
        $script:state['Vms'][$script:vmId]['SshSessions'] = 0
        $null = Get-State $script:state
        $sent = InModuleScope Tuxlet.Maintenance { Get-SessionCheckScript }
        $sent | Should -Not -Match "`r"
        $sent | Should -BeLike '#!/bin/sh*'
    }

    It 'is unknown when the check throws' {
        Add-FakeFault -State $script:state -Method RunSessionCheck -Mode Throw
        Get-State $script:state | Should -Be 'unknown'
    }

    It 'is unknown when the check times out' {
        Add-FakeFault -State $script:state -Method RunSessionCheck -Mode Timeout
        Get-State $script:state | Should -Be 'unknown'
    }

    It 'is unknown when the check returns after more than 60 seconds' {
        $script:state['Vms'][$script:vmId]['SessionCheckSeconds'] = 61
        Get-State $script:state | Should -Be 'unknown'
    }

    It 'is unknown when the output is garbage' {
        $script:state['Vms'][$script:vmId]['SessionCheckOutput'] = 'bash: who: command not found'
        Get-State $script:state | Should -Be 'unknown'
    }
}

Describe 'get-ssh-session-count.sh' {
    It 'keeps the module copy byte-identical to runbooks/vm-scripts' {
        (Get-FileHash -Algorithm SHA256 $script:moduleCopy).Hash | Should -Be (Get-FileHash -Algorithm SHA256 $script:canonical).Hash
    }

    It 'has LF line endings and no byte-order mark' {
        $bytes = [System.IO.File]::ReadAllBytes($script:canonical)
        $bytes | Should -Not -Contain ([byte]13)
        $bytes[0] | Should -Be ([byte][char]'#')
    }

    It 'prints only the session count and never a user name or command' {
        $text = [System.IO.File]::ReadAllText($script:canonical)
        $printing = @($text -split "`n" | Where-Object { $_ -match '^\s*(printf|echo)\b' })
        $printing | Should -Be @('printf ''{"sshSessions":%s}\n'' "$count"')
        $code = @($text -split "`n" | Where-Object { $_ -notmatch '^\s*#' }) -join "`n"
        $code | Should -Not -Match '(^|[\s|;(])(last|lastlog|ps|w|users|history|cat|ss|netstat)(\s|$)'
    }

    It 'prints <Expected> in mode <Mode>' -TestCases @(
        @{ Mode = 'with-loginctl'; Expected = '{"sshSessions":1}' }
        @{ Mode = 'who-only'; Expected = '{"sshSessions":2}' }
    ) {
        $result = Invoke-SessionScript $Mode
        if ($null -eq $result) { return }
        $result.ExitCode | Should -Be 0
        $result.Output | Should -BeExactly $Expected
        $result.Output | Should -Not -Match 'alice|bob|carol|192\.0\.2|tmux'
        ConvertFrom-Output $result.Output | Should -Be 'open'
    }

    It 'prints nothing and exits non-zero when <Mode>' -TestCases @(
        @{ Mode = 'who-fails' }
        @{ Mode = 'loginctl-fails' }
        @{ Mode = 'loginctl-show-fails' }
        @{ Mode = 'loginctl-malformed' }
    ) {
        $result = Invoke-SessionScript $Mode
        if ($null -eq $result) { return }
        $result.ExitCode | Should -Not -Be 0
        $result.Output | Should -BeNullOrEmpty
        ConvertFrom-Output $result.Output | Should -Be 'unknown'
    }
}
