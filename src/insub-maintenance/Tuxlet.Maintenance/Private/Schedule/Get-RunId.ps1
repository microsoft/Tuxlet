function Get-RunId {
    <#
    .SYNOPSIS
        Returns the run ID '{subscriptionId}:{windowStartUtc:yyyyMMddTHHmmZ}' (research R9).
        The subscription ID is lowercased to match the run-record contract.
    #>
    [CmdletBinding()]
    [OutputType([string])]
    param(
        [Parameter(Mandatory)]
        [string]$SubscriptionId,

        [Parameter(Mandatory)]
        [DateTimeOffset]$Start
    )

    '{0}:{1}' -f $SubscriptionId.ToLowerInvariant(),
    $Start.ToUniversalTime().ToString("yyyyMMdd'T'HHmm'Z'", [System.Globalization.CultureInfo]::InvariantCulture)
}
