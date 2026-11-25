function Get-VmRowKey {
    <#
    .SYNOPSIS
        Returns the lowercase hex SHA-256 of the lowercased VM resource ID, a key-safe RowKey.
    #>
    [CmdletBinding()]
    [OutputType([string])]
    param(
        [Parameter(Mandatory)]
        [string]$VmId
    )

    $bytes = [System.Text.Encoding]::UTF8.GetBytes($VmId.ToLowerInvariant())
    [Convert]::ToHexString([System.Security.Cryptography.SHA256]::HashData($bytes)).ToLowerInvariant()
}
