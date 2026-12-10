BeforeDiscovery {
    $script:azComputeInstalled = $null -ne (Get-Module -ListAvailable -Name Az.Compute)
    if ($script:azComputeInstalled) {
        Import-Module Az.Accounts -MinimumVersion 5.5.3 -ErrorAction Stop
        Import-Module Az.Compute -ErrorAction Stop
    }
}

BeforeAll {
    Import-Module (Join-Path $PSScriptRoot '..\..\Tuxlet.Maintenance\Tuxlet.Maintenance.psd1') -Force

    # Stand-ins prevent Azure calls. SDK contract checks use Az.Compute only when installed.
    # Each stand-in declares the parameters the adapter uses so Mock can bind them.
    $script:stubs = @{
        'Get-AzContext'              = 'param()'
        'Connect-AzAccount'          = 'param([switch]$Identity, [string]$AccountId, [string]$Subscription, [string]$Scope)'
        'Disable-AzContextAutosave'  = 'param([string]$Scope)'
        'Get-AzAccessToken'          = 'param([string]$ResourceUrl, [switch]$AsSecureString)'
        'Get-AzTag'                  = 'param([string]$ResourceId)'
        'Search-AzGraph'             = 'param([string]$Query, [string[]]$Subscription, [int]$First, [string]$SkipToken)'
        'Invoke-AzVMInstallPatch'    = 'param([string]$ResourceId, [switch]$Linux, [string]$RebootSetting, [string[]]$ClassificationToIncludeForLinux, [string[]]$PackageNameMaskToExclude, [string]$MaximumDuration)'
        'Invoke-AzVMPatchAssessment' = 'param([string]$ResourceId)'
        'Invoke-AzVMRunCommand'      = 'param([string]$ResourceId, [string]$CommandId, [string]$ScriptString, [switch]$AsJob)'
        'Restart-AzVM'               = 'param([string]$Id)'
        'Get-AzVM'                   = 'param([string]$ResourceId, [switch]$Status)'
    }
    foreach ($name in $script:stubs.Keys) {
        Set-Item -Path "function:global:$name" -Value ([scriptblock]::Create("[CmdletBinding()] $($script:stubs[$name]) throw 'stub $name must be mocked'"))
    }

    $script:secret = 'eyJhbGciOiJub25lIn0.eyJvaWQiOiIwMDAwMDAwMC0wMDAwLTAwMDAtMDAwMC0wMDAwMDAwMDAwYTEifQ.c2VjcmV0LXNpZ25hdHVyZQ'
    $script:endpoint = 'https://example.table.core.windows.net'
    $script:subscriptionId = '00000000-0000-0000-0000-000000000000'

    function script:New-TestAdapter {
        Mock -ModuleName Tuxlet.Maintenance Import-AzureAdapterModule { }
        Mock -ModuleName Tuxlet.Maintenance Get-AzContext { [pscustomobject]@{ Account = 'managed-identity' } }
        Mock -ModuleName Tuxlet.Maintenance Disable-AzContextAutosave { }
        Mock -ModuleName Tuxlet.Maintenance Connect-AzAccount { }
        Mock -ModuleName Tuxlet.Maintenance Get-AzAccessToken {
            [pscustomobject]@{ Token = ([System.Net.NetworkCredential]::new('', $script:secret).SecurePassword) }
        }
        InModuleScope Tuxlet.Maintenance -Parameters @{ S = $script:subscriptionId; E = "$script:endpoint/" } {
            param($S, $E)
            New-AzureAdapter -SubscriptionId $S -TableEndpoint $E -OperatorClientId '00000000-0000-0000-0000-0000000000c1'
        }
    }

    function script:New-WebResponse([int]$Status, [string]$Content = '', [hashtable]$Headers = @{}) {
        $dictionary = [System.Collections.Generic.Dictionary[string, string[]]]::new([StringComparer]::OrdinalIgnoreCase)
        foreach ($key in $Headers.Keys) { $dictionary[$key] = [string[]]@($Headers[$key]) }
        [pscustomobject]@{
            StatusCode       = $Status
            Content          = $Content
            Headers          = $dictionary
            RawContentStream = [System.IO.MemoryStream]::new([System.Text.Encoding]::UTF8.GetBytes($Content))
        }
    }
}

