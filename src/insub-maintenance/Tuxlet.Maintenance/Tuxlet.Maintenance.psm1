$script:SchemaRoot = Join-Path $PSScriptRoot 'Schemas'

foreach ($file in Get-ChildItem -Path (Join-Path $PSScriptRoot 'Private') -Filter '*.ps1' -Recurse -File) {
    . $file.FullName
}

$publicFiles = @(Get-ChildItem -Path (Join-Path $PSScriptRoot 'Public') -Filter '*.ps1' -File -ErrorAction SilentlyContinue)
foreach ($file in $publicFiles) {
    . $file.FullName
}

if ($publicFiles.Count -gt 0) {
    Export-ModuleMember -Function ([string[]]$publicFiles.BaseName)
}
else {
    Export-ModuleMember
}
