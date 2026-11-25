function Invoke-VmMaintenance {
    <#
    .SYNOPSIS
        Patches one eligible VM, reboots it only when no session is open, and verifies it on the
        VM, following the data-model per-VM state machine (research R2, R3; FR-010, FR-011).
    .DESCRIPTION
        1. GetPowerState immediately before any change (T034). Not running gives skipped /
           notRunning; a deleted VM gives skipped / notRunning:deleted. Nothing is started.
        2. A pre-install assessment gives the in-scope pending count for updatesApplied. If it
           shows a pending reboot and no in-scope updates (a reboot held at an earlier run), the
           install is skipped and the flow goes straight to the session check.
        3. Marker 'install', then InstallPatches with the plan classes, the fixed kernel masks
           and perVmTimeoutMinutes.
           - A timeout is final: failed / install / "timed out".
           - Any other install error (or a 'Failed' status) still goes on to assess, because the
             install may have applied and only the response was lost. The VM is failed / install
             if that assessment fails or still shows in-scope updates pending.
           - A VM that is stopped or deleted after the install gives failed / install /
             "observed state: <state>".
        4. Marker 'assess', AssessPatches, then Get-VmOutcome.
        5. A pending reboot runs the session check. 'open' or 'unknown' holds the reboot. 'none'
           writes the RebootIssuedAt marker, then issues exactly one RestartVm, then
           Complete-VmRestart waits for 'running' and re-assesses.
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
        param([System.Collections.IDictionary]$Result, [string]$Action)
        $Result['action'] = $Action
        New-VmResultRecord -RunContext $RunContext -Vm $Vm -RecordedAt $Adapter.Now() -Result $Result
    }

    $live = Get-VmLiveState -Adapter $Adapter -Vm $Vm
    if ($live -ne 'running') {
        if ($live -eq 'unknown') {
            return & $finish @{
                outcome      = 'failed'
                stage        = 'eligibility'
                reason       = 'observed state: unknown'
                rebootStatus = 'unknown'
            } 'none'
        }
        return & $finish @{
            outcome = 'skipped'
            stage   = 'eligibility'
            reason  = if ($live -eq 'deleted') { 'notRunning:deleted' } else { 'notRunning' }
        } 'none'
    }

    $before = Get-VmOutcome -Assessment (& $assess) -Plan $Plan -PowerState 'running'
    $pendingBefore = $before['PendingInScope']
    $installed = -not ($before['Outcome'] -eq 'rebootRequired' -and $pendingBefore -eq 0)

    if ($installed) {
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
                } 'patch'
            }
            $installError = "install error: $($exception.Message)"
        }

        # An unreadable power state is left to the assessment rather than failing the VM here.
        $live = Get-VmLiveState -Adapter $Adapter -Vm $Vm
        if ($live -notin 'running', 'unknown') {
            return & $finish @{
                outcome      = 'failed'
                stage        = 'install'
                reason       = "observed state: $live"
                rebootStatus = 'unknown'
                verification = 'powerState'
            } 'patch'
        }

        Set-ProgressMarker -Adapter $Adapter -RunId $runId -VmId $vmId -Stage 'assess'
        $after = Get-VmOutcome -Assessment (& $assess) -Plan $Plan -PowerState 'running'

        if ($installError -and ($after['Outcome'] -eq 'unverified' -or $after['PendingInScope'] -gt 0)) {
            return & $finish @{
                outcome               = 'failed'
                stage                 = 'install'
                reason                = $installError
                kernelUpdatesWithheld = [int]$after['KernelUpdatesWithheld']
                rebootStatus          = 'unknown'
                verification          = if ($after['Outcome'] -eq 'unverified') { 'none' } else { 'assessment' }
            } 'patch'
        }
    }
    else {
        $after = $before
    }

    $applied = 0
    if ($installed -and $null -ne $pendingBefore -and $null -ne $after['PendingInScope']) {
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
            return & $finish $common 'patch'
        }
        'failed' {
            $common['outcome'] = 'failed'
            $common['rebootStatus'] = if ($after['RebootPending']) { 'unknown' } else { 'notRequired' }
            $common['verification'] = 'assessment'
            return & $finish $common 'patch'
        }
        'succeeded' {
            $common['outcome'] = 'succeeded'
            $common['rebootStatus'] = 'notRequired'
            $common['verification'] = 'assessment'
            return & $finish $common 'patch'
        }
    }

    # rebootRequired: FR-010 holds the reboot unless the session check proves no session is open.
    $session = Get-SessionState -Adapter $Adapter -Vm $Vm
    if ($session -ne 'none') {
        $common['outcome'] = 'rebootHeld'
        $common['stage'] = 'sessionCheck'
        $common['reason'] = if ($session -eq 'open') { 'interactive session open' } else { 'session state unknown' }
        $common['rebootStatus'] = 'held'
        $common['sessionState'] = $session
        $common['verification'] = 'assessment'
        return & $finish $common $(if ($installed) { 'patch' } else { 'none' })
    }

    $rebootAction = if ($applied -eq 0) { 'rebootOnly' } else { 'patchAndReboot' }
    Set-ProgressMarker -Adapter $Adapter -RunId $runId -VmId $vmId -Stage 'reboot' -RebootIssuedAt $Adapter.Now()
    try {
        $null = $Adapter.RestartVm($Vm)
    }
    catch {
        $common['outcome'] = 'failed'
        $common['stage'] = 'reboot'
        $common['reason'] = "restart error: $($_.Exception.GetBaseException().Message)"
        $common['rebootStatus'] = 'unknown'
        $common['sessionState'] = 'none'
        $common['verification'] = 'none'
        return & $finish $common $rebootAction
    }

    $verified = Complete-VmRestart -Adapter $Adapter -Vm $Vm -Plan $Plan
    foreach ($key in $verified.Keys) {
        $common[$key] = $verified[$key]
    }
    $common['sessionState'] = 'none'
    & $finish $common $rebootAction
}
