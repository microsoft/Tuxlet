function Enter-RunLock {
    <#
    .SYNOPSIS
        Tries to take the subscription run lock (table 'runs', PK = 'lock', RK = 'subscription'),
        per research R8.
    .OUTPUTS
        'Acquired'        no lock, an expired lock for a different run ID, or a re-entry by the
                          same holder for the same run ID.
        'TakenOver'       an expired lock for the same run ID; resume the run.
        'ActiveElsewhere' an unexpired lock for the same run ID held by another job.
        'HeldByOther'     an unexpired lock for a different run ID, or a lost write race
                          (insert Conflict or replace PreconditionFailed).
    #>
    [CmdletBinding()]
    [OutputType([string])]
    param(
        [Parameter(Mandatory)]
        [object]$Adapter,

        [Parameter(Mandatory)]
        [string]$RunId,

        [Parameter(Mandatory)]
        [string]$HolderId,

        [Parameter(Mandatory)]
        [ValidateRange(1, [int]::MaxValue)]
        [int]$LeaseMinutes
    )

    $now = $Adapter.Now()
    $entity = @{
        PartitionKey = 'lock'
        RowKey       = 'subscription'
        runId        = $RunId
        holderId     = $HolderId
        acquiredAt   = ConvertTo-RecordTime -Value $now
        heartbeatAt  = ConvertTo-RecordTime -Value $now
        expiresAt    = ConvertTo-RecordTime -Value $now.AddMinutes($LeaseMinutes)
    }

    $current = $Adapter.TableGet('runs', 'lock', 'subscription')
    if ($null -eq $current) {
        if ($Adapter.TableInsert('runs', $entity) -eq 'Created') {
            return 'Acquired'
        }
        return 'HeldByOther'
    }

    $sameRun = [string]$current['runId'] -ceq $RunId
    $expired = [DateTimeOffset]::Parse([string]$current['expiresAt'], [System.Globalization.CultureInfo]::InvariantCulture) -le $now

    if (-not $expired) {
        if (-not $sameRun) {
            return 'HeldByOther'
        }
        if ([string]$current['holderId'] -cne $HolderId) {
            return 'ActiveElsewhere'
        }
        $entity['acquiredAt'] = $current['acquiredAt']
    }

    if ($Adapter.TableReplace('runs', $entity, [string]$current['ETag']) -ne 'Replaced') {
        return 'HeldByOther'
    }
    if ($expired -and $sameRun) {
        return 'TakenOver'
    }
    'Acquired'
}
