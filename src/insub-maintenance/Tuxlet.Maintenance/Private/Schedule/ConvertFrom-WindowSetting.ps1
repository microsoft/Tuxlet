function ConvertFrom-WindowSetting {
    <#
    .SYNOPSIS
        Parses the administrator window tag '<Day> <HH:mm> <N>h UTC'.
    .OUTPUTS
        @{ dayOfWeek; startUtc; durationHours }, the same shape as the plan's defaultWindow, or
        $null when the value does not parse. Day is Sun-Sat and N is 1-8, matched exactly.
    #>
    [CmdletBinding()]
    [OutputType([hashtable])]
    param(
        [Parameter(Mandatory)]
        [AllowNull()]
        [AllowEmptyString()]
        [string]$Value
    )

    if ($Value -cnotmatch '^(Sun|Mon|Tue|Wed|Thu|Fri|Sat) (([01][0-9]|2[0-3]):[0-5][0-9]) ([1-8])h UTC$') {
        return $null
    }

    @{
        dayOfWeek     = $Matches[1]
        startUtc      = $Matches[2]
        durationHours = [int]$Matches[4]
    }
}
