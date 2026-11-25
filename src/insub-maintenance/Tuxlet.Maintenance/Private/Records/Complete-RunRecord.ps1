function Complete-RunRecord {
    <#
    .SYNOPSIS
        Replaces the 'run' row with If-Match, setting status 'completed', endedAt and counts
        (from Get-RunCounts).
    .PARAMETER RunRecord
        The current 'run' row as returned by New-RunRecord or TableGet, including its ETag.
    .OUTPUTS
        The completed row. Throws when the ETag no longer matches.
    #>
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [object]$Adapter,

        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$RunRecord
    )

    $etag = [string]$RunRecord['ETag']
    if (-not $etag) {
        throw 'RunRecord has no ETag; pass the row returned by New-RunRecord or TableGet.'
    }

    $record = ConvertFrom-TableEntity -Entity $RunRecord
    $record['status'] = 'completed'
    $record['endedAt'] = ConvertTo-RecordTime -Value $Adapter.Now()
    $record['counts'] = Get-RunCounts -Adapter $Adapter -RunId $record['runId']

    Test-ContractRecord -Name 'run-record' -Record $record

    $result = $Adapter.TableReplace('runs', (ConvertTo-TableEntity -Record $record -PartitionKey $record['runId'] -RowKey 'run'), $etag)
    if ($result -ne 'Replaced') {
        throw "Run record '$($record['runId'])' was not completed: $result (the row changed since it was read)."
    }
    $Adapter.TableGet('runs', $record['runId'], 'run')
}
