function Invoke-VmMaintenance {
    <#
    .SYNOPSIS
        Patches one eligible VM and verifies it on the VM, following the data-model per-VM state
        machine up to 'assessing' (research R2, R3).
    .DESCRIPTION
        1. A pre-install assessment gives the in-scope pending count for updatesApplied.
        2. Marker 'install', then InstallPatches with the plan classes, the fixed kernel masks
           and perVmTimeoutMinutes.
           - A timeout is final: failed / install / "timed out".
           - Any other install error (or a 'Failed' status) still goes on to assess, because the
             install may have applied and only the response was lost. The VM is failed / install
             if that assessment fails or still shows in-scope updates pending.
        3. Marker 'assess', AssessPatches, then Get-VmOutcome.
        4. US1 placeholder: a pending reboot is held with sessionState 'unknown' (US4 replaces
           this with the session check and reboot).
    .PARAMETER RunContext
        Plain hashtable: RunId, ActingIdentity, PlanRepo, PlanRevision, TrustResult, TagOwner,
        TagDeployment. It holds no script blocks, so it can cross runspaces.
    .OUTPUTS
        A vm-result hashtable (not yet written).
    #>
    [CmdletBinding()]
    [OutputType([hashtable])]
    param(
        [Parameter(Mandatory)]
        [object]$Adapter,

        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Vm,

        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Plan,

        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$RunContext
    )

    $runId = [string]$RunContext['RunId']
    $vmId = [string]$Vm['Id']
    $classes = [string[]]@($Plan['updateClasses'])
    $timeout = if ($Plan['perVmTimeoutMinutes']) { [int]$Plan['perVmTimeoutMinutes'] } else { 45 }

    $assess = {
        try {
            $Adapter.AssessPatches($Vm)
        }
        catch {
            $null
        }
    }
    $finish = {
        param([System.Collections.IDictionary]$Result)
        $Result['action'] = 'patch'
        New-VmResultRecord -RunContext $RunContext -Vm $Vm -RecordedAt $Adapter.Now() -Result $Result
    }

    $before = Get-VmOutcome -Assessment (& $assess) -Plan $Plan -PowerState 'running'
    $pendingBefore = $before['PendingInScope']

    Set-ProgressMarker -Adapter $Adapter -RunId $runId -VmId $vmId -Stage 'install'
    $installError = $null
    try {
        $install = $Adapter.InstallPatches($Vm, $classes, [string[]]@(Get-KernelExcludeMask), $timeout)
        if ([string]$install['Status'] -ne 'Succeeded') {
            $installError = "install status $([string]$install['Status'])"
        }
    }
    catch {
        $exception = $_.Exception.GetBaseException()
        if ($exception -is [System.TimeoutException]) {
            return & $finish @{
                outcome      = 'failed'
                stage        = 'install'
                reason       = 'timed out'
                rebootStatus = 'unknown'
                verification = 'none'
            }
        }
        $installError = "install error: $($exception.Message)"
    }

    Set-ProgressMarker -Adapter $Adapter -RunId $runId -VmId $vmId -Stage 'assess'
    $after = Get-VmOutcome -Assessment (& $assess) -Plan $Plan -PowerState ([string]$Vm['PowerState'])

    if ($installError -and ($after['Outcome'] -eq 'unverified' -or $after['PendingInScope'] -gt 0)) {
        return & $finish @{
            outcome               = 'failed'
            stage                 = 'install'
            reason                = $installError
            kernelUpdatesWithheld = [int]$after['KernelUpdatesWithheld']
            rebootStatus          = 'unknown'
            verification          = if ($after['Outcome'] -eq 'unverified') { 'none' } else { 'assessment' }
        }
    }

    $applied = 0
    if ($null -ne $pendingBefore -and $null -ne $after['PendingInScope']) {
        $applied = [Math]::Max(0, [int]$pendingBefore - [int]$after['PendingInScope'])
    }
    $common = @{
        stage                 = $after['Stage']
        reason                = $after['Reason']
        updatesApplied        = $applied
        kernelUpdatesWithheld = [int]$after['KernelUpdatesWithheld']
    }

    switch ($after['Outcome']) {
        'unverified' {
            $common['outcome'] = 'unverified'
            $common['rebootStatus'] = 'unknown'
            $common['verification'] = 'none'
        }
        'failed' {
            $common['outcome'] = 'failed'
            $common['rebootStatus'] = if ($after['RebootPending']) { 'unknown' } else { 'notRequired' }
            $common['verification'] = 'assessment'
        }
        'rebootRequired' {
            # US1 placeholder until US4 (T041) adds the session check and reboot.
            $common['outcome'] = 'rebootHeld'
            $common['stage'] = 'sessionCheck'
            $common['reason'] = 'session check not implemented'
            $common['rebootStatus'] = 'held'
            $common['sessionState'] = 'unknown'
            $common['verification'] = 'assessment'
        }
        default {
            $common['outcome'] = 'succeeded'
            $common['rebootStatus'] = 'notRequired'
            $common['verification'] = 'assessment'
        }
    }
    & $finish $common
}
