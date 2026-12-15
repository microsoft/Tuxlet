function Test-ContractRecord {
    <#
    .SYNOPSIS
        Throws unless the record validates against the named contract schema.
    .DESCRIPTION
        Every contract write calls this first, so records are never written unvalidated. Pass the
        record without PartitionKey, RowKey or ETag: the schemas reject additional properties.
    #>
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [ValidateSet('maintenance-plan', 'digest-index', 'run-record', 'vm-result', 'health')]
        [string]$Name,

        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Record
    )

    $json = ConvertTo-Json -InputObject $Record -Depth 20 -Compress
    $result = Test-ContractJson -Name $Name -Json $json
    if (-not $result.Valid) {
        throw "Record does not match the '$Name' contract: $($result.Errors -join '; ')"
    }
}
