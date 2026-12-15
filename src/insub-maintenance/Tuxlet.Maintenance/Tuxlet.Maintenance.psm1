$script:SchemaRoot = Join-Path $PSScriptRoot 'Schemas'
# Copies of runbooks/vm-scripts sent to VMs with Run Command; tests keep them byte-identical.
$script:VmScriptRoot = Join-Path $PSScriptRoot 'VmScripts'

foreach ($file in Get-ChildItem -Path (Join-Path $PSScriptRoot 'Private') -Filter '*.ps1' -Recurse -File) {
    . $file.FullName
}

$publicFiles = @(Get-ChildItem -Path (Join-Path $PSScriptRoot 'Public') -Filter '*.ps1' -File -ErrorAction SilentlyContinue)
foreach ($file in $publicFiles) {
    . $file.FullName
}

# Adapter factories are the only private functions exported; see Private/Adapters.
Export-ModuleMember -Function ([string[]]@($publicFiles.BaseName) + $script:AdapterFactoryCommands)
