function Invoke-VmWorkItem {
    <#
    .SYNOPSIS
        Processes one eligible VM inside a held run lock: renew the lease, apply the window
        cutoff, patch the VM, write its vm-result, then renew again (tasks.md T048, T049).
    .DESCRIPTION
        Used by both the sequential loop and each ForEach-Object -Parallel runspace, so every
        parameter except -Adapter is plain data.
        - The lease is renewed before the VM starts. A job that lost its lock starts nothing.
        - If Now() is past -Cutoff (windowEnd - perVmTimeoutMinutes), the VM gets
          notReached / "window ended" and no VM call is made.
        - With -Resume, the VM's progress marker from an earlier job is passed on, so a resumed
          VM re-enters at assessing or verifies an issued restart (data-model "Resume rules").
        - The lease is renewed again after the vm-result is written.
    .OUTPUTS
        'Done', or 'LockLost' when this job no longer holds the run lock.
    #>
    [CmdletBinding()]
    [OutputType([string])]
    param(
        [Parameter(Mandatory)]
        [object]$Adapter,

        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Vm,

        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Plan,

        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$RunContext,

        [Parameter(Mandatory)]
        [DateTimeOffset]$Cutoff,

        [Parameter(Mandatory)]
        [string]$HolderId,

        [Parameter(Mandatory)]
        [ValidateRange(1, [int]::MaxValue)]
        [int]$LeaseMinutes,

        [switch]$Resume
    )

    if (-not (Update-RunLock -Adapter $Adapter -HolderId $HolderId -LeaseMinutes $LeaseMinutes)) {
        return 'LockLost'
    }

    $now = $Adapter.Now()
    if ($now -gt $Cutoff) {
        $result = New-VmResultRecord -RunContext $RunContext -Vm $Vm -RecordedAt $now -Result @{
            outcome = 'notReached'
            reason  = 'window ended'
        }
    }
    else {
        $marker = $null
        if ($Resume) {
            $marker = Get-ProgressMarker -Adapter $Adapter -RunId ([string]$RunContext['RunId']) -VmId ([string]$Vm['Id'])
        }
        $result = Invoke-VmMaintenance -Adapter $Adapter -Vm $Vm -Plan $Plan -RunContext $RunContext -Marker $marker
    }
    $null = Add-VmResult -Adapter $Adapter -Record $result

    if (-not (Update-RunLock -Adapter $Adapter -HolderId $HolderId -LeaseMinutes $LeaseMinutes)) {
        return 'LockLost'
    }
    'Done'
}
