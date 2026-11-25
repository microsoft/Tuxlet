function Update-HealthRow {
    <#
    .SYNOPSIS
        Upserts the passive health row (table 'runs', PK 'health', RK 'subscription') after a run
        record is written (research R12, FR-020).
    .DESCRIPTION
        - lastRunId, lastRunStatus and lastRunEndedAt come from -RunRecord.
        - lastSuccessfulRunEndedAt changes only when the run is 'completed'.
        - planRevision is the record's revision when it has one, otherwise the previous value.
        - nextDueBy is lastSuccessfulRunEndedAt + plan.maxIntervalDays when a plan is trusted;
          without a trusted plan it stays unchanged. It is null until the first success.
    .PARAMETER RunRecord
        The run-level record just written ('run', 'trust', 'missed' or 'skipped'). Table
        metadata keys are ignored.
    .PARAMETER Plan
        The trusted plan, or $null when the plan was not trusted.
    .OUTPUTS
        The health record that was written.
    #>
    [CmdletBinding()]
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Unattended operator; the health row is a passive signal.')]
    [OutputType([hashtable])]
    param(
        [Parameter(Mandatory)]
        [object]$Adapter,

        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$RunRecord,

        [AllowNull()]
        [System.Collections.IDictionary]$Plan
    )

    $previous = $Adapter.TableGet('runs', 'health', 'subscription')
    $previous = if ($null -ne $previous) { ConvertFrom-TableEntity -Entity $previous } else { @{} }

    $status = [string]$RunRecord['status']
    $lastSuccess = $previous['lastSuccessfulRunEndedAt']
    if ($status -eq 'completed') {
        $lastSuccess = $RunRecord['endedAt']
    }

    $revision = [string]$RunRecord['planRevision']
    if ($revision -cnotmatch '^[0-9a-f]{40}$') {
        $revision = $previous['planRevision']
    }

    $trusted = $null -ne $Plan -and [string]$RunRecord['trustResult'] -eq 'trusted'
    $nextDueBy = $previous['nextDueBy']
    if ($trusted) {
        $nextDueBy = $null
        $success = ConvertFrom-RecordTime -Value $lastSuccess
        if ($null -ne $success) {
            $nextDueBy = ConvertTo-RecordTime -Value $success.AddDays([int]$Plan['maxIntervalDays'])
        }
    }

    $health = @{
        schemaVersion            = 1
        updatedAt                = ConvertTo-RecordTime -Value $Adapter.Now()
        lastRunId                = [string]$RunRecord['runId']
        lastRunStatus            = $status
        lastRunEndedAt           = $RunRecord['endedAt']
        lastSuccessfulRunEndedAt = $lastSuccess
        planTrustStatus          = [string]$RunRecord['trustResult']
        planRevision             = $revision
        windowSettingStatus      = $RunRecord['windowSettingStatus']
        nextDueBy                = $nextDueBy
    }

    Test-ContractRecord -Name 'health' -Record $health
    $null = $Adapter.TableUpsert('runs', (ConvertTo-TableEntity -Record $health -PartitionKey 'health' -RowKey 'subscription'))
    $health
}
