function Get-HttpFailure {
    <#
    .SYNOPSIS
        Classifies a non-200 HTTP response from a plan source, per research R6.
    .OUTPUTS
        $null for HTTP 200. Otherwise @{ Result = 'untrusted'|'unavailable'; Reason }:
        404 is 'untrusted' with NotFoundReason; 5xx, 429 and 403 with rate-limit headers are
        'unavailable'; any other status is 'unavailable' because the source could not be read.
    #>
    [CmdletBinding()]
    [OutputType([hashtable])]
    param(
        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Response,

        [Parameter(Mandatory)]
        [string]$NotFoundReason
    )

    $status = [int]$Response['Status']
    if ($status -eq 200) {
        return $null
    }
    if ($status -eq 404) {
        return @{ Result = 'untrusted'; Reason = $NotFoundReason }
    }
    if ($status -eq 429) {
        return @{ Result = 'unavailable'; Reason = 'rate limited (HTTP 429)' }
    }
    if ($status -eq 403) {
        $headers = $Response['Headers']
        $retryAfter = $null
        $remaining = $null
        if ($headers -is [System.Collections.IDictionary]) {
            foreach ($key in $headers.Keys) {
                if ($key -eq 'Retry-After') { $retryAfter = @($headers[$key])[0] }
                if ($key -eq 'X-RateLimit-Remaining') { $remaining = @($headers[$key])[0] }
            }
        }
        if ($null -ne $retryAfter -or "$remaining" -eq '0') {
            return @{ Result = 'unavailable'; Reason = 'rate limited (HTTP 403)' }
        }
    }
    if ($status -ge 500) {
        return @{ Result = 'unavailable'; Reason = "server error (HTTP $status)" }
    }
    @{ Result = 'unavailable'; Reason = "unexpected response (HTTP $status)" }
}