AfterAll {
    foreach ($name in $script:stubs.Keys) {
        Remove-Item -Path "function:global:$name" -ErrorAction SilentlyContinue
    }
}

Describe 'New-AzureAdapter' {
    It 'satisfies the adapter contract and is exported for the runbook factory' {
        $adapter = New-TestAdapter
        { InModuleScope Tuxlet.Maintenance -Parameters @{ A = $adapter } { param($A) Assert-MaintenanceAdapter -Adapter $A } } | Should -Not -Throw
        (Get-Command -Module Tuxlet.Maintenance -Name New-AzureAdapter).Name | Should -Be 'New-AzureAdapter'
    }

    It 'selects the operator identity and subscription despite a pre-existing context' {
        Mock -ModuleName Tuxlet.Maintenance Import-AzureAdapterModule { }
        Mock -ModuleName Tuxlet.Maintenance Get-AzContext { [pscustomobject]@{ Account = 'unrelated-user' } }
        Mock -ModuleName Tuxlet.Maintenance Disable-AzContextAutosave { }
        Mock -ModuleName Tuxlet.Maintenance Connect-AzAccount { }

        $null = InModuleScope Tuxlet.Maintenance { New-AzureAdapter -SubscriptionId '00000000-0000-0000-0000-000000000000' -TableEndpoint 'https://example.table.core.windows.net' -OperatorClientId 'client-1' }

        Should -Invoke -ModuleName Tuxlet.Maintenance Disable-AzContextAutosave -Times 1 -Exactly -ParameterFilter { $Scope -eq 'Process' }
        Should -Invoke -ModuleName Tuxlet.Maintenance Connect-AzAccount -Times 1 -Exactly -ParameterFilter {
            $Identity -and $AccountId -eq 'client-1' -and $Subscription -eq '00000000-0000-0000-0000-000000000000' -and $Scope -eq 'Process'
        }
    }

    It 'reads the principal ID from the token without returning the token' {
        $adapter = New-TestAdapter
        $adapter.GetIdentity() | Should -Be '00000000-0000-0000-0000-0000000000a1'
    }
}

Describe 'InstallPatches' {
    BeforeEach {
        $script:adapter = New-TestAdapter
        $script:vm = @{ Id = '/subscriptions/00000000-0000-0000-0000-000000000000/resourceGroups/rg/providers/Microsoft.Compute/virtualMachines/vm1' }
    }

    It 'passes Linux, NeverReboot, the plan classes, every kernel mask and the per-VM limit' {
        Mock -ModuleName Tuxlet.Maintenance Invoke-AzVMInstallPatch { [pscustomobject]@{ Status = 'Succeeded'; MaintenanceWindowExceeded = $false } }
        $masks = InModuleScope Tuxlet.Maintenance { [string[]]@(Get-KernelExcludeMask) }

        $result = $adapter.InstallPatches($vm, [string[]]@('Critical', 'Security'), $masks, 45)

        $result['Status'] | Should -Be 'Succeeded'
        Should -Invoke -ModuleName Tuxlet.Maintenance Invoke-AzVMInstallPatch -Times 1 -Exactly -ParameterFilter {
            $ResourceId -eq $vm.Id -and $Linux -and $RebootSetting -eq 'NeverReboot' -and
            (@($ClassificationToIncludeForLinux) -join ',') -eq 'Critical,Security' -and
            (@($PackageNameMaskToExclude) -join ',') -eq ($masks -join ',') -and
            $MaximumDuration -eq 'PT45M'
        }
        $masks | Should -Contain 'linux-image-*'
        $masks | Should -Contain 'kernel-*'
    }

    It 'throws TimeoutException when the maintenance window was exceeded' {
        Mock -ModuleName Tuxlet.Maintenance Invoke-AzVMInstallPatch { [pscustomobject]@{ Status = 'Failed'; MaintenanceWindowExceeded = $true } }

        $thrown = $null
        try { $adapter.InstallPatches($vm, [string[]]@('Security'), [string[]]@('kernel'), 30) } catch { $thrown = $_.Exception.GetBaseException() }

        $thrown | Should -BeOfType [System.TimeoutException]
    }

    It 'reports any status other than Succeeded as Failed' {
        Mock -ModuleName Tuxlet.Maintenance Invoke-AzVMInstallPatch { [pscustomobject]@{ Status = 'CompletedWithWarnings'; MaintenanceWindowExceeded = $false } }

        $adapter.InstallPatches($vm.Id, [string[]]@('Security'), [string[]]@('kernel'), 30)['Status'] | Should -Be 'Failed'
    }
}

