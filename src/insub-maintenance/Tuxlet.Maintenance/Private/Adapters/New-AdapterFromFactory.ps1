function New-AdapterFromFactory {
    <#
    .SYNOPSIS
        Builds a maintenance adapter from a factory hashtable @{ ModulePath; Command; Arguments }
        (research R10).
    .DESCRIPTION
        The factory is plain data, so it can cross into ForEach-Object -Parallel runspaces where
        script methods and script blocks cannot. Import-Module without -Force reuses a module
        that is already loaded from the same path, so state held by that module is preserved.
    #>
    [CmdletBinding()]
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Builds an in-memory adapter only.')]
    param(
        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Factory
    )

    foreach ($key in 'ModulePath', 'Command') {
        if ([string]::IsNullOrWhiteSpace([string]$Factory[$key])) {
            throw "AdapterFactory is missing '$key'."
        }
    }
    $path = (Resolve-Path -LiteralPath ([string]$Factory['ModulePath']) -ErrorAction Stop).ProviderPath
    $arguments = @{}
    if ($Factory['Arguments'] -is [System.Collections.IDictionary]) {
        foreach ($key in $Factory['Arguments'].Keys) { $arguments[[string]$key] = $Factory['Arguments'][$key] }
    }

    $module = @(Import-Module -Name $path -PassThru -ErrorAction Stop) | Where-Object { $_.ExportedCommands.ContainsKey([string]$Factory['Command']) } | Select-Object -First 1
    if ($null -eq $module) {
        throw "AdapterFactory command '$($Factory['Command'])' is not exported by '$path'."
    }
    $command = $module.ExportedCommands[[string]$Factory['Command']]
    $adapter = & $command @arguments
    Assert-MaintenanceAdapter -Adapter $adapter
    $adapter
}
