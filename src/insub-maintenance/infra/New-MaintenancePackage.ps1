#Requires -Version 7.4
<#
.SYNOPSIS
    Builds a repeatable, Automation-importable Tuxlet.Maintenance ZIP from this checkout.
.DESCRIPTION
    Preserves all module files under the required Tuxlet.Maintenance folder. Entry ordering,
    timestamps and attributes are fixed; uncompressed entries avoid compressor-version drift.
    Publish the ZIP and runbook at immutable HTTPS URLs only after deployment is authorized.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [string]$OutputPath
)

$ErrorActionPreference = 'Stop'
$moduleRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\Tuxlet.Maintenance'))
$destination = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputPath)
$files = [IO.Directory]::GetFiles($moduleRoot, '*', [IO.SearchOption]::AllDirectories)
[Array]::Sort($files, [StringComparer]::Ordinal)

$stream = [IO.File]::Open($destination, [IO.FileMode]::CreateNew)
try {
    $archive = [IO.Compression.ZipArchive]::new($stream, [IO.Compression.ZipArchiveMode]::Create, $true)
    try {
        foreach ($file in $files) {
            $relative = [IO.Path]::GetRelativePath($moduleRoot, $file).Replace('\', '/')
            $entry = $archive.CreateEntry("Tuxlet.Maintenance/$relative", [IO.Compression.CompressionLevel]::NoCompression)
            $entry.LastWriteTime = [DateTimeOffset]::new(1980, 1, 1, 0, 0, 0, [TimeSpan]::Zero)
            $entry.ExternalAttributes = 0
            $inputStream = [IO.File]::OpenRead($file)
            $outputStream = $entry.Open()
            try {
                $inputStream.CopyTo($outputStream)
            }
            finally {
                $outputStream.Dispose()
                $inputStream.Dispose()
            }
        }
    }
    finally {
        $archive.Dispose()
    }
}
finally {
    $stream.Dispose()
}

Get-FileHash -LiteralPath $destination -Algorithm SHA256