Describe 'AssessPatches' {
    It 'normalizes the assessment to Status, AvailablePatches and RebootPending' {
        $adapter = New-TestAdapter
        Mock -ModuleName Tuxlet.Maintenance Invoke-AzVMPatchAssessment {
            [pscustomobject]@{
                Status           = 'Succeeded'
                RebootPending    = $true
                Patches          = @(
                    [pscustomobject]@{ Name = 'openssl'; Classifications = @('Security', 'Critical') }
                    [pscustomobject]@{ Name = 'vim'; Classifications = @('Other') }
                )
            }
        }

        $result = $adapter.AssessPatches('/subscriptions/x/vm1')

        $result['Status'] | Should -Be 'Succeeded'
        $result['RebootPending'] | Should -BeTrue
        $result['AvailablePatches'].Count | Should -Be 2
        $result['AvailablePatches'][0]['Name'] | Should -Be 'openssl'
        $result['AvailablePatches'][0]['Classification'] | Should -Be @('Security', 'Critical')
    }

    It 'does not report success when SDK patches remain after <Case>' -Skip:(-not $azComputeInstalled) -TestCases @(
        @{ Case = 'an installation error'; InstallFails = $true; ExpectedStage = 'install' }
        @{ Case = 'a successful installation response'; InstallFails = $false; ExpectedStage = 'verify' }
    ) {
        param($InstallFails, $ExpectedStage)

        $adapter = New-TestAdapter
        $script:installFails = $InstallFails
        $script:assessment = [Microsoft.Azure.Commands.Compute.Automation.Models.PSVirtualMachinePatchAssessmentResult]::new()
        $script:assessment.Status = 'Succeeded'
        $script:assessment.RebootPending = $false
        $script:assessment.Patches = [Microsoft.Azure.Management.Compute.Models.VirtualMachineSoftwarePatchProperties[]]@(
            [Microsoft.Azure.Management.Compute.Models.VirtualMachineSoftwarePatchProperties]::new(
                $null, 'openssl', $null, $null, [string[]]@('Security'), $null, $null, $null, $null, $null)
            [Microsoft.Azure.Management.Compute.Models.VirtualMachineSoftwarePatchProperties]::new(
                $null, 'linux-image-6.8.0-1010-azure', $null, $null, [string[]]@('Security'), $null, $null, $null, $null, $null)
        )
        Mock -ModuleName Tuxlet.Maintenance Invoke-AzVMPatchAssessment { $script:assessment }
        Mock -ModuleName Tuxlet.Maintenance Invoke-AzVMInstallPatch {
            if ($script:installFails) { throw 'installation failed' }
            [pscustomobject]@{ Status = 'Succeeded'; MaintenanceWindowExceeded = $false }
        }
        Mock -ModuleName Tuxlet.Maintenance Get-AzVM {
            [pscustomobject]@{ Statuses = @([pscustomobject]@{ Code = 'PowerState/running' }) }
        }
        Mock -ModuleName Tuxlet.Maintenance Invoke-AzureTableRequest { @{ Status = 204 } }
        Mock -ModuleName Tuxlet.Maintenance Restart-AzVM { throw 'must not restart' }

        $result = InModuleScope Tuxlet.Maintenance -Parameters @{ Adapter = $adapter } {
            param($Adapter)
            Invoke-VmMaintenance -Adapter $Adapter -Vm @{
                Id = '/subscriptions/00000000-0000-0000-0000-000000000000/resourceGroups/rg/providers/Microsoft.Compute/virtualMachines/vm1'
            } -Plan @{ updateClasses = @('Security'); perVmTimeoutMinutes = 45 } -RunContext @{
                RunId = 'sdk-regression'; ActingIdentity = 'operator'
            }
        }

        $result.outcome | Should -Be 'failed'
        $result.stage | Should -Be $ExpectedStage
        $result.verification | Should -Be 'assessment'
        $result.updatesApplied | Should -Be 0
        $result.kernelUpdatesWithheld | Should -Be 1
        Should -Invoke -ModuleName Tuxlet.Maintenance Invoke-AzVMPatchAssessment -Times 2 -Exactly
        Should -Invoke -ModuleName Tuxlet.Maintenance Restart-AzVM -Times 0 -Exactly
    }
}

