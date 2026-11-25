function ConvertTo-RecordTime {
    <#
    .SYNOPSIS
        Formats a point in time as a UTC ISO 8601 string for records and internal rows.
    #>
    [CmdletBinding()]
    [OutputType([string])]
    param(
        [Parameter(Mandatory)]
        [DateTimeOffset]$Value
    )

    $Value.UtcDateTime.ToString("yyyy-MM-dd'T'HH:mm:ss.fffffff'Z'", [System.Globalization.CultureInfo]::InvariantCulture)
}
