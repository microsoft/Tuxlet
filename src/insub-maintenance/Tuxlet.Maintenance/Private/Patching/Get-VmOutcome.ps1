function Get-VmOutcome {
    <#
    .SYNOPSIS
        Classifies a post-install assessment (research R3). Pure; makes no calls.
    .PARAMETER Assessment
        The AssessPatches result, or $null when the assessment threw.
    .OUTPUTS
        @{ Outcome; Stage; Reason; KernelUpdatesWithheld; RebootPending; PendingInScope }
        Outcome is 'succeeded', 'failed', 'unverified' or 'rebootRequired'. 'rebootRequired' is
        an intermediate value meaning "verified except for the pending reboot"; the caller turns
        it into a final outcome and never records it.
    #>
    [CmdletBinding()]
    [OutputType([hashtable])]
    param(
        [AllowNull()]
        [System.Collections.IDictionary]$Assessment,

        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Plan,

        [AllowNull()]
        [string]$PowerState
    )

    $result = @{
        Outcome               = $null
        Stage                 = $null
        Reason                = $null
        KernelUpdatesWithheld = 0
        RebootPending         = $false
        PendingInScope        = $null
    }

    if ($null -eq $Assessment -or [string]$Assessment['Status'] -ne 'Succeeded') {
        $result['Outcome'] = 'unverified'
        $result['Stage'] = 'assess'
        $result['Reason'] = 'assessment failed'
        return $result
    }

    $classes = @($Plan['updateClasses'])
    $kernel = 0
    $pending = 0
    foreach ($patch in @($Assessment['AvailablePatches'] | Where-Object { $null -ne $_ })) {
        if (Test-IsKernelPackage -Name ([string]$patch['Name'])) {
            $kernel++
        }
        elseif (@(@($patch['Classification']) | Where-Object { [string]$_ -in $classes }).Count -gt 0) {
            $pending++
        }
    }
    $result['KernelUpdatesWithheld'] = $kernel
    $result['PendingInScope'] = $pending
    $result['RebootPending'] = [bool]$Assessment['RebootPending']

    if ($pending -gt 0) {
        $result['Outcome'] = 'failed'
        $result['Stage'] = 'verify'
        $result['Reason'] = 'updates still pending'
    }
    elseif ($PowerState -ne 'running') {
        $result['Outcome'] = 'failed'
        $result['Stage'] = 'verify'
        $result['Reason'] = "observed state: $PowerState"
    }
    elseif ($result['RebootPending']) {
        $result['Outcome'] = 'rebootRequired'
        $result['Reason'] = 'reboot required'
    }
    else {
        $result['Outcome'] = 'succeeded'
        $result['Reason'] = 'updates applied and verified'
    }
    $result
}
