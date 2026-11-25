function Wait-VmRunning {
    <#
    .SYNOPSIS
        Polls the power state after a restart until the VM is running or the timeout passes on
        the adapter clock (tasks.md T041: every 30 seconds for up to 10 minutes).
    .OUTPUTS
        The last observed state: 'running', 'deleted', or whatever state the VM was left in.
    #>
    [CmdletBinding()]
    [OutputType([string])]
    param(
        [Parameter(Mandatory)]
        [object]$Adapter,

        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Vm,

        [ValidateRange(1, 86400)]
        [int]$TimeoutSeconds = 600,

        [ValidateRange(1, 3600)]
        [int]$PollSeconds = 30
    )

    $deadline = ([DateTimeOffset]$Adapter.Now()).AddSeconds($TimeoutSeconds)
    while ($true) {
        $state = Get-VmLiveState -Adapter $Adapter -Vm $Vm
        if ($state -in 'running', 'deleted' -or [DateTimeOffset]$Adapter.Now() -ge $deadline) {
            return $state
        }
        $Adapter.Sleep($PollSeconds)
    }
}
