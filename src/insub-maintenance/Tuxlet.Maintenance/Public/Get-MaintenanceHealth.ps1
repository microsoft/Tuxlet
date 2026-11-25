function Get-MaintenanceHealth {
    <#
    .SYNOPSIS
        Returns the passive health row with derived Missed and NeverRun flags (FR-020, research
        R12). Read-only: it uses only TableGet and the adapter clock.
    .DESCRIPTION
        Missed is $true exactly when now > nextDueBy, so a missed run is visible even when the
        service has stopped running. NeverRun is $true when no run has completed successfully.
        When no health row exists yet, every row field is $null and NeverRun is $true.
    .PARAMETER AdapterFactory
        @{ ModulePath; Command; Arguments }, as for Invoke-MaintenanceRun.
    .PARAMETER Adapter
        An adapter object implementing the maintenance adapter contract.
    .OUTPUTS
        A hashtable with the health-row fields plus Missed and NeverRun.
    #>
    [CmdletBinding(DefaultParameterSetName = 'Factory')]
    [OutputType([hashtable])]
    param(
        [Parameter(Mandatory, ParameterSetName = 'Factory')]
        [System.Collections.IDictionary]$AdapterFactory,

        [Parameter(Mandatory, ParameterSetName = 'Adapter')]
        [object]$Adapter
    )

    if ($PSCmdlet.ParameterSetName -eq 'Factory') {
        $Adapter = New-AdapterFromFactory -Factory $AdapterFactory
    }
    else {
        Assert-MaintenanceAdapter -Adapter $Adapter
    }

    $row = $Adapter.TableGet('runs', 'health', 'subscription')
    $health = @{
        schemaVersion            = $null
        updatedAt                = $null
        lastRunId                = $null
        lastRunStatus            = $null
        lastRunEndedAt           = $null
        lastSuccessfulRunEndedAt = $null
        planTrustStatus          = $null
        planRevision             = $null
        windowSettingStatus      = $null
        nextDueBy                = $null
    }
    if ($null -ne $row) {
        $record = ConvertFrom-TableEntity -Entity $row
        foreach ($key in $record.Keys) {
            $health[$key] = $record[$key]
        }
    }

    $dueBy = ConvertFrom-RecordTime -Value $health['nextDueBy']
    $health['Missed'] = $null -ne $dueBy -and [DateTimeOffset]$Adapter.Now() -gt $dueBy
    $health['NeverRun'] = $null -eq $health['lastSuccessfulRunEndedAt']
    $health
}