Describe 'GetVms' {
    It 'pages Resource Graph with SkipToken and normalizes each VM' {
        $adapter = New-TestAdapter
        Mock -ModuleName Tuxlet.Maintenance Search-AzGraph -ParameterFilter { -not $SkipToken } {
            [pscustomobject]@{ SkipToken = 'page2'; Data = @([pscustomobject]@{
                        id = '/subscriptions/s/resourceGroups/rg/providers/Microsoft.Compute/virtualMachines/vm1'; name = 'vm1'; resourceGroup = 'rg'
                        tags = [pscustomobject]@{ 'tuxlet-owner' = 'o1' }
                        imageReference = [pscustomobject]@{ publisher = 'Canonical'; offer = 'ubuntu-24_04-lts'; sku = 'server' }
                        patchMode = 'AutomaticByPlatform'; powerState = 'PowerState/running'
                    }) }
        }
        Mock -ModuleName Tuxlet.Maintenance Search-AzGraph -ParameterFilter { $SkipToken -eq 'page2' } {
            [pscustomobject]@{ SkipToken = $null; Data = @([pscustomobject]@{
                        id = '/subscriptions/s/resourceGroups/rg/providers/Microsoft.Compute/virtualMachines/vm2'; name = 'vm2'; resourceGroup = 'rg'
                        tags = $null; imageReference = $null; patchMode = $null; powerState = 'PowerState/deallocated'
                    }) }
        }

        $vms = @($adapter.GetVms())

        $vms.Count | Should -Be 2
        $vms[0]['PowerState'] | Should -Be 'running'
        $vms[0]['Tags']['TUXLET-OWNER'] | Should -Be 'o1'
        $vms[0]['ImageReference']['Publisher'] | Should -Be 'Canonical'
        $vms[1]['PowerState'] | Should -Be 'deallocated'
        $vms[1]['Tags'].Count | Should -Be 0
        Should -Invoke -ModuleName Tuxlet.Maintenance Search-AzGraph -Times 2 -Exactly -ParameterFilter { $Subscription -contains $script:subscriptionId -and $Query -match 'microsoft.compute/virtualmachines' }
    }
}

