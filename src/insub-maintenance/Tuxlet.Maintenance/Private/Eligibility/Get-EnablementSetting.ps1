function Get-EnablementSetting {
    <#
    .SYNOPSIS
        Reads the 'tuxlet-maintenance' tag of one scope (FR-009).
    .DESCRIPTION
        The value is trimmed and compared case-insensitively. Anything other than 'enabled' or
        'disabled', including an empty value, is 'invalid'; the caller treats that scope as
        disabled and reports the setting error.
    .OUTPUTS
        'absent', 'enabled', 'disabled' or 'invalid'.
    #>
    [CmdletBinding()]
    [OutputType([string])]
    param(
        [AllowNull()]
        [System.Collections.IDictionary]$Tags
    )

    $value = Get-TagValue -Tags $Tags -Name 'tuxlet-maintenance'
    if ($null -eq $value) {
        return 'absent'
    }
    switch ($value.Trim()) {
        'enabled' { return 'enabled' }
        'disabled' { return 'disabled' }
    }
    'invalid'
}
