function Get-VmEligibility {
    <#
    .SYNOPSIS
        Decides whether a VM candidate may be patched (FR-007). The first matching rule wins.
    .DESCRIPTION
        Rules, in order:
        1. 'disabled': the subscription or VM tag 'tuxlet-maintenance' is 'disabled'.
        2. 'disabled:settingInvalid': that tag has a value other than 'enabled' or 'disabled' at
           either scope (FR-009 treats it as disabled).
        3. 'notRunning': the listed power state is not 'running'.
        4. 'unowned': the owner tag is empty, or the deployment tag is not Config.DeploymentId.
        5. 'ineligible:notTargeted': plan.targets.deploymentIds is present and lacks the VM's
           deployment.
        6. 'ineligible:unsupportedOs': no plan.supportedOs entry matches the image reference.
        7. 'ineligible:setupIncomplete': the setup-state tag is not exactly 'ready'.
        8. 'ineligible:platformAutoPatching': patchMode is 'AutomaticByPlatform' (research R13).
    .PARAMETER Config
        Administrator settings. Uses DeploymentId, TagOwner, TagDeployment and TagSetupState; the
        tag names default to 'tuxlet-owner', 'tuxlet-deployment' and 'tuxlet-setup-state'.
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

    $setupTag = if ($Config['TagSetupState']) { [string]$Config['TagSetupState'] } else { 'tuxlet-setup-state' }

    $settings = @((Get-EnablementSetting -Tags $SubscriptionTags), (Get-EnablementSetting -Tags $tags))
    if ($settings -contains 'disabled') {
        return & $skip 'disabled'
    }
    if ($settings -contains 'invalid') {
        return & $skip 'disabled:settingInvalid'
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

    $setup = Get-TagValue -Tags $tags -Name $setupTag
    if ($setup -cne 'ready') {
        return & $skip 'ineligible:setupIncomplete'
    }

    if ([string]$Vm['PatchMode'] -eq 'AutomaticByPlatform') {
        return & $skip 'ineligible:platformAutoPatching'
    }

    @{ Eligible = $true; Reason = $null }
}