Describe 'HttpGet' {
    It 'returns the raw body bytes and headers without decoding' {
        $adapter = New-TestAdapter
        $bytes = [byte[]](0xEF, 0xBB, 0xBF, 0x7B, 0x7D, 0x0D, 0x0A)
        Mock -ModuleName Tuxlet.Maintenance Invoke-WebRequest {
            $headers = [System.Collections.Generic.Dictionary[string, string[]]]::new([StringComparer]::OrdinalIgnoreCase)
            $headers['Content-Type'] = [string[]]@('text/plain')
            [pscustomobject]@{ StatusCode = 404; Content = 'decoded'; Headers = $headers; RawContentStream = [System.IO.MemoryStream]::new($bytes) }
        }

        $response = $adapter.HttpGet('https://raw.githubusercontent.com/contoso/plans/abc/plan.json')

        $response['Status'] | Should -Be 404
        $response['Bytes'] | Should -Be $bytes
        $response['Headers']['content-type'] | Should -Be 'text/plain'
        Should -Invoke -ModuleName Tuxlet.Maintenance Invoke-WebRequest -Times 1 -Exactly -ParameterFilter { $SkipHttpErrorCheck -and ($null -eq $Headers -or -not $Headers.ContainsKey('Authorization')) }
    }
}

Describe 'Table operations' {
    BeforeEach {
        $script:adapter = New-TestAdapter
        $script:requests = [System.Collections.Generic.List[object]]::new()
    }

    It 'sends x-ms-version, a bearer token and If-Match on replace, and maps 412' {
        Mock -ModuleName Tuxlet.Maintenance Invoke-WebRequest { $script:requests.Add(@{ Method = $Method; Uri = $Uri; Headers = $Headers }); New-WebResponse 412 }

        $adapter.TableReplace('runs', @{ PartitionKey = 'lock'; RowKey = 'subscription'; holderId = 'h1' }, 'W/"etag-1"') | Should -Be 'PreconditionFailed'

        $request = $requests[0]
        $request.Method | Should -Be 'Put'
        [string]$request.Uri | Should -Be "$script:endpoint/runs(PartitionKey='lock',RowKey='subscription')"
        $request.Headers['x-ms-version'] | Should -Be '2020-12-06'
        $request.Headers['Authorization'] | Should -Be "Bearer $script:secret"
        $request.Headers['If-Match'] | Should -Be 'W/"etag-1"'
        $request.Headers['Accept'] | Should -Be 'application/json;odata=nometadata'
    }

    It 'maps replace 204 to Replaced and 404 to PreconditionFailed' {
        Mock -ModuleName Tuxlet.Maintenance Invoke-WebRequest { New-WebResponse 204 }
        $adapter.TableReplace('runs', @{ PartitionKey = 'a'; RowKey = 'b' }, 'e') | Should -Be 'Replaced'
        Mock -ModuleName Tuxlet.Maintenance Invoke-WebRequest { New-WebResponse 404 }
        $adapter.TableReplace('runs', @{ PartitionKey = 'a'; RowKey = 'b' }, 'e') | Should -Be 'PreconditionFailed'
    }

    It 'maps insert 204 to Created and 409 to Conflict, without If-Match' {
        Mock -ModuleName Tuxlet.Maintenance Invoke-WebRequest { $script:requests.Add(@{ Method = $Method; Uri = $Uri; Headers = $Headers }); New-WebResponse 204 }
        $adapter.TableInsert('runs', @{ PartitionKey = 'a'; RowKey = 'b' }) | Should -Be 'Created'
        Mock -ModuleName Tuxlet.Maintenance Invoke-WebRequest { New-WebResponse 409 }
        $adapter.TableInsert('runs', @{ PartitionKey = 'a'; RowKey = 'b' }) | Should -Be 'Conflict'

        $requests[0].Method | Should -Be 'Post'
        [string]$requests[0].Uri | Should -Be "$script:endpoint/runs"
        $requests[0].Headers.ContainsKey('If-Match') | Should -BeFalse
    }

    It 'upserts with PUT and no If-Match' {
        Mock -ModuleName Tuxlet.Maintenance Invoke-WebRequest { $script:requests.Add(@{ Method = $Method; Headers = $Headers }); New-WebResponse 204 }
        $adapter.TableUpsert('health', @{ PartitionKey = 'health'; RowKey = 'current' }) | Should -Be 'Upserted'
        $requests[0].Method | Should -Be 'Put'
        $requests[0].Headers.ContainsKey('If-Match') | Should -BeFalse
    }

    It 'throws on an unexpected status' {
        Mock -ModuleName Tuxlet.Maintenance Invoke-WebRequest { New-WebResponse 403 '{"odata.error":{"message":{"value":"denied"}}}' }
        { $adapter.TableInsert('runs', @{ PartitionKey = 'a'; RowKey = 'b' }) } | Should -Throw '*HTTP 403*'
    }

    It 'gets an entity with its ETag, round-trips nested values and nulls, and maps 404 to null' {
        $stored = $null
        Mock -ModuleName Tuxlet.Maintenance Invoke-WebRequest { $script:stored = [System.Text.Encoding]::UTF8.GetString($Body); New-WebResponse 204 }
        $entity = @{ PartitionKey = 'r1'; RowKey = 'run'; status = 'completed'; endedAt = $null; counts = @{ considered = 2; succeeded = 1 }; trustReason = $null }
        $null = $adapter.TableInsert('runs', $entity)
        $script:stored | Should -Not -Match '"counts":\{'

        Mock -ModuleName Tuxlet.Maintenance Invoke-WebRequest { New-WebResponse 200 $script:stored @{ ETag = 'W/"e2"' } }
        $read = $adapter.TableGet('runs', 'r1', 'run')

        $read['ETag'] | Should -Be 'W/"e2"'
        $read['counts']['considered'] | Should -Be 2
        $read.ContainsKey('endedAt') | Should -BeTrue
        $read['endedAt'] | Should -BeNullOrEmpty
        $read.Keys | Should -Not -Contain 'counts__json'

        Mock -ModuleName Tuxlet.Maintenance Invoke-WebRequest { New-WebResponse 404 }
        $adapter.TableGet('runs', 'r1', 'missing') | Should -BeNullOrEmpty
    }

    It 'queries a partition and follows continuation headers' {
        Mock -ModuleName Tuxlet.Maintenance Invoke-WebRequest -ParameterFilter { [string]$Uri -notmatch 'NextRowKey' } {
            $script:requests.Add($Uri.OriginalString)
            New-WebResponse 200 '{"value":[{"PartitionKey":"r1","RowKey":"vm-a","outcome":"succeeded"}]}' @{ 'x-ms-continuation-NextPartitionKey' = '1!8!cjE-'; 'x-ms-continuation-NextRowKey' = '1!8!dm0tYg--' }
        }
        Mock -ModuleName Tuxlet.Maintenance Invoke-WebRequest -ParameterFilter { [string]$Uri -match 'NextRowKey' } {
            $script:requests.Add($Uri.OriginalString)
            New-WebResponse 200 '{"value":[{"PartitionKey":"r1","RowKey":"vm-b","outcome":"failed"}]}'
        }

        $rows = @($adapter.TableQuery('vmresults', "o'brien"))

        $rows.RowKey | Should -Be @('vm-a', 'vm-b')
        [uri]::UnescapeDataString($requests[0]) | Should -Match "\`$filter=PartitionKey eq 'o''brien'"
        $requests[1] | Should -Match 'NextPartitionKey=1%218%21cjE-&NextRowKey=1%218%21dm0tYg--'
    }

    It 'never writes the token to any output or error stream' {
        Mock -ModuleName Tuxlet.Maintenance Invoke-WebRequest { throw [System.Net.Http.HttpRequestException]::new('connection reset') }

        $captured = & {
            try { $adapter.TableInsert('runs', @{ PartitionKey = 'a'; RowKey = 'b' }) } catch { $_ | Out-String }
            $adapter.GetIdentity()
            $adapter | Format-List * | Out-String
        } *>&1 | Out-String

        $captured | Should -Not -BeNullOrEmpty
        $captured | Should -Not -Match ([regex]::Escape($script:secret))
        $captured | Should -Not -Match 'c2VjcmV0LXNpZ25hdHVyZQ'
    }
}

