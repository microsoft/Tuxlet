Describe 'Adapter boundary' {
    It 'keeps Az cmdlets, web cmdlets, the system clock and sleeping inside Private/Adapters' {
        $moduleRoot = Join-Path $PSScriptRoot '..\..\Tuxlet.Maintenance'
        $adapterRoot = (Resolve-Path (Join-Path $moduleRoot 'Private\Adapters')).Path
        $forbidden = '\b(Get|Set|New|Remove|Invoke|Start|Stop|Restart|Update|Connect|Search)-Az[A-Za-z]+\b|\bInvoke-RestMethod\b|\bInvoke-WebRequest\b|\bGet-Date\b|\bStart-Sleep\b|\[(System\.)?DateTime(Offset)?\]::(Utc)?Now\b'

        $violations = foreach ($file in Get-ChildItem $moduleRoot -Recurse -Include '*.ps1', '*.psm1') {
            if ($file.FullName.StartsWith($adapterRoot, [StringComparison]::OrdinalIgnoreCase)) { continue }
            Select-String -Path $file.FullName -Pattern $forbidden | ForEach-Object { "$($file.Name):$($_.LineNumber): $($_.Line.Trim())" }
        }

        $violations | Should -BeNullOrEmpty
    }
}
