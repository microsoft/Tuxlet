function Complete-VmRestart {
    <#
    .SYNOPSIS
        Verifies a VM after its restart was issued: waits for 'running', then re-assesses
        (data-model "rebooting" transitions). Never restarts the VM itself, so resume after a
        recorded RebootIssuedAt can call it directly.
    .OUTPUTS
        A partial vm-result hashtable: outcome, stage, reason, rebootStatus, verification and
        kernelUpdatesWithheld. The caller adds action and updatesApplied.
    #>
    [CmdletBinding()]
    [OutputType([hashtable])]
    param(
        [Parameter(Mandatory)]
        [object]$Adapter,

        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Vm,

        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Plan
    )

    $state = Wait-VmRunning -Adapter $Adapter -Vm $Vm
    if ($state -ne 'running') {
        return @{
            outcome      = 'failed'
            stage        = 'reboot'
            reason       = "observed state: $state"
            rebootStatus = 'failed'
            verification = 'powerState'
        }
    }

    try {
        $assessment = $Adapter.AssessPatches($Vm)
    }
    catch {
        $assessment = $null
    }
    $after = Get-VmOutcome -Assessment $assessment -Plan $Plan -PowerState 'running'
    $result = @{
        rebootStatus          = 'rebooted'
        kernelUpdatesWithheld = [int]$after['KernelUpdatesWithheld']
    }
    switch ($after['Outcome']) {
        'unverified' {
            $result['outcome'] = 'unverified'
            $result['stage'] = 'assess'
            $result['reason'] = 'assessment failed after reboot'
            $result['verification'] = 'powerState'
        }
        'failed' {
            $result['outcome'] = 'failed'
            $result['stage'] = 'verify'
            $result['reason'] = $after['Reason']
            $result['verification'] = 'assessment'
        }
        'rebootRequired' {
            $result['outcome'] = 'failed'
            $result['stage'] = 'verify'
            $result['reason'] = 'reboot still pending after restart'
            $result['verification'] = 'assessment'
        }
        default {
            $result['outcome'] = 'succeeded'
            $result['stage'] = $null
            $result['reason'] = 'rebooted and verified'
            $result['verification'] = 'assessment'
        }
    }
    $result
}
