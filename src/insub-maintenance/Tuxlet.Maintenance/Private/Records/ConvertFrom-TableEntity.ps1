function ConvertFrom-TableEntity {
    <#
    .SYNOPSIS
        Copies a table entity into a contract record, dropping table metadata
        (PartitionKey, RowKey, ETag and Timestamp).
    #>
    [CmdletBinding()]
    [OutputType([hashtable])]
    param(
        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Entity
    )

    $record = @{}
    foreach ($key in $Entity.Keys) {
        if ($key -in 'PartitionKey', 'RowKey', 'ETag', 'Timestamp') { continue }
        $record[$key] = $Entity[$key]
    }
    $record
}
