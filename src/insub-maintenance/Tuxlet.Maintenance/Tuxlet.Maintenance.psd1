@{
    RootModule           = 'Tuxlet.Maintenance.psm1'
    ModuleVersion        = '0.1.0'
    GUID                 = '6f0c2a4e-3b7d-4f51-9a8e-2d1c5b7e9f30'
    Author               = 'Microsoft'
    CompanyName          = 'Microsoft'
    Copyright            = '(c) 2026 Microsoft. MIT License.'
    Description          = 'In-subscription Linux maintenance operator for Tuxlet developer VMs (experiment).'
    PowerShellVersion    = '7.4'
    CompatiblePSEditions = @('Core')
    # Az modules are imported lazily by the Azure adapter only, so none are required here.
    RequiredModules      = @()
    # The Public functions planned in tasks.md (T026, T045). Names that do not exist yet are ignored on import.
    FunctionsToExport    = @(
        'Invoke-MaintenanceRun'
        'Get-MaintenanceHealth'
        'Get-MaintenanceRunReport'
        'New-AzureAdapter'
    )
    CmdletsToExport      = @()
    VariablesToExport    = @()
    AliasesToExport      = @()
    PrivateData          = @{
        PSData = @{
            Tags = @('Tuxlet', 'Maintenance', 'Linux', 'Azure')
        }
    }
}
