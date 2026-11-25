function Get-ProgressMarker {
    <#
    .SYNOPSIS
        Returns the per-VM progress marker row (with Stage and RebootIssuedAt), or $null.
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

    $Adapter.TableGet('runs', $RunId, 'progress:' + (Get-VmRowKey -VmId $VmId))
}
