BeforeAll {
    $root = Join-Path $PSScriptRoot '..\..'
    Import-Module (Join-Path $root 'Tuxlet.Maintenance\Tuxlet.Maintenance.psd1') -Force
    Import-Module (Join-Path $root 'tests\Fakes\FakeAdapter.psm1') -Force

    $script:repo = 'contoso/tuxlet-plans'
    $script:tag = 'v1.0.0'
    $script:commit = '1111111111111111111111111111111111111111'
    $script:tagObject = '2222222222222222222222222222222222222222'
    $script:otherCommit = '3333333333333333333333333333333333333333'
    $script:refsUrl = "https://github.com/$script:repo.git/info/refs?service=git-upload-pack"
    $script:planPath = 'plans/linux-patching.json'
    $script:indexPath = 'plans/digests.json'
    $script:samplePlan = [System.IO.File]::ReadAllBytes((Join-Path $root 'samples\plan.json'))
    $script:pin = @{ PlanRepo = $script:repo; PlanTag = $script:tag; PlanPath = $script:planPath; DigestIndexPath = $script:indexPath }

    function Get-Sha256Hex([byte[]]$Bytes) {
        [Convert]::ToHexString([System.Security.Cryptography.SHA256]::HashData($Bytes)).ToLowerInvariant()
    }

    function Get-RawUrl([string]$Sha, [string]$Path) {
        "https://raw.githubusercontent.com/$script:repo/$Sha/$Path"
    }

    function ConvertTo-IndexJson([string]$Path, [string]$Digest) {
        @{ schemaVersion = 1; entries = @(@{ path = $Path; sha256 = $Digest }) } | ConvertTo-Json -Depth 5
    }

    function Initialize-TrustFixture {
        param(
            [byte[]]$PlanBytes = $script:samplePlan,
            [string]$IndexText,
            [string]$Sha = $script:commit,
            [switch]$Annotated,
            [switch]$NoRefs
        )
        $state = New-FakeState
        if (-not $NoRefs) {
            $refs = if ($Annotated) {
                New-GitRefsAdvertisement -HeadSha $script:otherCommit -Branches @{ main = $script:otherCommit } -AnnotatedTags @{ $script:tag = @($script:tagObject, $Sha) }
            }
            else {
                New-GitRefsAdvertisement -HeadSha $script:otherCommit -Branches @{ main = $script:otherCommit } -LightweightTags @{ $script:tag = $Sha; 'v0.9.0' = $script:otherCommit }
            }
            Set-FakeHttpRoute -State $state -Url $script:refsUrl -Bytes $refs
        }
        if (-not $PSBoundParameters.ContainsKey('IndexText')) {
            $IndexText = ConvertTo-IndexJson -Path $script:planPath -Digest (Get-Sha256Hex $PlanBytes)
        }
        Set-FakeHttpRoute -State $state -Url (Get-RawUrl $Sha $script:planPath) -Bytes $PlanBytes
        Set-FakeHttpRoute -State $state -Url (Get-RawUrl $Sha $script:indexPath) -Text $IndexText
        $state
    }

    function Invoke-TrustedPlan {
        param($State, $Pin = $script:pin, [string]$Revision)
        $adapter = New-FakeAdapter -State $State
        InModuleScope Tuxlet.Maintenance -Parameters @{ Adapter = $adapter; Pin = $Pin; Revision = $Revision } {
            param($Adapter, $Pin, $Revision)
            if ($Revision) { Get-TrustedPlan -Adapter $Adapter -Pin $Pin -Revision $Revision }
            else { Get-TrustedPlan -Adapter $Adapter -Pin $Pin }
        }
    }

    function Get-HttpUrlList($State) {
        @($State['Calls'].ToArray() | Where-Object { $_.Method -eq 'HttpGet' } | ForEach-Object { $_.Target })
    }
}

