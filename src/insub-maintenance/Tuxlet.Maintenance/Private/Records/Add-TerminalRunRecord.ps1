function Add-TerminalRunRecord {
    <#
    .SYNOPSIS
        Inserts an insert-only run-level record in table 'runs' with PK = runId and RK = Kind.
        It never touches the 'run' row or the lock.
    .OUTPUTS
        'Created', or 'Exists' when a record of this kind was already written for the run ID.
    #>
    [CmdletBinding()]
    [OutputType([string])]
    param(
        [Parameter(Mandatory)]
        [object]$Adapter,

        [Parameter(Mandatory)]
        [ValidateSet('trust', 'missed', 'skipped')]
        [string]$Kind,

        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Record
    )

    $allowed = @{
        trust   = @('rejected', 'unavailable')
        missed  = @('missed')
        skipped = @('skipped')
    }
    if ($Record['status'] -notin $allowed[$Kind]) {
        throw "A '$Kind' record must have status $($allowed[$Kind] -join ' or '), not '$($Record['status'])'."
    }

    Test-ContractRecord -Name 'run-record' -Record $Record

    switch ($Adapter.TableInsert('runs', (ConvertTo-TableEntity -Record $Record -PartitionKey $Record['runId'] -RowKey $Kind))) {
        'Created' { 'Created' }
        'Conflict' { 'Exists' }
        default { throw "Unexpected TableInsert result '$_' for the $Kind record." }
    }
}