Describe 'ConvertTo-AzureTableEntity and ConvertFrom-AzureTableEntity' {
    It 'flattens nested values to __json properties and restores them, keeping date strings as strings' {
        InModuleScope Tuxlet.Maintenance {
            $entity = @{
                PartitionKey = 'p'; RowKey = 'r'; ETag = 'old'; startedAt = '2025-01-04T02:00:00.0000000Z'
                counts = @{ considered = 3 }; list = @('a'); flag = $false; reason = $null
            }

            $flat = ConvertTo-AzureTableEntity -Entity $entity
            $flat['counts__json'] | Should -Be '{"considered":3}'
            $flat['list__json'] | Should -Be '["a"]'
            $flat.Keys | Should -Not -Contain 'ETag'
            $flat.Keys | Should -Not -Contain 'reason'

            $json = $flat | ConvertTo-Json -Compress
            $restored = ConvertFrom-AzureTableEntity -Json $json -ETag 'new'

            $restored['startedAt'] | Should -BeOfType [string]
            $restored['startedAt'] | Should -Be '2025-01-04T02:00:00.0000000Z'
            $restored['counts']['considered'] | Should -Be 3
            @($restored['list']) | Should -Be @('a')
            $restored['flag'] | Should -BeFalse
            $restored.ContainsKey('reason') | Should -BeTrue
            $restored['ETag'] | Should -Be 'new'
            $restored.Keys | Should -Not -Contain '__nulls'
        }
    }
}

