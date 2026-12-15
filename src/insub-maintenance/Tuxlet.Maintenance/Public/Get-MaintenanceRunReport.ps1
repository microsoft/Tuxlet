function Get-MaintenanceRunReport {
    <#
    .SYNOPSIS
        Returns one run's run-level records and every VM result, so an administrator can answer
        "did it run, what happened, why" (FR-015, FR-020). Read-only: it uses only TableGet and
        TableQuery.
    .DESCRIPTION
        Without -RunId the report is for the health row's lastRunId. Internal rows (progress
        markers) are not returned.
    .PARAMETER AdapterFactory
        @{ ModulePath; Command; Arguments }, as for Invoke-MaintenanceRun.
    .PARAMETER Adapter
        An adapter object implementing the maintenance adapter contract.
    .PARAMETER RunId
        The run ID '{subscriptionId}:{yyyyMMddTHHmmZ}'. Defaults to the latest run.
    .OUTPUTS
        @{ RunId; Run; Records = @{ run; trust; missed; skipped }; VmResults = @() }, where Run is
        the 'run' row, or the terminal record when the run never started. $null when there is
        no run to report.
    #>
    [CmdletBinding(DefaultParameterSetName = 'Factory')]
    [OutputType([hashtable])]
    param(
        [Parameter(Mandatory, ParameterSetName = 'Factory')]
        [System.Collections.IDictionary]$AdapterFactory,

        [Parameter(Mandatory, ParameterSetName = 'Adapter')]
        [object]$Adapter,

        [string]$RunId
    )

    if ($PSCmdlet.ParameterSetName -eq 'Factory') {
        $Adapter = New-AdapterFromFactory -Factory $AdapterFactory
    }
    else {
        Assert-MaintenanceAdapter -Adapter $Adapter
    }

    if (-not $RunId) {
        $health = $Adapter.TableGet('runs', 'health', 'subscription')
        if ($null -eq $health -or -not $health['lastRunId']) {
            return $null
        }
        $RunId = [string]$health['lastRunId']
    }

    $records = [ordered]@{}
    foreach ($row in @($Adapter.TableQuery('runs', $RunId) | Where-Object { $null -ne $_ })) {
        $kind = [string]$row['RowKey']
        if ($kind -in 'run', 'trust', 'missed', 'skipped') {
            $records[$kind] = ConvertFrom-TableEntity -Entity $row
        }
    }
    if ($records.Count -eq 0) {
        return $null
    }

    $run = $null
    foreach ($kind in 'run', 'trust', 'missed', 'skipped') {
        if ($records.Contains($kind)) {
            $run = $records[$kind]
            break
        }
    }
    $vmResults = @($Adapter.TableQuery('vmresults', $RunId) | Where-Object { $null -ne $_ } | ForEach-Object { ConvertFrom-TableEntity -Entity $_ })

    @{
        RunId     = $RunId
        Run       = $run
        Records   = $records
        VmResults = $vmResults
    }
}
