function Get-WindowOccurrence {
    <#
    .SYNOPSIS
        Returns the window occurrence that contains Now: the most recent window start that is
        <= Now and has start + duration > Now.
    .PARAMETER Window
        @{ dayOfWeek; startUtc; durationHours }, from the plan or ConvertFrom-WindowSetting.
    .OUTPUTS
        @{ Start = [DateTimeOffset]; End = [DateTimeOffset] } in UTC, or $null when Now is
        outside every occurrence.
    #>
    [CmdletBinding()]
    [OutputType([hashtable])]
    param(
        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Window,

        [Parameter(Mandatory)]
        [DateTimeOffset]$Now
    )

    $days = @{ Sun = 0; Mon = 1; Tue = 2; Wed = 3; Thu = 4; Fri = 5; Sat = 6 }
    $targetDay = $days[[string]$Window['dayOfWeek']]
    if ($null -eq $targetDay) {
        throw "Invalid window dayOfWeek '$($Window['dayOfWeek'])'."
    }
    $time = [TimeSpan]::ParseExact([string]$Window['startUtc'], 'hh\:mm', [System.Globalization.CultureInfo]::InvariantCulture)
    $duration = [TimeSpan]::FromHours([int]$Window['durationHours'])

    $nowUtc = $Now.ToUniversalTime()
    $daysBack = ([int]$nowUtc.DayOfWeek - $targetDay + 7) % 7
    $start = [DateTimeOffset]::new($nowUtc.Date, [TimeSpan]::Zero).AddDays(-$daysBack).Add($time)
    if ($start -gt $nowUtc) {
        $start = $start.AddDays(-7)
    }
    $end = $start.Add($duration)

    if ($end -le $nowUtc) {
        return $null
    }
    @{ Start = $start; End = $end }
}
