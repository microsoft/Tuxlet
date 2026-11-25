function Get-VmEligibility {
    <#
    .SYNOPSIS
        Decides whether a VM candidate may be patched (FR-007). The first matching rule wins.
    .DESCRIPTION
        US1 rules, in order:
        1. 'disabled': the subscription or VM tag 'tuxlet-maintenance' is 'disabled'.
        2. 'notRunning': the power state is not 'running'.
        3. 'unowned': the owner tag is empty, or the deployment tag is not Config.DeploymentId.
        4. 'ineligible:notTargeted': plan.targets.deploymentIds is present and lacks the VM's
           deployment.
        5. 'ineligible:unsupportedOs': no plan.supportedOs entry matches the image reference.
    .PARAMETER Config
        Administrator settings. Uses DeploymentId, TagOwner and TagDeployment; the tag names
        default to 'tuxlet-owner' and 'tuxlet-deployment'.
    .OUTPUTS
        @{ Eligible = [bool]; Reason = $null | <skip reason> }
    #>
    [CmdletBinding()]
    [OutputType([hashtable])]
    param(
        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Vm,

        [AllowNull()]
        [System.Collections.IDictionary]$SubscriptionTags,

        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Plan,

        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Config
    )

    $skip = { param([string]$Reason) @{ Eligible = $false; Reason = $Reason } }
    $tags = $Vm['Tags']
    $ownerTag = if ($Config['TagOwner']) { [string]$Config['TagOwner'] } else { 'tuxlet-owner' }
    $deploymentTag = if ($Config['TagDeployment']) { [string]$Config['TagDeployment'] } else { 'tuxlet-deployment' }

    foreach ($scope in $SubscriptionTags, $tags) {
        $setting = Get-TagValue -Tags $scope -Name 'tuxlet-maintenance'
        if ($null -ne $setting -and $setting.Trim() -eq 'disabled') {
            return & $skip 'disabled'
        }
    }

    if ([string]$Vm['PowerState'] -ne 'running') {
        return & $skip 'notRunning'
    }

    $owner = Get-TagValue -Tags $tags -Name $ownerTag
    $deployment = Get-TagValue -Tags $tags -Name $deploymentTag
    if ([string]::IsNullOrWhiteSpace($owner) -or [string]::IsNullOrWhiteSpace($deployment) -or
        $deployment -cne [string]$Config['DeploymentId']) {
        return & $skip 'unowned'
    }

    $targets = $Plan['targets']
    if ($targets -is [System.Collections.IDictionary] -and $targets.Contains('deploymentIds') -and
        $deployment -cnotin @($targets['deploymentIds'])) {
        return & $skip 'ineligible:notTargeted'
    }

    $image = $Vm['ImageReference']
    $supported = $false
    if ($image -is [System.Collections.IDictionary]) {
        foreach ($os in @($Plan['supportedOs'])) {
            if ([string]$image['Publisher'] -eq [string]$os['publisher'] -and
                [string]$image['Offer'] -eq [string]$os['offer'] -and
                [string]$image['Sku'] -like [string]$os['skuPattern']) {
                $supported = $true
                break
            }
        }
    }
    if (-not $supported) {
        return & $skip 'ineligible:unsupportedOs'
    }

    @{ Eligible = $true; Reason = $null }
}
