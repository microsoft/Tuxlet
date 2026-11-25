function Get-TrustedPlan {
    <#
    .SYNOPSIS
        Fetches the pinned maintenance plan and verifies it against the digest index at the same
        commit (research R6). Nothing is cached and nothing falls back (FR-006).
    .PARAMETER Pin
        Hashtable with PlanRepo, PlanTag, PlanPath and DigestIndexPath (admin settings).
    .PARAMETER Revision
        A commit SHA recorded by an earlier tick. When given (resume, research R9), the tag is not
        resolved and every other check runs at this SHA.
    .OUTPUTS
        @{ TrustResult = 'trusted'|'untrusted'|'unavailable'|'invalid'; TrustReason; Revision;
           Digest; Plan }. Plan is a hashtable only when TrustResult is 'trusted'.
    #>
    [CmdletBinding()]
    [OutputType([hashtable])]
    param(
        [Parameter(Mandatory)]
        [object]$Adapter,

        [Parameter(Mandatory)]
        [AllowNull()]
        [System.Collections.IDictionary]$Pin,

        [ValidatePattern('^[0-9a-f]{40}$')]
        [string]$Revision
    )

    $result = @{ TrustResult = $null; TrustReason = $null; Revision = $null; Digest = $null; Plan = $null }
    $fail = {
        param([string]$TrustResult, [string]$Reason)
        $result['TrustResult'] = $TrustResult
        $result['TrustReason'] = $Reason
        $result
    }

    foreach ($key in 'PlanRepo', 'PlanTag', 'PlanPath', 'DigestIndexPath') {
        if ($null -eq $Pin -or [string]::IsNullOrWhiteSpace([string]$Pin[$key])) {
            return & $fail 'untrusted' 'no pin'
        }
    }
    $repo = [string]$Pin['PlanRepo']
    $planPath = [string]$Pin['PlanPath']
    $indexPath = [string]$Pin['DigestIndexPath']

    if ($Revision) {
        $sha = $Revision
    }
    else {
        $resolved = Resolve-PlanRevision -Adapter $Adapter -Repo $repo -Tag ([string]$Pin['PlanTag'])
        if ($resolved['Result'] -ne 'ok') {
            return & $fail $resolved['Result'] $resolved['Reason']
        }
        $sha = $resolved['Sha']
    }
    $result['Revision'] = $sha

    # FR-006: there is deliberately no cache and no fallback. Every tick fetches the plan and the
    # index again at the commit resolved on this tick, so a moved, deleted or unreachable tag can
    # never reuse a plan that was trusted earlier. Both fetches must use that exact immutable
    # commit SHA; a branch or tag name in the URL would let the content change between them.
    if ($sha -cnotmatch '^[0-9a-f]{40}$') {
        return & $fail 'untrusted' 'revision mismatch'
    }
    $revisionPrefix = "https://raw.githubusercontent.com/$repo/$($result['Revision'])/"

    $escapePath = { param([string]$Path) (($Path.Trim('/') -split '/') | ForEach-Object { [Uri]::EscapeDataString($_) }) -join '/' }
    $fetched = @{}
    foreach ($item in @(
            @{ Name = 'plan'; Path = $planPath; NotFound = 'plan not found' },
            @{ Name = 'index'; Path = $indexPath; NotFound = 'digest index not found' })) {
        $url = "https://raw.githubusercontent.com/$repo/$sha/$(& $escapePath $item.Path)"
        if (-not $url.StartsWith($revisionPrefix, [StringComparison]::Ordinal)) {
            return & $fail 'untrusted' 'revision mismatch'
        }
        try {
            $response = $Adapter.HttpGet($url)
        }
        catch {
            return & $fail 'unavailable' "network error fetching $($item.Name)"
        }
        $failure = Get-HttpFailure -Response $response -NotFoundReason $item.NotFound
        if ($failure) {
            return & $fail $failure['Result'] $failure['Reason']
        }
        $fetched[$item.Name] = [byte[]]$response['Bytes']
    }

    $sha256 = [System.Security.Cryptography.SHA256]::Create()
    try {
        $digest = (-join ($sha256.ComputeHash($fetched['plan']) | ForEach-Object { $_.ToString('x2') }))
    }
    finally {
        $sha256.Dispose()
    }
    $result['Digest'] = $digest

    $utf8 = [System.Text.UTF8Encoding]::new($false, $false)
    $indexJson = $utf8.GetString($fetched['index']).TrimStart([char]0xFEFF)
    if (-not (Test-ContractJson -Name 'digest-index' -Json $indexJson)['Valid']) {
        return & $fail 'untrusted' 'digest index invalid'
    }
    $index = ConvertFrom-Json -InputObject $indexJson -AsHashtable
    $entry = @($index['entries']) | Where-Object { [string]$_['path'] -ceq $planPath -and [string]$_['sha256'] -ceq $digest } | Select-Object -First 1
    if ($null -eq $entry) {
        return & $fail 'untrusted' 'digest not in index'
    }

    $planJson = $utf8.GetString($fetched['plan']).TrimStart([char]0xFEFF)
    try {
        $plan = ConvertFrom-Json -InputObject $planJson -AsHashtable -ErrorAction Stop
    }
    catch {
        return & $fail 'invalid' 'plan JSON invalid'
    }
    if ($plan -isnot [System.Collections.IDictionary] -or -not (Test-ContractJson -Name 'maintenance-plan' -Json $planJson)['Valid']) {
        return & $fail 'invalid' 'plan schema invalid'
    }
    if (-not $plan.ContainsKey('perVmTimeoutMinutes')) {
        $plan['perVmTimeoutMinutes'] = 45
    }

    $result['TrustResult'] = 'trusted'
    $result['Plan'] = $plan
    $result
}
