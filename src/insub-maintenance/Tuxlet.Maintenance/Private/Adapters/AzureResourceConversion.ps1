function ConvertFrom-AzureVmRow {
    <#
    .SYNOPSIS
        Normalizes one Resource Graph VM row to the adapter's VM hashtable.
    .DESCRIPTION
        PowerState is the instance view code without its 'PowerState/' prefix (for example
        'running', 'stopped' or 'deallocated'), or 'unknown' when Resource Graph has none.
    #>
    [CmdletBinding()]
    [OutputType([hashtable])]
    param(
        [Parameter(Mandatory)]
        [object]$Row
    )

    $tags = @{}
    if ($null -ne $Row.tags) {
        $pairs = if ($Row.tags -is [System.Collections.IDictionary]) { $Row.tags.GetEnumerator() } else { $Row.tags.PSObject.Properties }
        foreach ($pair in $pairs) {
            $tags[[string]$pair.Name] = [string]$pair.Value
        }
    }

    $image = $Row.imageReference
    $powerCode = [string]$Row.powerState
    @{
        Id             = [string]$Row.id
        Name           = [string]$Row.name
        ResourceGroup  = [string]$Row.resourceGroup
        PowerState     = if ($powerCode) { ($powerCode -replace '^PowerState/', '').ToLowerInvariant() } else { 'unknown' }
        Tags           = $tags
        ImageReference = @{
            Publisher = if ($null -ne $image) { [string]$image.publisher } else { $null }
            Offer     = if ($null -ne $image) { [string]$image.offer } else { $null }
            Sku       = if ($null -ne $image) { [string]$image.sku } else { $null }
        }
        PatchMode      = if ($Row.patchMode) { [string]$Row.patchMode } else { $null }
    }
}

function ConvertFrom-AzurePatchAssessment {
    <#
    .SYNOPSIS
        Normalizes an Invoke-AzVMPatchAssessment result to the adapter's assessment shape.
    .DESCRIPTION
        Only 'Succeeded' is reported as Succeeded; anything else (including CompletedWithWarnings)
        is 'Failed', so callers treat the VM as unverified. Classification is the patch's full
        classification list, because Azure installs a patch when any of them is included.
    #>
    [CmdletBinding()]
    [OutputType([hashtable])]
    param(
        [Parameter(Mandatory)]
        [AllowNull()]
        [object]$Result
    )

    if ($null -eq $Result) {
        return @{ Status = 'Failed'; AvailablePatches = @(); RebootPending = $false }
    }

    $patches = foreach ($patch in @($Result.AvailablePatches | Where-Object { $null -ne $_ })) {
        @{
            Name           = [string]$patch.Name
            Classification = [string[]]@($patch.Classifications | Where-Object { $_ })
        }
    }

    @{
        Status           = if ([string]$Result.Status -eq 'Succeeded') { 'Succeeded' } else { 'Failed' }
        AvailablePatches = @($patches)
        RebootPending    = [bool]$Result.RebootPending
    }
}

function Get-JwtObjectId {
    <#
    .SYNOPSIS
        Returns the 'oid' claim of a JWT. The token itself is never written anywhere.
    #>
    [CmdletBinding()]
    [OutputType([string])]
    param(
        [Parameter(Mandatory)]
        [string]$Token
    )

    $parts = $Token.Split('.')
    if ($parts.Count -lt 2) {
        throw 'The access token is not a JWT.'
    }
    $payload = $parts[1].Replace('-', '+').Replace('_', '/')
    $payload = $payload.PadRight($payload.Length + ((4 - $payload.Length % 4) % 4), '=')
    $claims = [System.Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($payload)) | ConvertFrom-Json
    if (-not $claims.oid) {
        throw 'The access token has no oid claim.'
    }
    [string]$claims.oid
}
