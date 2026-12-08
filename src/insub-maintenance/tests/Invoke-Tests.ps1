#Requires -Version 7.4
<#
.SYNOPSIS
    Runs the Tuxlet.Maintenance Unit, Contract and Scenario Pester suites.
.DESCRIPTION
    Exits 1 if any test, block or container fails. RequireAllTests also rejects skipped tests.
#>
[CmdletBinding()]
param(
    [switch]$RequireAllTests
)

$ErrorActionPreference = 'Stop'

Import-Module Pester -MinimumVersion 5.2

$paths = foreach ($suite in 'Unit', 'Contract', 'Scenario') {
    $path = Join-Path $PSScriptRoot $suite
    if (Get-ChildItem -Path $path -Filter '*.Tests.ps1' -File -ErrorAction SilentlyContinue) {
        $path
    }
}

$configuration = New-PesterConfiguration
$configuration.Run.Path = [string[]]$paths
$configuration.Run.PassThru = $true
$configuration.Output.Verbosity = 'Detailed'

$result = Invoke-Pester -Configuration $configuration

$failed = $result.FailedCount + $result.FailedBlocksCount + $result.FailedContainersCount
if ($failed -gt 0 -or $result.TotalCount -eq 0 -or ($RequireAllTests -and $result.SkippedCount -gt 0)) {
    exit 1
}
exit 0
