function Get-EffectiveWindow {
    <#
    .SYNOPSIS
        Chooses the administrator window when it is valid, otherwise the plan's default window.
    .PARAMETER AdminTag
        The value of the subscription tag 'tuxlet-maintenance-window', or $null when absent. A
        present but empty value is invalid.
    .OUTPUTS
        @{ Window; Source = 'admin'|'default'; SettingStatus = 'valid'|'invalid'|'absent' }
    #>
    [CmdletBinding()]
    [OutputType([hashtable])]
    param(
        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Plan,

        [AllowNull()]
        [object]$AdminTag
    )

    if ($null -eq $AdminTag) {
        return @{ Window = $Plan['defaultWindow']; Source = 'default'; SettingStatus = 'absent' }
    }

    $window = ConvertFrom-WindowSetting -Value ([string]$AdminTag)
    # A weekly window cannot meet a maximum interval shorter than 7 days.
    if ($null -eq $window -or [int]$Plan['maxIntervalDays'] -lt 7) {
        return @{ Window = $Plan['defaultWindow']; Source = 'default'; SettingStatus = 'invalid' }
    }

    @{ Window = $window; Source = 'admin'; SettingStatus = 'valid' }
}
