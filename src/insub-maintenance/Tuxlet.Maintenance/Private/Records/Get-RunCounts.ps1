function Get-RunCounts {
    <#
    .SYNOPSIS
        Computes run counts from the run's 'vmresults' partition, not from memory, so a resumed
        run reports the whole run (research R9).
    #>
    [CmdletBinding()]
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseSingularNouns', '', Justification = 'Name fixed by tasks.md; returns one counts object.')]
    [OutputType([hashtable])]
    param(
        [Parameter(Mandatory)]
        [object]$Adapter,

        [Parameter(Mandatory)]
        [string]$RunId
    )

    $counts = [ordered]@{
        considered = 0
        succeeded  = 0
        rebootHeld = 0
        failed     = 0
        unverified = 0
        skipped    = 0
        notReached = 0
    }

    foreach ($row in @($Adapter.TableQuery('vmresults', $RunId) | Where-Object { $null -ne $_ })) {
        $counts.considered++
        $outcome = [string]$row['outcome']
        if ($counts.Contains($outcome)) {
            $counts[$outcome]++
        }
    }

    $result = @{}
    foreach ($key in $counts.Keys) { $result[$key] = $counts[$key] }
    $result
}
