function New-RunRecord {
    <#
    .SYNOPSIS
        Inserts the 'run' row (table 'runs', PK = runId, RK = 'run') with status 'inProgress'.
    .OUTPUTS
        The stored row, including its ETag. When the row already exists (Conflict), the existing
        row is returned unchanged.
    #>
    [CmdletBinding()]
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Unattended operator; writes are audited records.')]
    param(
        [Parameter(Mandatory)]
        [object]$Adapter,

        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Record
    )

    $run = @{}
    foreach ($key in $Record.Keys) { $run[$key] = $Record[$key] }
    $run['status'] = 'inProgress'

    Test-ContractRecord -Name 'run-record' -Record $run

    $result = $Adapter.TableInsert('runs', (ConvertTo-TableEntity -Record $run -PartitionKey $run['runId'] -RowKey 'run'))
    if ($result -notin 'Created', 'Conflict') {
        throw "Unexpected TableInsert result '$result' for the run record."
    }
    $Adapter.TableGet('runs', $run['runId'], 'run')
}
