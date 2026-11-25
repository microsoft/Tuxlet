function Set-ProgressMarker {
    <#
    .SYNOPSIS
        Upserts the per-VM progress marker (table 'runs', PK = runId, RK = 'progress:<hash>').
        This is an internal row and is not schema-validated.
    .DESCRIPTION
        Besides Stage and RebootIssuedAt, the marker keeps what a resumed run needs to write an
        accurate result without repeating work (data-model "Resume rules"):
        - PendingInScopeBefore: in-scope updates pending before the first install, for
          updatesApplied;
        - UpdatesApplied and Action: written with the reboot marker, because after the restart
          the pre-install count can no longer be observed.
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

        [Nullable[DateTimeOffset]]$RebootIssuedAt,

        [Nullable[int]]$PendingInScopeBefore,

        [Nullable[int]]$UpdatesApplied,

        [string]$Action
    )

    $entity = @{
        PartitionKey   = $RunId
        RowKey         = 'progress:' + (Get-VmRowKey -VmId $VmId)
        Stage          = $Stage
        RebootIssuedAt = if ($null -ne $RebootIssuedAt) { ConvertTo-RecordTime -Value $RebootIssuedAt } else { $null }
    }
    if ($null -ne $PendingInScopeBefore) { $entity['PendingInScopeBefore'] = [int]$PendingInScopeBefore }
    if ($null -ne $UpdatesApplied) { $entity['UpdatesApplied'] = [int]$UpdatesApplied }
    if ($Action) { $entity['Action'] = $Action }
    $null = $Adapter.TableUpsert('runs', $entity)
}
