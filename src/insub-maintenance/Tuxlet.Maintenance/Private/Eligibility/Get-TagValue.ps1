function Get-TagValue {
    <#
    .SYNOPSIS
        Returns a tag value by case-insensitive name, or $null when the tag is absent. Azure tag
        names are case-insensitive, but the dictionaries returned by adapters may not be.
    #>
    [CmdletBinding()]
    [OutputType([string])]
    param(
        [AllowNull()]
        [System.Collections.IDictionary]$Tags,

        [Parameter(Mandatory)]
        [string]$Name
    )

    if ($null -eq $Tags) {
        return $null
    }
    foreach ($key in @($Tags.Keys)) {
        if ([string]::Equals([string]$key, $Name, [System.StringComparison]::OrdinalIgnoreCase)) {
            if ($null -eq $Tags[$key]) {
                return $null
            }
            return [string]$Tags[$key]
        }
    }
    $null
}
