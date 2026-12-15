function Add-VmResult {
    <#
    .SYNOPSIS
        Inserts a VM audit entry into 'vmresults' (PK = runId, RK = Get-VmRowKey vmId).
    .OUTPUTS
        'Created', or 'Exists' when the entry was already written (idempotent success).
    #>
    [CmdletBinding()]
    [OutputType([string])]
    param(
        [Parameter(Mandatory)]
        [object]$Adapter,

        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Record
    )

    Test-ContractRecord -Name 'vm-result' -Record $Record

    $entity = ConvertTo-TableEntity -Record $Record -PartitionKey $Record['runId'] -RowKey (Get-VmRowKey -VmId $Record['vmId'])
    switch ($Adapter.TableInsert('vmresults', $entity)) {
        'Created' { 'Created' }
        'Conflict' { 'Exists' }
        default { throw "Unexpected TableInsert result '$_' for vmresults." }
    }
}
