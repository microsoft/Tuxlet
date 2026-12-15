function ConvertFrom-SessionCheckOutput {
    <#
    .SYNOPSIS
        Classifies the output of get-ssh-session-count.sh (FR-010). Pure; makes no calls.
    .DESCRIPTION
        Only the exact shape {"sshSessions":<n>} with a non-negative integer is understood.
        Anything else (empty, not JSON, a negative or fractional count, extra fields) is
        'unknown', so the reboot is held.
    .OUTPUTS
        'none', 'open' or 'unknown'.
    #>
    [CmdletBinding()]
    [OutputType([string])]
    param(
        [AllowNull()]
        [AllowEmptyString()]
        [string]$Output
    )

    if ($null -eq $Output) {
        return 'unknown'
    }
    $match = [regex]::Match($Output.Trim(), '^\{\s*"sshSessions"\s*:\s*([0-9]{1,6})\s*\}$')
    if (-not $match.Success) {
        return 'unknown'
    }
    if ([int]$match.Groups[1].Value -eq 0) { 'none' } else { 'open' }
}

function Get-SessionCheckScript {
    <#
    .SYNOPSIS
        Returns the Run Command payload get-ssh-session-count.sh shipped in the module, with LF
        line endings.
    #>
    [CmdletBinding()]
    [OutputType([string])]
    param()

    $path = Join-Path $script:VmScriptRoot 'get-ssh-session-count.sh'
    [System.IO.File]::ReadAllText($path).Replace("`r`n", "`n")
}

function Get-SessionState {
    <#
    .SYNOPSIS
        Asks the VM whether an interactive SSH session is open (FR-010, research R4).
    .DESCRIPTION
        Runs get-ssh-session-count.sh through the adapter's RunSessionCheck. Any exception, a
        check that takes longer than TimeoutSeconds on the adapter clock, or output that does not
        parse gives 'unknown'. The caller holds the reboot for 'open' and 'unknown'.
    .OUTPUTS
        'none', 'open' or 'unknown'.
    #>
    [CmdletBinding()]
    [OutputType([string])]
    param(
        [Parameter(Mandatory)]
        [object]$Adapter,

        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Vm,

        [int]$TimeoutSeconds = 60
    )

    $started = $Adapter.Now()
    try {
        $output = [string]$Adapter.RunSessionCheck($Vm, (Get-SessionCheckScript))
    }
    catch {
        # Only the exception type: Run Command errors can echo VM output such as user names (FR-016).
        Write-Verbose "Session check on '$($Vm['Id'])' failed: $($_.Exception.GetBaseException().GetType().FullName)"
        return 'unknown'
    }
    if (($Adapter.Now() - $started).TotalSeconds -gt $TimeoutSeconds) {
        return 'unknown'
    }
    ConvertFrom-SessionCheckOutput -Output $output
}