Describe 'Get-TrustedPlan' {
    It 'trusts a plan whose digest is in the index at the tagged commit' {
        $state = Initialize-TrustFixture
        $result = Invoke-TrustedPlan -State $state

        $result.TrustResult | Should -Be 'trusted'
        $result.TrustReason | Should -BeNullOrEmpty
        $result.Revision | Should -BeExactly $script:commit
        $result.Digest | Should -BeExactly (Get-Sha256Hex $script:samplePlan)
        $result.Plan.planId | Should -BeExactly 'linux-patching-m1'
        $result.Plan.perVmTimeoutMinutes | Should -Be 45
    }

    It 'only requests the ref advertisement and URLs at the resolved SHA' {
        $state = Initialize-TrustFixture
        $null = Invoke-TrustedPlan -State $state

        $urls = Get-HttpUrlList $state
        $urls | Should -Contain $script:refsUrl
        foreach ($url in $urls | Where-Object { $_ -ne $script:refsUrl }) {
            $url | Should -BeLike "https://raw.githubusercontent.com/$script:repo/$script:commit/*"
        }
        @($urls | Where-Object { $_ -ne $script:refsUrl }).Count | Should -Be 2
    }

    It 'refuses to fetch when the resolved revision is not an immutable commit SHA' {
        $state = Initialize-TrustFixture
        Mock -ModuleName Tuxlet.Maintenance Resolve-PlanRevision { @{ Result = 'ok'; Sha = 'main'; Reason = $null } }

        $result = Invoke-TrustedPlan -State $state

        $result.TrustResult | Should -Be 'untrusted'
        $result.TrustReason | Should -Be 'revision mismatch'
        $result.Plan | Should -BeNullOrEmpty
        @(Get-HttpUrlList $state).Count | Should -Be 0
    }

    It 'resolves an annotated tag through its peeled line' {
        $state = Initialize-TrustFixture -Annotated
        $result = Invoke-TrustedPlan -State $state

        $result.TrustResult | Should -Be 'trusted'
        $result.Revision | Should -BeExactly $script:commit
        Get-HttpUrlList $state | Should -Not -Match $script:tagObject
    }

    It 'skips tag resolution when -Revision is given' {
        $state = Initialize-TrustFixture -NoRefs
        $result = Invoke-TrustedPlan -State $state -Revision $script:commit

        $result.TrustResult | Should -Be 'trusted'
        $result.Revision | Should -BeExactly $script:commit
        Get-HttpUrlList $state | Should -Not -Contain $script:refsUrl
        @(Get-HttpUrlList $state).Count | Should -Be 2
    }

    It 'defaults perVmTimeoutMinutes to 45 when the plan omits it' {
        $plan = ConvertFrom-Json ([System.Text.Encoding]::UTF8.GetString($script:samplePlan)) -AsHashtable
        $plan.Remove('perVmTimeoutMinutes')
        $bytes = [System.Text.UTF8Encoding]::new($false).GetBytes(($plan | ConvertTo-Json -Depth 10))
        $result = Invoke-TrustedPlan -State (Initialize-TrustFixture -PlanBytes $bytes)

        $result.TrustResult | Should -Be 'trusted'
        $result.Plan.perVmTimeoutMinutes | Should -Be 45
    }

    Context 'untrusted' {
        It 'returns no pin when <Missing> is missing' -TestCases @(
            @{ Missing = 'PlanRepo' }, @{ Missing = 'PlanTag' }, @{ Missing = 'PlanPath' }, @{ Missing = 'DigestIndexPath' }
        ) {
            $pin = $script:pin.Clone()
            $pin.Remove($Missing)
            $state = Initialize-TrustFixture
            $result = Invoke-TrustedPlan -State $state -Pin $pin

            $result.TrustResult | Should -Be 'untrusted'
            $result.TrustReason | Should -Be 'no pin'
            $result.Plan | Should -BeNullOrEmpty
            Get-HttpUrlList $state | Should -BeNullOrEmpty
        }

        It 'returns tag not found when the tag is missing from the advertisement' {
            $pin = $script:pin.Clone()
            $pin.PlanTag = 'v9.9.9'
            $result = Invoke-TrustedPlan -State (Initialize-TrustFixture) -Pin $pin

            $result.TrustResult | Should -Be 'untrusted'
            $result.TrustReason | Should -Be 'tag not found'
        }

        It 'returns tag not found when the repository answers 404' {
            $result = Invoke-TrustedPlan -State (Initialize-TrustFixture -NoRefs)

            $result.TrustResult | Should -Be 'untrusted'
            $result.TrustReason | Should -Be 'tag not found'
        }

        It 'returns digest not in index on a digest mismatch' {
            $index = ConvertTo-IndexJson -Path $script:planPath -Digest ('a' * 64)
            $result = Invoke-TrustedPlan -State (Initialize-TrustFixture -IndexText $index)

            $result.TrustResult | Should -Be 'untrusted'
            $result.TrustReason | Should -Be 'digest not in index'
            $result.Plan | Should -BeNullOrEmpty
        }

        It 'returns digest not in index when the path is missing from the index' {
            $index = ConvertTo-IndexJson -Path 'plans/other.json' -Digest (Get-Sha256Hex $script:samplePlan)
            $result = Invoke-TrustedPlan -State (Initialize-TrustFixture -IndexText $index)

            $result.TrustResult | Should -Be 'untrusted'
            $result.TrustReason | Should -Be 'digest not in index'
        }

        It 'returns digest index invalid when the index fails its schema' {
            $index = @{ schemaVersion = 2; entries = @() } | ConvertTo-Json
            $result = Invoke-TrustedPlan -State (Initialize-TrustFixture -IndexText $index)

            $result.TrustResult | Should -Be 'untrusted'
            $result.TrustReason | Should -Be 'digest index invalid'
        }

        It 'returns digest index invalid when the index is not JSON' {
            $result = Invoke-TrustedPlan -State (Initialize-TrustFixture -IndexText '{ not json')

            $result.TrustResult | Should -Be 'untrusted'
            $result.TrustReason | Should -Be 'digest index invalid'
        }
    }

    Context 'invalid' {
        It 'rejects plan bytes that are not JSON even when the digest is approved' {
            $bytes = [System.Text.Encoding]::UTF8.GetBytes('{ "schemaVersion": 1, ')
            $result = Invoke-TrustedPlan -State (Initialize-TrustFixture -PlanBytes $bytes)

            $result.TrustResult | Should -Be 'invalid'
            $result.TrustReason | Should -Be 'plan JSON invalid'
            $result.Plan | Should -BeNullOrEmpty
        }

        It 'rejects a plan with schemaVersion 2' {
            $plan = ConvertFrom-Json ([System.Text.Encoding]::UTF8.GetString($script:samplePlan)) -AsHashtable
            $plan.schemaVersion = 2
            $bytes = [System.Text.UTF8Encoding]::new($false).GetBytes(($plan | ConvertTo-Json -Depth 10))
            $result = Invoke-TrustedPlan -State (Initialize-TrustFixture -PlanBytes $bytes)

            $result.TrustResult | Should -Be 'invalid'
            $result.TrustReason | Should -Be 'plan schema invalid'
            $result.Plan | Should -BeNullOrEmpty
        }
    }

    Context 'unavailable' {
        It 'returns unavailable when the plan source answers 503' {
            $state = Initialize-TrustFixture
            Set-FakeHttpRoute -State $state -Url (Get-RawUrl $script:commit $script:planPath) -Status 503
            $result = Invoke-TrustedPlan -State $state

            $result.TrustResult | Should -Be 'unavailable'
            $result.TrustReason | Should -BeLike 'server error*'
            $result.Plan | Should -BeNullOrEmpty
        }

        It 'returns unavailable when the ref request is rate limited with <Name>' -TestCases @(
            @{ Name = 'X-RateLimit-Remaining'; Headers = @{ 'X-RateLimit-Remaining' = '0' } }
            @{ Name = 'Retry-After'; Headers = @{ 'Retry-After' = '60' } }
        ) {
            $state = Initialize-TrustFixture
            Set-FakeHttpRoute -State $state -Url $script:refsUrl -Status 403 -Headers $Headers
            $result = Invoke-TrustedPlan -State $state

            $result.TrustResult | Should -Be 'unavailable'
            $result.TrustReason | Should -BeLike 'rate limited*'
        }

        It 'returns unavailable on HTTP 429' {
            $state = Initialize-TrustFixture
            Set-FakeHttpRoute -State $state -Url (Get-RawUrl $script:commit $script:indexPath) -Status 429
            $result = Invoke-TrustedPlan -State $state
            $result.TrustResult | Should -Be 'unavailable'
            $result.TrustReason | Should -BeLike 'rate limited*'
        }

        It 'returns unavailable on a transport error' {
            $state = Initialize-TrustFixture
            Add-FakeFault -State $state -Method HttpGet -Target $script:refsUrl -Mode Throw
            $result = Invoke-TrustedPlan -State $state

            $result.TrustResult | Should -Be 'unavailable'
            $result.Revision | Should -BeNullOrEmpty
        }

        It 'returns unavailable when the ref advertisement is malformed' {
            $state = Initialize-TrustFixture
            Set-FakeHttpRoute -State $state -Url $script:refsUrl -Text 'zzzz not a pkt-line'
            (Invoke-TrustedPlan -State $state).TrustResult | Should -Be 'unavailable'
        }
    }
}
