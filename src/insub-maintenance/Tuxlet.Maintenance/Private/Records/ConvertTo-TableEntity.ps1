function ConvertTo-TableEntity {
    <#
    .SYNOPSIS
        Copies a record into a new table entity hashtable with PartitionKey and RowKey.
    #>
    [CmdletBinding()]
    [OutputType([hashtable])]
    param(
        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Record,

        [Parameter(Mandatory)]
        [string]$PartitionKey,

        [Parameter(Mandatory)]
        [string]$RowKey
    )

    $entity = @{}
    foreach ($key in $Record.Keys) {
        $entity[$key] = $Record[$key]
    }
    $entity['PartitionKey'] = $PartitionKey
    $entity['RowKey'] = $RowKey
    $entity
}