Describe 'Az cmdlet parameters' {
    It 'uses only parameters that the installed Az.Compute cmdlets declare' -Skip:(-not $azComputeInstalled) {
        $install = (Get-Command -Module Az.Compute -Name Invoke-AzVMInstallPatch).Parameters
        foreach ($name in 'ResourceId', 'Linux', 'RebootSetting', 'ClassificationToIncludeForLinux', 'PackageNameMaskToExclude', 'MaximumDuration') {
            $install.ContainsKey($name) | Should -BeTrue -Because $name
        }
        (Get-Command -Module Az.Compute -Name Invoke-AzVMPatchAssessment).Parameters.ContainsKey('ResourceId') | Should -BeTrue
        $runCommand = (Get-Command -Module Az.Compute -Name Invoke-AzVMRunCommand).Parameters
        foreach ($name in 'ResourceId', 'CommandId', 'ScriptString', 'AsJob') {
            $runCommand.ContainsKey($name) | Should -BeTrue -Because "Invoke-AzVMRunCommand -$name"
        }
        (Get-Command -Module Az.Compute -Name Restart-AzVM).Parameters.ContainsKey('Id') | Should -BeTrue
        $getVm = (Get-Command -Module Az.Compute -Name Get-AzVM).Parameters
        $getVm.ContainsKey('ResourceId') | Should -BeTrue
        $getVm.ContainsKey('Status') | Should -BeTrue
    }
}

