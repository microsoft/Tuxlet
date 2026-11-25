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
        5. Take the subscription lock; another live job returns $null with no record.
        6. Write one 'missed' record if the health row's nextDueBy passed before this window
           (Test-MissedRun), then insert the 'run' row. If storage is unavailable this throws
           before any VM work.
        7. Record skipped VMs, patch eligible VMs one at a time, then complete the run and
           release the lock.
        The health row is updated after every run-level record write (Update-HealthRow).
    .PARAMETER AdapterFactory
        @{ ModulePath; Command; Arguments }. Each runspace builds its own adapter from it.
    .PARAMETER Config
        Administrator settings (contracts/admin-settings.md): SubscriptionId, PlanRepo, PlanTag,
        PlanPath, DigestIndexPath, DeploymentId, and optionally TagOwner, TagDeployment and
        TagSetupState.
    .PARAMETER ThrottleLimit
        Number of VMs processed at once. Values above 1 are reserved for parallel processing
        (tasks.md T049); VMs are currently processed one at a time.
    .OUTPUTS
        The run record hashtable ('run' row when a run happened or was already completed, or the
        'trust' record on a trust failure), or $null when no run is due or another job owns it.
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

    if ([string]$Config['SubscriptionId'] -notmatch '^[0-9a-fA-F-]{36}$') {
        throw 'Config.SubscriptionId must be a subscription GUID.'
    }
    $subscriptionId = ([string]$Config['SubscriptionId']).ToLowerInvariant()
    Write-Verbose "Processing VMs with ThrottleLimit $ThrottleLimit (sequential until parallel processing is added)."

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
    if ($lock -in 'ActiveElsewhere', 'HeldByOther') {
        # HeldByOther gets its 'skipped' record with resume support (tasks.md T048).
        return $null
    }
    # 'TakenOver' resumes the run. The resume rules (recorded plan revision, final rows and
    # progress markers) are added by tasks.md T048; until then it proceeds like 'Acquired'.

    $runRecord['runId'] = $runId
    $runRecord['windowSource'] = $effective['Source']
    $runRecord['windowSettingStatus'] = $effective['SettingStatus']
    if ((Get-EnablementSetting -Tags $subscriptionTags) -eq 'invalid') {
        # FR-009: every VM is skipped as disabled:settingInvalid; the run says why.
        $runRecord['statusReason'] = 'subscription maintenance setting invalid'
    }
    try {
        $null = Test-MissedRun -Adapter $adapter -SubscriptionId $subscriptionId -WindowStart $occurrence['Start'] -Record $runRecord -Plan $plan
        $runRow = New-RunRecord -Adapter $adapter -Record $runRecord
        $null = Update-HealthRow -Adapter $adapter -RunRecord $runRow -Plan $plan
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
        PlanRevision   = $trust['Revision']
        TrustResult    = 'trusted'
        TagOwner       = $Config['TagOwner']
        TagDeployment  = $Config['TagDeployment']
    }

    $eligible = [System.Collections.Generic.List[object]]::new()
    foreach ($vm in @($adapter.GetVms() | Where-Object { $null -ne $_ })) {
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

    foreach ($vm in $eligible) {
        if (-not (Update-RunLock -Adapter $adapter -HolderId $holderId -LeaseMinutes $leaseMinutes)) {
            Write-Warning "Run $runId lost its lock; no further VMs are started by this job."
            return $null
        }
        $result = Invoke-VmMaintenance -Adapter $adapter -Vm $vm -Plan $plan -RunContext $runContext
        $null = Add-VmResult -Adapter $adapter -Record $result
        if (-not (Update-RunLock -Adapter $adapter -HolderId $holderId -LeaseMinutes $leaseMinutes)) {
            Write-Warning "Run $runId lost its lock; no further VMs are started by this job."
            return $null
        }
    }

    $completed = Complete-RunRecord -Adapter $adapter -RunRecord $runRow
    $null = Exit-RunLock -Adapter $adapter -HolderId $holderId
    $completedRecord = ConvertFrom-TableEntity -Entity $completed
    $null = Update-HealthRow -Adapter $adapter -RunRecord $completedRecord -Plan $plan
    $completedRecord
}
