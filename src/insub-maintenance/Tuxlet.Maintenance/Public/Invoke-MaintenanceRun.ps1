function Invoke-MaintenanceRun {
    <#
    .SYNOPSIS
        Runs one maintenance tick: trust the plan, decide whether a run is due, then patch and
        audit every eligible VM in the subscription.
    .DESCRIPTION
        Called hourly by the Automation runbook. The order follows data-model "Run status
        transitions":
        1. Build the adapter from -AdapterFactory (research R10).
        2. Trust is evaluated first, on every tick. A trust failure writes one insert-only
           'trust' record and returns; it never lists VMs, takes the lock or touches the 'run'
           row.
        3. No window occurrence: return $null without writing anything.
        4. A completed 'run' row for this run ID: return it without writing anything.
        5. Take the subscription lock (Enter-RunLock):
           - ActiveElsewhere (another live job owns this run ID): return $null, no record;
           - HeldByOther (a live lease for another run ID): one insert-only 'skipped' run
             record, "previous run active";
           - Acquired or TakenOver: read the 'run' row again. Completed: release and return it.
             Present: resume (data-model "Resume rules") with the run's recorded plan
             revision, re-verified by Get-TrustedPlan -Revision (research R9).
        6. New run only: write one 'missed' record if the health row's nextDueBy passed before
           this window (Test-MissedRun), then insert the 'run' row. If storage is unavailable
           this throws before any VM work.
        7. Record skipped VMs (a resumed run skips VMs that already have a vmresults row),
           then process eligible VMs with Invoke-VmWorkItem: lease renewal, the window cutoff
           (notReached / "window ended" after windowEnd - perVmTimeoutMinutes, FR-023) and
           Invoke-VmMaintenance. Then complete the run and release the lock.
        The health row is updated after every run-level record write (Update-HealthRow).
        Errors that leave this function have tokens, JWTs and URL query strings removed (FR-016).
    .PARAMETER AdapterFactory
        @{ ModulePath; Command; Arguments }. Each runspace builds its own adapter from it.
    .PARAMETER Config
        Administrator settings (contracts/admin-settings.md): SubscriptionId, PlanRepo, PlanTag,
        PlanPath, DigestIndexPath, DeploymentId, and optionally TagOwner, TagDeployment and
        TagSetupState.
    .PARAMETER ThrottleLimit
        Number of VMs processed at once. Above 1, VMs run in ForEach-Object -Parallel runspaces;
        only plain data crosses $using: and each runspace builds its own adapter from
        -AdapterFactory (research R10). A worker error stops the run without releasing the lock,
        like a crash, so a later tick resumes it after the lease expires.
    .OUTPUTS
        The run record hashtable ('run' row when a run happened or was already completed, the
        'trust' record on a trust failure, or the 'skipped' record when another run holds the lock),
        or $null when no run is due, another job owns this run, or the lock was lost.
    #>
    [CmdletBinding()]
    [OutputType([hashtable])]
    param(
        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$AdapterFactory,

        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Config,

        [ValidateRange(1, 64)]
        [int]$ThrottleLimit = 1
    )

    # FR-016: an unexpected error leaves this function with credential-shaped text removed. An
    # error whose message needs no redaction is rethrown unchanged.
    trap {
        $message = $_.Exception.Message
        $redacted = ConvertTo-RedactedText -Text $message
        if ($redacted -ceq $message) { break }
        throw [System.InvalidOperationException]::new($redacted)
    }

    if ([string]$Config['SubscriptionId'] -notmatch '^[0-9a-fA-F-]{36}$') {
        throw 'Config.SubscriptionId must be a subscription GUID.'
    }
    $subscriptionId = ([string]$Config['SubscriptionId']).ToLowerInvariant()
    Write-Verbose "Processing VMs with ThrottleLimit $ThrottleLimit."

    $adapter = New-AdapterFromFactory -Factory $AdapterFactory
    $now = $adapter.Now()
    $holderId = [guid]::NewGuid().ToString()
    $identity = [string]$adapter.GetIdentity()

    $trust = Get-TrustedPlan -Adapter $adapter -Pin $Config
    $subscriptionTags = $adapter.GetSubscriptionTags()
    $adminTag = Get-TagValue -Tags $subscriptionTags -Name 'tuxlet-maintenance-window'

    $runRecord = @{
        schemaVersion  = 1
        runId          = $null
        startedAt      = ConvertTo-RecordTime -Value $now
        actingIdentity = $identity
        planRepo       = $Config['PlanRepo']
        planTag        = $Config['PlanTag']
        planRevision   = $trust['Revision']
        planDigest     = $trust['Digest']
        trustResult    = $trust['TrustResult']
        trustReason    = $trust['TrustReason']
    }

    if ($trust['TrustResult'] -ne 'trusted') {
        # data-model "Trust is evaluated first": the administrator window occurrence when the tag
        # parses (no maximum-interval check, the plan is not trusted), otherwise the UTC day.
        $adminWindow = if ($null -ne $adminTag) { ConvertFrom-WindowSetting -Value $adminTag } else { $null }
        $runRecord['windowSource'] = $null
        $runRecord['windowSettingStatus'] = if ($null -eq $adminTag) { 'absent' } elseif ($null -eq $adminWindow) { 'invalid' } else { $null }
        $start = $null
        if ($null -ne $adminWindow) {
            $runRecord['windowSource'] = 'admin'
            $occurrence = Get-WindowOccurrence -Window $adminWindow -Now $now
            if ($null -ne $occurrence) { $start = $occurrence['Start'] }
        }
        else {
            $start = [DateTimeOffset]::new($now.UtcDateTime.Date, [TimeSpan]::Zero)
        }

        $runRecord['status'] = if ($trust['TrustResult'] -eq 'unavailable') { 'unavailable' } else { 'rejected' }
        $runRecord['statusReason'] = "plan $($trust['TrustResult']): $($trust['TrustReason'])"
        $runRecord['endedAt'] = $runRecord['startedAt']
        if ($null -ne $start) {
            $runRecord['runId'] = Get-RunId -SubscriptionId $subscriptionId -Start $start
            if ((Add-TerminalRunRecord -Adapter $adapter -Kind trust -Record $runRecord) -eq 'Created') {
                $null = Update-HealthRow -Adapter $adapter -RunRecord $runRecord -Plan $null
            }
        }
        return $runRecord
    }

    $plan = $trust['Plan']
    $effective = Get-EffectiveWindow -Plan $plan -AdminTag $adminTag
    $occurrence = Get-WindowOccurrence -Window $effective['Window'] -Now $now
    if ($null -eq $occurrence) {
        return $null
    }
    $runId = Get-RunId -SubscriptionId $subscriptionId -Start $occurrence['Start']
    $existing = $adapter.TableGet('runs', $runId, 'run')
    if ($null -ne $existing -and [string]$existing['status'] -eq 'completed') {
        return ConvertFrom-TableEntity -Entity $existing
    }

    $leaseMinutes = [int]$plan['perVmTimeoutMinutes'] + 15
    $lock = Enter-RunLock -Adapter $adapter -RunId $runId -HolderId $holderId -LeaseMinutes $leaseMinutes
    if ($lock -eq 'ActiveElsewhere') {
        # Another live job owns this run ID; it writes the records (FR-003, analyze C1).
        return $null
    }

    $runRecord['runId'] = $runId
    $runRecord['windowSource'] = $effective['Source']
    $runRecord['windowSettingStatus'] = $effective['SettingStatus']
    if ($lock -eq 'HeldByOther') {
        # Edge "Overlapping runs": an earlier run still holds a live lease. This window's run is
        # recorded as skipped once (insert-only) and no VM is touched.
        $runRecord['status'] = 'skipped'
        $runRecord['statusReason'] = 'previous run active'
        $runRecord['endedAt'] = $runRecord['startedAt']
        if ((Add-TerminalRunRecord -Adapter $adapter -Kind skipped -Record $runRecord) -eq 'Created') {
            $null = Update-HealthRow -Adapter $adapter -RunRecord $runRecord -Plan $plan
        }
        return $runRecord
    }

    if ((Get-EnablementSetting -Tags $subscriptionTags) -eq 'invalid') {
        # FR-009: every VM is skipped as disabled:settingInvalid; the run says why.
        $runRecord['statusReason'] = 'subscription maintenance setting invalid'
    }
    $resume = $false
    $runRevision = $trust['Revision']
    try {
        # Re-read after taking the lock: the 'run' row may have been completed or created by a
        # job that held the lock between the first read and Enter-RunLock.
        $existing = $adapter.TableGet('runs', $runId, 'run')
        if ($null -ne $existing -and [string]$existing['status'] -eq 'completed') {
            $null = Exit-RunLock -Adapter $adapter -HolderId $holderId
            return ConvertFrom-TableEntity -Entity $existing
        }

        if ($null -ne $existing) {
            # Resume (research R9): the run keeps the plan revision it started with, even if the
            # tag moved since. The pinned revision must still pass every trust check.
            $runRevision = [string]$existing['planRevision']
            $pinned = Get-TrustedPlan -Adapter $adapter -Pin $Config -Revision $runRevision
            if ($pinned['TrustResult'] -ne 'trusted') {
                $null = Exit-RunLock -Adapter $adapter -HolderId $holderId
                Write-Warning "Run $runId cannot resume: plan revision $runRevision is $($pinned['TrustResult']) ($($pinned['TrustReason']))."
                return $null
            }
            $plan = $pinned['Plan']
            $runRow = $existing
            $resume = $true
        }
        else {
            $null = Test-MissedRun -Adapter $adapter -SubscriptionId $subscriptionId -WindowStart $occurrence['Start'] -Record $runRecord -Plan $plan
            $runRow = New-RunRecord -Adapter $adapter -Record $runRecord
            $null = Update-HealthRow -Adapter $adapter -RunRecord $runRow -Plan $plan
        }
    }
    catch {
        $failure = $_
        try {
            $null = Exit-RunLock -Adapter $adapter -HolderId $holderId
        }
        catch {
            Write-Verbose 'The run lock could not be released; its lease will expire.'
        }
        throw $failure
    }

    $runContext = @{
        RunId          = $runId
        ActingIdentity = $identity
        PlanRepo       = $Config['PlanRepo']
        PlanRevision   = $runRevision
        TrustResult    = 'trusted'
        TagOwner       = $Config['TagOwner']
        TagDeployment  = $Config['TagDeployment']
    }

    # Resume: VMs with a final vmresults row were finished by an earlier job.
    $final = [System.Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    if ($resume) {
        foreach ($row in @($adapter.TableQuery('vmresults', $runId) | Where-Object { $null -ne $_ })) {
            $null = $final.Add([string]$row['RowKey'])
        }
    }

    $eligible = [System.Collections.Generic.List[object]]::new()
    foreach ($vm in @($adapter.GetVms() | Where-Object { $null -ne $_ })) {
        if ($final.Contains((Get-VmRowKey -VmId ([string]$vm['Id'])))) {
            continue
        }
        $eligibility = Get-VmEligibility -Vm $vm -SubscriptionTags $subscriptionTags -Plan $plan -Config $Config
        if ($eligibility['Eligible']) {
            $eligible.Add($vm)
            continue
        }
        $skipped = New-VmResultRecord -RunContext $runContext -Vm $vm -RecordedAt $adapter.Now() -Result @{
            outcome = 'skipped'
            stage   = 'eligibility'
            reason  = $eligibility['Reason']
        }
        $null = Add-VmResult -Adapter $adapter -Record $skipped
    }

    # FR-023: no VM starts after windowEnd - perVmTimeoutMinutes.
    $workOptions = @{
        Cutoff       = $occurrence['End'].AddMinutes(-[int]$plan['perVmTimeoutMinutes'])
        HolderId     = $holderId
        LeaseMinutes = $leaseMinutes
        Resume       = $resume
    }
    $lockLost = $false
    if ($ThrottleLimit -le 1 -or $eligible.Count -le 1) {
        foreach ($vm in $eligible) {
            if ((Invoke-VmWorkItem -Adapter $adapter -Vm $vm -Plan $plan -RunContext $runContext @workOptions) -eq 'LockLost') {
                $lockLost = $true
                break
            }
        }
    }
    else {
        # research R10: only plain data crosses $using:. Each runspace imports the module by path
        # and builds its own adapter from the factory; script methods have runspace affinity.
        $modulePath = Join-Path $MyInvocation.MyCommand.Module.ModuleBase 'Tuxlet.Maintenance.psd1'
        $outcomes = @($eligible | ForEach-Object -ThrottleLimit $ThrottleLimit -Parallel {
                try {
                    $module = @(Import-Module -Name $using:modulePath -PassThru -ErrorAction Stop) |
                        Where-Object { $_.Name -eq 'Tuxlet.Maintenance' } | Select-Object -First 1
                    $status = & $module {
                        param($Factory, $Vm, $Plan, $RunContext, $Options)
                        $workerAdapter = New-AdapterFromFactory -Factory $Factory
                        Invoke-VmWorkItem -Adapter $workerAdapter -Vm $Vm -Plan $Plan -RunContext $RunContext @Options
                    } $using:AdapterFactory $_ $using:plan $using:runContext $using:workOptions
                    @{ Status = [string]$status; Error = $null }
                }
                catch {
                    @{ Status = 'Error'; Error = $_.Exception.GetBaseException().Message }
                }
            })
        $errors = @($outcomes | Where-Object { $_['Status'] -eq 'Error' })
        $lockLost = @($outcomes | Where-Object { $_['Status'] -eq 'LockLost' }).Count -gt 0
        if ($errors.Count -gt 0 -and -not $lockLost) {
            # Same as a sequential crash: the lock is left to expire and a later tick resumes.
            throw "Run $runId stopped: $($errors.Count) VM worker(s) failed. First error: $(ConvertTo-RedactedText -Text $errors[0]['Error'])"
        }
    }
    if ($lockLost) {
        Write-Warning "Run $runId lost its lock; no further VMs are started by this job."
        return $null
    }

    $completed = Complete-RunRecord -Adapter $adapter -RunRecord $runRow
    $null = Exit-RunLock -Adapter $adapter -HolderId $holderId
    $completedRecord = ConvertFrom-TableEntity -Entity $completed
    $null = Update-HealthRow -Adapter $adapter -RunRecord $completedRecord -Plan $plan
    $completedRecord
}
