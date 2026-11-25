function Test-MissedRun {
    <#
    .SYNOPSIS
        Writes one 'missed' run record when the health row's nextDueBy passed before this
        window started (FR-020, FR-021). Missed windows are recorded, never replayed.
    .DESCRIPTION
        The missed record's run ID is Get-RunId -Start nextDueBy and the record is insert-only,
        so later ticks never write a duplicate. The health row is updated when a record is
        written.
    .PARAMETER Record
        The current run's record so far; supplies startedAt, actingIdentity and the plan fields.
    .OUTPUTS
        The missed record when one was written, otherwise $null.
    #>
    [CmdletBinding()]
    [OutputType([hashtable])]
    param(
        [Parameter(Mandatory)]
        [object]$Adapter,

        [Parameter(Mandatory)]
        [string]$SubscriptionId,

        [Parameter(Mandatory)]
        [DateTimeOffset]$WindowStart,

        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Record,

        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Plan
    )

    $health = $Adapter.TableGet('runs', 'health', 'subscription')
    if ($null -eq $health) {
        return $null
    }
    $dueBy = ConvertFrom-RecordTime -Value $health['nextDueBy']
    if ($null -eq $dueBy -or $dueBy -ge $WindowStart) {
        return $null
    }

    $missed = @{}
    foreach ($key in 'schemaVersion', 'startedAt', 'actingIdentity', 'planRepo', 'planTag', 'planRevision', 'planDigest', 'trustResult', 'trustReason', 'windowSource', 'windowSettingStatus') {
        $missed[$key] = $Record[$key]
    }
    $missed['schemaVersion'] = 1
    $missed['runId'] = Get-RunId -SubscriptionId $SubscriptionId -Start $dueBy
    $missed['status'] = 'missed'
    $missed['statusReason'] = "no completed run by $(ConvertTo-RecordTime -Value $dueBy)"
    $missed['endedAt'] = $Record['startedAt']

    if ((Add-TerminalRunRecord -Adapter $Adapter -Kind missed -Record $missed) -ne 'Created') {
        return $null
    }
    $null = Update-HealthRow -Adapter $Adapter -RunRecord $missed -Plan $Plan
    $missed
}
