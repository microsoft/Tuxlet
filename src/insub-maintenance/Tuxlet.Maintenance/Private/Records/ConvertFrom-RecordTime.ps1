function ConvertFrom-RecordTime {
    <#
    .SYNOPSIS
        Parses a record time (ConvertTo-RecordTime format) back to a UTC DateTimeOffset.
        Returns $null for a null or empty value.
    #>
    [CmdletBinding()]
    [OutputType([Nullable[DateTimeOffset]])]
    param(
        [AllowNull()]
        [object]$Value
    )

    if ($null -eq $Value -or ($Value -is [string] -and [string]::IsNullOrWhiteSpace($Value))) {
        return $null
    }
    if ($Value -is [DateTimeOffset] -or $Value -is [datetime]) {
        return ([DateTimeOffset]$Value).ToUniversalTime()
    }
    [DateTimeOffset]::Parse([string]$Value, [System.Globalization.CultureInfo]::InvariantCulture,
        [System.Globalization.DateTimeStyles]::AssumeUniversal).ToUniversalTime()
}
