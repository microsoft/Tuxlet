function Exit-RunLock {
    <#
    .SYNOPSIS
        Releases the lock by setting expiresAt to now, only if this holder still owns it.
    .OUTPUTS
        $true when released; $false when another holder owns the lock or the ETag changed.
    #>
    [CmdletBinding()]
    [OutputType([bool])]
    param(
        [Parameter(Mandatory)]
        [object]$Adapter,

        [Parameter(Mandatory)]
        [string]$HolderId
    )

    $current = $Adapter.TableGet('runs', 'lock', 'subscription')
    if ($null -eq $current -or [string]$current['holderId'] -cne $HolderId) {
        return $false
    }

    $entity = ConvertTo-TableEntity -Record (ConvertFrom-TableEntity -Entity $current) -PartitionKey 'lock' -RowKey 'subscription'
    $entity['expiresAt'] = ConvertTo-RecordTime -Value $Adapter.Now()

    $Adapter.TableReplace('runs', $entity, [string]$current['ETag']) -eq 'Replaced'
}
