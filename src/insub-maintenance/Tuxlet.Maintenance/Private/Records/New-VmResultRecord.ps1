function New-VmResultRecord {
    <#
    .SYNOPSIS
        Builds a vm-result record with every FR-015 field. Values in -Result override the
        defaults. The reason is trimmed to the contract's 500 characters.
    .PARAMETER RunContext
        Plain hashtable: RunId, ActingIdentity, PlanRepo, PlanRevision, TrustResult, TagOwner,
        TagDeployment.
    .PARAMETER Vm
        The VM hashtable from GetVms(); its tags supply ownerId and deploymentId.
    #>
    [CmdletBinding()]
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Builds an in-memory record only.')]
    [OutputType([hashtable])]
    param(
        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$RunContext,

        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Vm,

        [Parameter(Mandatory)]
        [DateTimeOffset]$RecordedAt,

        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Result
    )

    $ownerTag = if ($RunContext['TagOwner']) { [string]$RunContext['TagOwner'] } else { 'tuxlet-owner' }
    $deploymentTag = if ($RunContext['TagDeployment']) { [string]$RunContext['TagDeployment'] } else { 'tuxlet-deployment' }

    $record = @{
        schemaVersion         = 1
        runId                 = [string]$RunContext['RunId']
        recordedAt            = ConvertTo-RecordTime -Value $RecordedAt
        actingIdentity        = [string]$RunContext['ActingIdentity']
        planRepo              = $RunContext['PlanRepo']
        planRevision          = $RunContext['PlanRevision']
        trustResult           = 'trusted'
        vmId                  = [string]$Vm['Id']
        ownerId               = Get-TagValue -Tags $Vm['Tags'] -Name $ownerTag
        deploymentId          = Get-TagValue -Tags $Vm['Tags'] -Name $deploymentTag
        action                = 'none'
        outcome               = $null
        stage                 = $null
        reason                = $null
        updatesApplied        = 0
        kernelUpdatesWithheld = 0
        rebootStatus          = 'notRequired'
        sessionState          = 'notChecked'
        verification          = 'none'
    }
    foreach ($key in $Result.Keys) {
        $record[$key] = $Result[$key]
    }

    $reason = ConvertTo-RedactedText -Text ([string]$record['reason'])
    if ([string]::IsNullOrWhiteSpace($reason)) {
        $reason = [string]$record['outcome']
    }
    if ($reason.Length -gt 500) {
        $reason = $reason.Substring(0, 497) + '...'
    }
    $record['reason'] = $reason
    $record
}
