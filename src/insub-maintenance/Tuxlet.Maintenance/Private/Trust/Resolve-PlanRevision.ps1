function Resolve-PlanRevision {
    <#
    .SYNOPSIS
        Resolves a release tag to a commit SHA from git's smart-HTTP ref advertisement
        (research R6). The rate-limited GitHub REST API is not used.
    .DESCRIPTION
        GET https://github.com/{repo}.git/info/refs?service=git-upload-pack, then parse the
        pkt-lines. An annotated tag resolves through its peeled line refs/tags/{tag}^{};
        a lightweight tag through refs/tags/{tag}.
    .OUTPUTS
        @{ Result = 'ok'; Sha; Reason = $null }, or @{ Result = 'untrusted'|'unavailable'; Sha = $null; Reason }.
    #>
    [CmdletBinding()]
    [OutputType([hashtable])]
    param(
        [Parameter(Mandatory)]
        [object]$Adapter,

        [Parameter(Mandatory)]
        [string]$Repo,

        [Parameter(Mandatory)]
        [string]$Tag
    )

    $url = "https://github.com/$Repo.git/info/refs?service=git-upload-pack"
    try {
        $response = $Adapter.HttpGet($url)
    }
    catch {
        return @{ Result = 'unavailable'; Sha = $null; Reason = 'network error resolving tag' }
    }

    $failure = Get-HttpFailure -Response $response -NotFoundReason 'tag not found'
    if ($failure) {
        return $failure + @{ Sha = $null }
    }

    $bytes = [byte[]]$response['Bytes']
    $ascii = [System.Text.Encoding]::ASCII
    $utf8 = [System.Text.Encoding]::UTF8
    $refs = [System.Collections.Generic.Dictionary[string, string]]::new([System.StringComparer]::Ordinal)
    $position = 0
    $parsed = $false
    while ($position + 4 -le $bytes.Length) {
        $length = 0
        if (-not [int]::TryParse($ascii.GetString($bytes, $position, 4), [System.Globalization.NumberStyles]::AllowHexSpecifier, [System.Globalization.CultureInfo]::InvariantCulture, [ref]$length)) {
            $parsed = $false
            break
        }
        if ($length -eq 0) {
            $position += 4
            $parsed = $true
            continue
        }
        if ($length -lt 4 -or $position + $length -gt $bytes.Length) {
            $parsed = $false
            break
        }
        $line = $utf8.GetString($bytes, $position + 4, $length - 4).TrimEnd("`n")
        $position += $length
        $nul = $line.IndexOf([char]0)
        if ($nul -ge 0) {
            $line = $line.Substring(0, $nul)
        }
        if ($line -cmatch '^([0-9a-f]{40}) (\S+)$') {
            $refs[$Matches[2]] = $Matches[1]
        }
    }
    if (-not $parsed -or $position -ne $bytes.Length) {
        return @{ Result = 'unavailable'; Sha = $null; Reason = 'ref advertisement unreadable' }
    }

    $peeled = "refs/tags/$Tag^{}"
    $direct = "refs/tags/$Tag"
    $sha = if ($refs.ContainsKey($peeled)) { $refs[$peeled] } elseif ($refs.ContainsKey($direct)) { $refs[$direct] } else { $null }
    if (-not $sha) {
        return @{ Result = 'untrusted'; Sha = $null; Reason = 'tag not found' }
    }
    @{ Result = 'ok'; Sha = $sha; Reason = $null }
}