Describe 'RunSessionCheck, RestartVm, GetPowerState and Sleep' {
    BeforeEach {
        $script:adapter = New-TestAdapter
        $script:vm = @{ Id = '/subscriptions/00000000-0000-0000-0000-000000000000/resourceGroups/rg/providers/Microsoft.Compute/virtualMachines/vm1' }
        $script:job = [pscustomobject]@{ Name = 'run-command' }
        Mock -ModuleName Tuxlet.Maintenance Invoke-AzVMRunCommand { $script:job }
        Mock -ModuleName Tuxlet.Maintenance Stop-Job -RemoveParameterType Job { }
        Mock -ModuleName Tuxlet.Maintenance Remove-Job -RemoveParameterType Job { }
    }

    It 'runs the script with RunShellScript as a job and returns only standard output' {
        Mock -ModuleName Tuxlet.Maintenance Wait-Job -RemoveParameterType Job { $script:job }
        Mock -ModuleName Tuxlet.Maintenance Receive-Job -RemoveParameterType Job {
            [pscustomobject]@{ Value = @(
                    [pscustomobject]@{ Code = 'ComponentStatus/StdOut/succeeded'; Message = '{"sshSessions":0}' }
                    [pscustomobject]@{ Code = 'ComponentStatus/StdErr/succeeded'; Message = 'stderr text is never returned' }
                ) }
        }

        $output = $adapter.RunSessionCheck($vm, "#!/bin/sh`nprintf x`n")

        $output | Should -Be '{"sshSessions":0}'
        Should -Invoke -ModuleName Tuxlet.Maintenance Invoke-AzVMRunCommand -Times 1 -Exactly -ParameterFilter {
            $ResourceId -eq $vm.Id -and $CommandId -eq 'RunShellScript' -and $ScriptString -eq "#!/bin/sh`nprintf x`n" -and $AsJob
        }
        Should -Invoke -ModuleName Tuxlet.Maintenance Wait-Job -Times 1 -Exactly -ParameterFilter { $Timeout -eq 60 }
        Should -Invoke -ModuleName Tuxlet.Maintenance Remove-Job -Times 1 -Exactly
    }

    It 'stops the job and throws TimeoutException when the script runs past 60 seconds' {
        Mock -ModuleName Tuxlet.Maintenance Wait-Job -RemoveParameterType Job { $null }
        Mock -ModuleName Tuxlet.Maintenance Receive-Job -RemoveParameterType Job { throw 'must not be read' }

        $thrown = $null
        try { $adapter.RunSessionCheck($vm, 'script') } catch { $thrown = $_.Exception.GetBaseException() }

        $thrown | Should -BeOfType [System.TimeoutException]
        Should -Invoke -ModuleName Tuxlet.Maintenance Stop-Job -Times 1 -Exactly
        Should -Invoke -ModuleName Tuxlet.Maintenance Remove-Job -Times 1 -Exactly
    }

    It 'restarts the VM by resource ID' {
        Mock -ModuleName Tuxlet.Maintenance Restart-AzVM { [pscustomobject]@{ Status = 'Succeeded' } }

        $null = $adapter.RestartVm($vm)

        Should -Invoke -ModuleName Tuxlet.Maintenance Restart-AzVM -Times 1 -Exactly -ParameterFilter { $Id -eq $vm.Id }
    }

    It 'reads the PowerState/* status code' {
        Mock -ModuleName Tuxlet.Maintenance Get-AzVM {
            [pscustomobject]@{ Statuses = @(
                    [pscustomobject]@{ Code = 'ProvisioningState/succeeded' }
                    [pscustomobject]@{ Code = 'PowerState/deallocated' }
                ) }
        }

        $adapter.GetPowerState($vm.Id) | Should -Be 'deallocated'
        Should -Invoke -ModuleName Tuxlet.Maintenance Get-AzVM -Times 1 -Exactly -ParameterFilter { $ResourceId -eq $vm.Id -and $Status }
    }

    It 'maps a missing VM to ItemNotFoundException and rethrows other errors' {
        Mock -ModuleName Tuxlet.Maintenance Get-AzVM { throw "ErrorCode: ResourceNotFound. The Resource 'vm1' was not found." }
        $thrown = $null
        try { $adapter.GetPowerState($vm) } catch { $thrown = $_.Exception.GetBaseException() }
        $thrown | Should -BeOfType [System.Management.Automation.ItemNotFoundException]

        Mock -ModuleName Tuxlet.Maintenance Get-AzVM { throw 'ErrorCode: AuthorizationFailed.' }
        $thrown = $null
        try { $adapter.GetPowerState($vm) } catch { $thrown = $_.Exception.GetBaseException() }
        $thrown | Should -Not -BeNullOrEmpty
        $thrown | Should -Not -BeOfType [System.Management.Automation.ItemNotFoundException]
    }

    It 'sleeps for the requested seconds' {
        Mock -ModuleName Tuxlet.Maintenance Start-Sleep { }

        $adapter.Sleep(30)

        Should -Invoke -ModuleName Tuxlet.Maintenance Start-Sleep -Times 1 -Exactly -ParameterFilter { $Seconds -eq 30 }
    }
}
