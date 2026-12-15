function Get-VmLiveState {
    <#
    .SYNOPSIS
        Reads a VM's current power state through the adapter (data-model per-VM state machine).
    .OUTPUTS
        The adapter's power state ('running', 'stopped', 'deallocated', ...), 'deleted' when
        GetPowerState throws ItemNotFoundException, or 'unknown' for any other error.
    #>
    [CmdletBinding()]
    [OutputType([string])]
    param(
        [Parameter(Mandatory)]
        [object]$Adapter,

        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Vm
    )

    try {
        $state = [string]$Adapter.GetPowerState($Vm)
    }
    catch {
        if ($_.Exception.GetBaseException() -is [System.Management.Automation.ItemNotFoundException]) {
            return 'deleted'
        }
        return 'unknown'
    }
    if ([string]::IsNullOrWhiteSpace($state)) {
        return 'unknown'
    }
    $state
}
