function Enter-RunLock {
    <#
    .SYNOPSIS
        Tries to take the subscription run lock (table 'runs', PK = 'lock', RK = 'subscription'),
        per research R8.
    .DESCRIPTION
        When the write loses a race (insert Conflict or replace PreconditionFailed), the lock row is
        read again and the result is decided from the winner's row, so a rival job working on the
        same run ID is never reported as a different run:
        - same run ID, live lease held by another job: 'ActiveElsewhere';
        - same run ID, expired lease: the takeover is retried once;
        - a different run ID: 'HeldByOther'.
    .OUTPUTS
        'Acquired'        no lock, an expired lock for a different run ID, or a re-entry by the
                          same holder for the same run ID.
        'TakenOver'       an expired lock for the same run ID; resume the run.
        'ActiveElsewhere' an unexpired lock for the same run ID held by another job, including a
                          rival job that won a write race for the same run ID.
        'HeldByOther'     an unexpired lock for a different run ID, or a write race lost to a job
                          working on a different run ID.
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

    $lostRace = $false
    $retried = $false
    while ($true) {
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
            if ($lostRace) {
                # The winner's row vanished between our write and the re-read. Report contention
                # without writing a 'skipped' record for this run.
                return 'ActiveElsewhere'
            }
            if ($Adapter.TableInsert('runs', $entity) -eq 'Created') {
                return 'Acquired'
            }
            $lostRace = $true
            continue
        }

        $sameRun = [string]$current['runId'] -ceq $RunId
        $sameHolder = [string]$current['holderId'] -ceq $HolderId
        $expired = [DateTimeOffset]::Parse([string]$current['expiresAt'], [System.Globalization.CultureInfo]::InvariantCulture) -le $now

        if ($lostRace) {
            if (-not $sameRun) {
                return 'HeldByOther'
            }
            if (-not $expired -and -not $sameHolder) {
                return 'ActiveElsewhere'
            }
            if ($retried) {
                return 'ActiveElsewhere'
            }
            $retried = $true
        }

        if (-not $expired) {
            if (-not $sameRun) {
                return 'HeldByOther'
            }
            if (-not $sameHolder) {
                return 'ActiveElsewhere'
            }
            $entity['acquiredAt'] = $current['acquiredAt']
        }

        if ($Adapter.TableReplace('runs', $entity, [string]$current['ETag']) -eq 'Replaced') {
            if ($expired -and $sameRun) {
                return 'TakenOver'
            }
            return 'Acquired'
        }
        $lostRace = $true
    }
}
