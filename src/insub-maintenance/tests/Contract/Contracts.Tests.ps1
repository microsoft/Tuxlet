BeforeAll {
    $script:root = Join-Path $PSScriptRoot '..\..'
    $script:repoRoot = Join-Path $script:root '..\..'
    $script:contracts = Join-Path $script:repoRoot 'specs\001-insub-maintenance-operator\contracts'
    $script:schemas = Join-Path $script:root 'Tuxlet.Maintenance\Schemas'
    $script:samples = Join-Path $script:root 'samples'
}

Describe 'Contracts (quickstart A1)' {
    It 'validates samples/<Sample> against <Schema>' -TestCases @(
        @{ Sample = 'plan.json'; Schema = 'maintenance-plan' }
        @{ Sample = 'digests.json'; Schema = 'digest-index' }
    ) {
        $json = Get-Content -Raw (Join-Path $script:samples $Sample)
        Test-Json -Json $json -SchemaFile (Join-Path $script:schemas "$Schema.schema.json") | Should -BeTrue
    }

    It 'lists the sample plan digest in the sample index' {
        $digest = (Get-FileHash -Algorithm SHA256 (Join-Path $script:samples 'plan.json')).Hash.ToLowerInvariant()
        $index = Get-Content -Raw (Join-Path $script:samples 'digests.json') | ConvertFrom-Json
        @($index.entries | Where-Object { $_.path -ceq 'plans/linux-patching.json' -and $_.sha256 -ceq $digest }).Count | Should -Be 1
    }

    It 'keeps Schemas/<Name> byte-identical to the contract' -TestCases @(
        @{ Name = 'maintenance-plan.schema.json' }
        @{ Name = 'digest-index.schema.json' }
        @{ Name = 'run-record.schema.json' }
        @{ Name = 'vm-result.schema.json' }
        @{ Name = 'health.schema.json' }
    ) {
        $expected = (Get-FileHash -Algorithm SHA256 (Join-Path $script:contracts $Name)).Hash
        (Get-FileHash -Algorithm SHA256 (Join-Path $script:schemas $Name)).Hash | Should -Be $expected
    }

    It 'has no schema copy without a contract' {
        $copies = @(Get-ChildItem $script:schemas -Filter '*.schema.json' | ForEach-Object Name | Sort-Object)
        $sources = @(Get-ChildItem $script:contracts -Filter '*.schema.json' | ForEach-Object Name | Sort-Object)
        $copies | Should -Be $sources
    }
}
