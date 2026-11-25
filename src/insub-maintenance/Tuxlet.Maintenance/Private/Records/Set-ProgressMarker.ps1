function Set-ProgressMarker {
    <#
    .SYNOPSIS
        Upserts the per-VM progress marker (table 'runs', PK = runId, RK = 'progress:<hash>').
        This is an internal row and is not schema-validated.
    #>
    [CmdletBinding()]
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Unattended operator; internal working state.')]
    param(
        [Parameter(Mandatory)]
        [object]$Adapter,

        [Parameter(Mandatory)]
        [string]$RunId,

        [Parameter(Mandatory)]
        [string]$VmId,

        [Parameter(Mandatory)]
        [ValidateNotNullOrEmpty()]
        [string]$Stage,

        [Nullable[DateTimeOffset]]$RebootIssuedAt
    )

    $entity = @{
        PartitionKey   = $RunId
        RowKey         = 'progress:' + (Get-VmRowKey -VmId $VmId)
        Stage          = $Stage
        RebootIssuedAt = if ($null -ne $RebootIssuedAt) { ConvertTo-RecordTime -Value $RebootIssuedAt } else { $null }
    }
    $null = $Adapter.TableUpsert('runs', $entity)
}
