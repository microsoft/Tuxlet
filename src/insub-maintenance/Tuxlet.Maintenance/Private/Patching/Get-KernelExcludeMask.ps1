function Get-KernelExcludeMask {
    <#
    .SYNOPSIS
        Returns the fixed kernel package-name masks from research R4 (FR-012). The plan cannot
        change this list.
    #>
    [CmdletBinding()]
    [OutputType([string[]])]
    param()

    @(
        # Debian and Ubuntu.
        'linux-image-*'
        'linux-headers-*'
        'linux-modules-*'
        'linux-generic*'
        'linux-azure*'
        'linux-virtual*'
        'linux-tools-*'
        'linux-cloud-tools-*'
        'linux-signed-*'
        # RPM (Azure Linux).
        'kernel'
        'kernel-*'
    )
}

function Test-IsKernelPackage {
    <#
    .SYNOPSIS
        Returns true when the package name matches any kernel mask, case-insensitively.
    #>
    [CmdletBinding()]
    [OutputType([bool])]
    param(
        [Parameter(Mandatory)]
        [AllowEmptyString()]
        [string]$Name
    )

    foreach ($mask in @(Get-KernelExcludeMask)) {
        if ($Name -like $mask) {
            return $true
        }
    }
    $false
}
