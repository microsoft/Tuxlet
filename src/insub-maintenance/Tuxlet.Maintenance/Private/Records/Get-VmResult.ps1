function Get-VmResult {
    <#
    .SYNOPSIS
        Returns the VM audit entry for a run, or $null.
    #>
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [object]$Adapter,

        [Parameter(Mandatory)]
        [string]$RunId,

        [Parameter(Mandatory)]
        [string]$VmId
    )

    $Adapter.TableGet('vmresults', $RunId, (Get-VmRowKey -VmId $VmId))
}
