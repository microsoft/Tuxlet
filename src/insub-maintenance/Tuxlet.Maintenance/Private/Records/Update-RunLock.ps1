function Update-RunLock {
    <#
    .SYNOPSIS
        Renews the lease for this holder with If-Match.
    .DESCRIPTION
        Parallel workers of one run renew the same lock row, so a 412 usually means a sibling
        renewed first. On a 412 the row is read again and the renewal retried, up to
        MaxAttempts, for as long as this job is still the holder (tasks.md T049).
    .OUTPUTS
        $true when renewed; $false when the lock is gone, another holder owns it, or every
        attempt lost an ETag race.
    #>
    [CmdletBinding()]
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Unattended operator; internal working state.')]
    [OutputType([bool])]
    param(
        [Parameter(Mandatory)]
        [object]$Adapter,

        [Parameter(Mandatory)]
        [string]$HolderId,

        [Parameter(Mandatory)]
        [ValidateRange(1, [int]::MaxValue)]
        [int]$LeaseMinutes,

        [ValidateRange(1, 100)]
        [int]$MaxAttempts = 20
    )

    for ($attempt = 1; $attempt -le $MaxAttempts; $attempt++) {
        $current = $Adapter.TableGet('runs', 'lock', 'subscription')
        if ($null -eq $current -or [string]$current['holderId'] -cne $HolderId) {
            return $false
        }

        $now = $Adapter.Now()
        $entity = ConvertTo-TableEntity -Record (ConvertFrom-TableEntity -Entity $current) -PartitionKey 'lock' -RowKey 'subscription'
        $entity['heartbeatAt'] = ConvertTo-RecordTime -Value $now
        $entity['expiresAt'] = ConvertTo-RecordTime -Value $now.AddMinutes($LeaseMinutes)

        if ($Adapter.TableReplace('runs', $entity, [string]$current['ETag']) -eq 'Replaced') {
            return $true
        }
    }
    $false
}
