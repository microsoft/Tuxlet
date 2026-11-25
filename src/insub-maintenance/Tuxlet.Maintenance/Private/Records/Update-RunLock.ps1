function Update-RunLock {
    <#
    .SYNOPSIS
        Renews the lease for this holder with If-Match.
    .OUTPUTS
        $true when renewed; $false when the lock is gone, another holder owns it, or the ETag
        changed between read and replace.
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
        [int]$LeaseMinutes
    )

    $current = $Adapter.TableGet('runs', 'lock', 'subscription')
    if ($null -eq $current -or [string]$current['holderId'] -cne $HolderId) {
        return $false
    }

    $now = $Adapter.Now()
    $entity = ConvertTo-TableEntity -Record (ConvertFrom-TableEntity -Entity $current) -PartitionKey 'lock' -RowKey 'subscription'
    $entity['heartbeatAt'] = ConvertTo-RecordTime -Value $now
    $entity['expiresAt'] = ConvertTo-RecordTime -Value $now.AddMinutes($LeaseMinutes)

    $Adapter.TableReplace('runs', $entity, [string]$current['ETag']) -eq 'Replaced'
}
