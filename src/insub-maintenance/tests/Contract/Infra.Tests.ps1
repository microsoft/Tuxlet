BeforeAll {
    $script:root = Join-Path $PSScriptRoot '..\..'
    $script:repoRoot = Join-Path $script:root '..\..'
    $script:contracts = Join-Path $script:repoRoot 'specs\001-insub-maintenance-operator\contracts'
    $script:mainBicep = Join-Path $script:root 'infra\main.bicep'
    $script:paramsExample = Join-Path $script:root 'infra\main.bicepparam.example'
    $script:runbook = Join-Path $script:root 'runbooks\Start-TuxletMaintenance.ps1'

    $script:nonTaggableTypes = @(
        'Microsoft.Authorization/roleDefinitions'
        'Microsoft.Authorization/roleAssignments'
        'Microsoft.Resources/deployments'
        'Microsoft.Storage/storageAccounts/tableServices'
        'Microsoft.Storage/storageAccounts/tableServices/tables'
        'Microsoft.Automation/automationAccounts/variables'
        'Microsoft.Automation/automationAccounts/schedules'
        'Microsoft.Automation/automationAccounts/jobSchedules'
        # The 2024-10-23 packages type exposes tags only under a malformed 'allOf' property.
        'Microsoft.Automation/automationAccounts/runtimeEnvironments/packages'
    )
    $script:storageTableDataContributorId = '0a9a7e1f-b9d0-4cc4-a60d-0319b160aaa3'

    function Find-BicepCli {
        $command = Get-Command bicep -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($command) {
            return $command.Source
        }
        $candidates = @(
            if ($env:LOCALAPPDATA) { Join-Path $env:LOCALAPPDATA 'Programs\Bicep CLI\bicep.exe' }
            if ($env:LOCALAPPDATA) { Join-Path $env:LOCALAPPDATA 'Microsoft\WinGet\Links\bicep.exe' }
            if ($env:ProgramFiles) { Join-Path $env:ProgramFiles 'Bicep CLI\bicep.exe' }
            Join-Path $HOME '.azure\bin\bicep.exe'
            Join-Path $HOME '.azure/bin/bicep'
        )
        $candidates | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Select-Object -First 1
    }

    function Invoke-BicepCli {
        param([Parameter(Mandatory)] [string[]]$Arguments)

        $output = & $script:bicep @Arguments 2>&1
        [pscustomobject]@{
            ExitCode = $LASTEXITCODE
            Stdout   = (@($output | Where-Object { $_ -isnot [System.Management.Automation.ErrorRecord] }) -join "`n")
            Stderr   = @($output | Where-Object { $_ -is [System.Management.Automation.ErrorRecord] } | ForEach-Object { "$_" } | Where-Object { $_.Trim() })
        }
    }

    function Skip-WithoutBicep {
        if (-not $script:bicep) {
            Set-ItResult -Skipped -Because 'the Bicep CLI was not found on PATH or under %LOCALAPPDATA%\Programs\Bicep CLI, %ProgramFiles%\Bicep CLI or ~/.azure/bin (install: winget install Microsoft.Bicep)'
        }
    }

    function Get-ResourceList {
        param($Resources)

        if ($null -eq $Resources) {
            return
        }
        if ($Resources -is [System.Collections.IDictionary]) {
            $Resources.Values
        }
        else {
            $Resources
        }
    }

    # Every resource in the template and its nested module deployments, with the context needed
    # to resolve parameters('x') through the deployment chain.
    function Get-TemplateResource {
        param($Template, $Context)

        foreach ($resource in Get-ResourceList $Template.resources) {
            [pscustomobject]@{ Resource = $resource; Context = $Context }
            if ($resource.type -eq 'Microsoft.Resources/deployments' -and $resource.properties.template) {
                $inner = @{ Template = $resource.properties.template; Deployment = $resource; Parent = $Context }
                Get-TemplateResource -Template $resource.properties.template -Context $inner
            }
        }
    }

    function Resolve-TemplateValue {
        param($Value, $Context)

        if ($Value -is [string]) {
            if ($Value -match "^\[variables\('([^']+)'\)\]$") {
                $name = $Matches[1]
                return Resolve-TemplateValue -Value $Context.Template.variables[$name] -Context $Context
            }
            if ($Value -match "^\[parameters\('([^']+)'\)\]$" -and $Context.Deployment) {
                $name = $Matches[1]
                $passed = $Context.Deployment.properties.parameters[$name]
                if ($passed) {
                    return Resolve-TemplateValue -Value $passed.value -Context $Context.Parent
                }
            }
        }
        $Value
    }

    function Get-JsonBlock {
        param([Parameter(Mandatory)] [string]$Path)

        $text = Get-Content -Raw -LiteralPath $Path
        foreach ($match in [regex]::Matches($text, '(?ms)^(?<lead>[^\r\n]*)\r?\n\r?\n```json\r?\n(?<body>.*?)^```')) {
            [pscustomobject]@{ Lead = $match.Groups['lead'].Value; Json = $match.Groups['body'].Value | ConvertFrom-Json -AsHashtable }
        }
    }

    function Get-RoleDefinitionFor {
        param([string]$RoleDefinitionIdExpression)

        @($script:roleDefinitions | Where-Object {
                $nameExpression = $_.Resource.name.TrimStart('[').TrimEnd(']')
                $RoleDefinitionIdExpression.Contains($nameExpression)
            })
    }

    $script:bicep = Find-BicepCli
    if ($script:bicep) {
        $script:build = Invoke-BicepCli -Arguments @('build', $script:mainBicep, '--stdout')
        if ($script:build.ExitCode -ne 0) {
            throw "bicep build failed ($($script:build.ExitCode)): $($script:build.Stderr -join "`n")"
        }
        $script:templateJson = $script:build.Stdout
        $script:template = $script:templateJson | ConvertFrom-Json -AsHashtable
        $rootContext = @{ Template = $script:template; Deployment = $null; Parent = $null }
        $script:resources = @(Get-TemplateResource -Template $script:template -Context $rootContext)
        $script:roleDefinitions = @($script:resources | Where-Object { $_.Resource.type -eq 'Microsoft.Authorization/roleDefinitions' })
        $script:roleAssignments = @($script:resources | Where-Object { $_.Resource.type -eq 'Microsoft.Authorization/roleAssignments' })
    }
}

Describe 'Automation module packaging' {
    It 'produces byte-identical complete module archives with the required top-level folder' {
        $builder = Join-Path $script:root 'infra\New-MaintenancePackage.ps1'
        $scratch = Join-Path $script:root ".package-validation-$([guid]::NewGuid().ToString('N'))"
        $null = New-Item -ItemType Directory -Path $scratch
        try {
            $first = & $builder -OutputPath (Join-Path $scratch 'first.zip')
            $second = & $builder -OutputPath (Join-Path $scratch 'second.zip')
            $first.Hash | Should -BeExactly $second.Hash

            $zip = [IO.Compression.ZipFile]::OpenRead($first.Path)
            try {
                $names = @($zip.Entries.FullName)
                $names | Should -Contain 'Tuxlet.Maintenance/Tuxlet.Maintenance.psd1'
                $names | Should -Contain 'Tuxlet.Maintenance/Tuxlet.Maintenance.psm1'
                $source = Join-Path $script:root 'Tuxlet.Maintenance'
                $expected = @(Get-ChildItem -LiteralPath $source -Recurse -File | ForEach-Object {
                    'Tuxlet.Maintenance/' + [IO.Path]::GetRelativePath($source, $_.FullName).Replace('\', '/')
                } | Sort-Object)
                @($names | Sort-Object) | Should -Be $expected
            }
            finally {
                $zip.Dispose()
            }
        }
        finally {
            Remove-Item -LiteralPath $scratch -Recurse -Force
        }
    }
}

Describe 'Infrastructure (quickstart A4)' {
    It 'builds and lints with no warnings or errors' {
        Skip-WithoutBicep
        $script:build.Stderr | Should -BeNullOrEmpty
        $lint = Invoke-BicepCli -Arguments @('lint', $script:mainBicep)
        $lint.ExitCode | Should -Be 0
        @($lint.Stderr) + @($lint.Stdout | Where-Object { $_ }) | Should -BeNullOrEmpty
    }

    It 'defines the operator role with exactly the contract permissions, assigned at subscription scope' {
        Skip-WithoutBicep
        $contract = @(Get-JsonBlock (Join-Path $script:contracts 'operator-role.md') | Where-Object { $_.Json.Contains('actions') })
        $contract.Count | Should -Be 1
        $expected = $contract[0].Json

        $operatorRoles = @($script:roleDefinitions | Where-Object { $_.Resource.properties.roleName -match 'Tuxlet Maintenance Operator' })
        $operatorRoles.Count | Should -Be 1
        $role = $operatorRoles[0].Resource
        $role.properties.permissions.Count | Should -Be 1
        $permissions = $role.properties.permissions[0]
        foreach ($key in 'actions', 'notActions', 'dataActions', 'notDataActions') {
            $actual = @($permissions[$key] | Sort-Object)
            $wanted = @($expected[$key] | Sort-Object)
            $actual.Count | Should -Be $wanted.Count -Because "$key must match operator-role.md"
            for ($i = 0; $i -lt $wanted.Count; $i++) {
                $actual[$i] | Should -BeExactly $wanted[$i] -Because "$key must match operator-role.md"
            }
        }
        $role.properties.assignableScopes | Should -Be @('[subscription().id]')

        $roleName = $role.name.TrimStart('[').TrimEnd(']')
        $assignments = @($script:roleAssignments | Where-Object { $_.Resource.properties.roleDefinitionId.Contains($roleName) })
        $assignments.Count | Should -Be 1
        $assignments[0].Context.Deployment | Should -BeNullOrEmpty -Because 'the assignment is made by the subscription-scope template'
        $assignments[0].Resource.scope | Should -BeNullOrEmpty -Because 'no scope override means the subscription'
        $script:template.'$schema' | Should -Match 'subscriptionDeploymentTemplate'
        $assignments[0].Resource.properties.principalId | Should -Match 'operatorPrincipalId'
    }

    It 'grants the operator table-scoped data access matching the contract on <Table>' -TestCases @(
        @{ Table = 'vmresults'; Lead = '`vmresults`' }
        @{ Table = 'runs'; Lead = '`runs`' }
    ) {
        Skip-WithoutBicep
        $contract = @(Get-JsonBlock (Join-Path $script:contracts 'operator-role.md') | Where-Object { $_.Lead.StartsWith($Lead) })
        $contract.Count | Should -Be 1
        $expected = @($contract[0].Json.dataActions | Sort-Object)

        $assignments = @($script:roleAssignments | Where-Object {
                $_.Resource.scope -match 'tableServices/tables' -and $_.Resource.scope -match "'$Table'\)\]$"
            })
        $assignments.Count | Should -BeGreaterThan 0
        $granted = foreach ($assignment in $assignments) {
            $assignment.Resource.properties.principalId | Should -Match "reference\('identity'\)\.principalId"
            $roleId = Resolve-TemplateValue -Value $assignment.Resource.properties.roleDefinitionId -Context $assignment.Context
            $definitions = @(Get-RoleDefinitionFor $roleId)
            $definitions.Count | Should -Be 1 -Because "assignment on $Table must use a role defined in this template"
            foreach ($permission in $definitions[0].Resource.properties.permissions) {
                @($permission.actions) | Should -BeNullOrEmpty
                $permission.dataActions
            }
        }
        $granted = @($granted | Sort-Object -Unique)
        $granted.Count | Should -Be $expected.Count
        for ($i = 0; $i -lt $expected.Count; $i++) {
            $granted[$i] | Should -BeExactly $expected[$i]
        }
        if ($Table -eq 'vmresults') {
            $granted | Should -Not -Contain 'Microsoft.Storage/storageAccounts/tableServices/tables/entities/update/action'
        }
    }

    It 'assigns the data-plane roles only at table scope' {
        Skip-WithoutBicep
        $dataRoles = @($script:roleDefinitions | Where-Object { @($_.Resource.properties.permissions | ForEach-Object { $_.dataActions }).Count -gt 0 })
        $dataRoles.Count | Should -BeGreaterThan 0
        foreach ($assignment in $script:roleAssignments) {
            $roleId = Resolve-TemplateValue -Value $assignment.Resource.properties.roleDefinitionId -Context $assignment.Context
            $definition = @(Get-RoleDefinitionFor $roleId)
            if ($definition.Count -and $dataRoles -contains $definition[0]) {
                $assignment.Resource.scope | Should -Match 'tableServices/tables' -Because "$($assignment.Resource.name) grants a data-plane role"
            }
            if ($assignment.Resource.properties.principalId -match "reference\('identity'\)") {
                $assignment.Resource.scope | Should -Match 'tableServices/tables' -Because 'the operator has no account-wide data access'
            }
        }
    }

    It 'grants no delete and no Storage Table Data Contributor' {
        Skip-WithoutBicep
        $script:templateJson | Should -Not -Match 'entities/delete'
        $script:templateJson | Should -Not -Match $script:storageTableDataContributorId
        $script:templateJson | Should -Not -Match 'Storage Table Data Contributor'
        foreach ($definition in $script:roleDefinitions) {
            foreach ($permission in $definition.Resource.properties.permissions) {
                @($permission.actions) + @($permission.dataActions) | Where-Object { $_ -match '\*|delete' } | Should -BeNullOrEmpty
            }
        }
    }

    It 'gives administrators Storage Table Data Reader on the storage account' {
        Skip-WithoutBicep
        $readers = @($script:roleAssignments | Where-Object { $_.Resource.properties.roleDefinitionId -match 'storageTableDataReaderRoleId' })
        $readers.Count | Should -Be 1
        $readers[0].Resource.copy.count | Should -Match "adminPrincipalIds"
        $readers[0].Resource.scope | Should -Match "resourceId\('Microsoft\.Storage/storageAccounts', "
        Resolve-TemplateValue -Value $readers[0].Resource.properties.roleDefinitionId -Context $readers[0].Context |
            Should -Match '76199698-9eea-4c19-bc75-cec21354c6b6'
    }

    It 'creates no network resources or public IP' {
        Skip-WithoutBicep
        $script:resources | Where-Object { $_.Resource.type -like 'Microsoft.Network/*' } | Should -BeNullOrEmpty
        $script:templateJson | Should -Not -Match 'publicIPAddresses'
    }

    It 'hardens the storage account' {
        Skip-WithoutBicep
        $accounts = @($script:resources | Where-Object { $_.Resource.type -eq 'Microsoft.Storage/storageAccounts' })
        $accounts.Count | Should -Be 1
        $properties = $accounts[0].Resource.properties
        $properties.allowSharedKeyAccess | Should -BeOfType [bool]
        $properties.allowSharedKeyAccess | Should -BeFalse
        $properties.minimumTlsVersion | Should -BeExactly 'TLS1_2'
        $properties.supportsHttpsTrafficOnly | Should -BeTrue
        $tables = @($script:resources | Where-Object { $_.Resource.type -eq 'Microsoft.Storage/storageAccounts/tableServices/tables' } |
                ForEach-Object { $_.Resource.name -replace "^.*'([^']+)'\)\]$", '$1' } | Sort-Object)
        $tables | Should -Be @('runs', 'vmresults')
    }

    It 'tags every taggable resource with owner, deployment and component' {
        Skip-WithoutBicep
        $script:template.parameters.ownerId.Contains('defaultValue') | Should -BeFalse -Because 'the owner is a required parameter'
        $checked = 0
        foreach ($entry in $script:resources) {
            if ($script:nonTaggableTypes -contains $entry.Resource.type) {
                continue
            }
            $checked++
            $tags = Resolve-TemplateValue -Value $entry.Resource.tags -Context $entry.Context
            $tags | Should -BeOfType [System.Collections.IDictionary] -Because "$($entry.Resource.type) must be tagged"
            $tags['tuxlet-owner'] | Should -BeExactly "[parameters('ownerId')]" -Because $entry.Resource.type
            $tags['tuxlet-deployment'] | Should -BeExactly "[parameters('deploymentId')]" -Because $entry.Resource.type
            $tags['tuxlet-component'] | Should -BeExactly 'insub-maintenance' -Because $entry.Resource.type
        }
        $checked | Should -BeGreaterThan 0
    }

    It 'creates every Automation variable the runbook and admin-settings contract name' {
        Skip-WithoutBicep
        $declared = @($script:resources | Where-Object { $_.Resource.type -eq 'Microsoft.Automation/automationAccounts/variables' } |
                ForEach-Object { $_.Resource.name -replace "^.*'([^']+)'\)\]$", '$1' })

        $runbookText = Get-Content -Raw -LiteralPath $script:runbook
        $required = @([regex]::Matches($runbookText, "Get-AutomationVariable -Name '([^']+)'") | ForEach-Object { $_.Groups[1].Value })
        $optional = @([regex]::Matches($runbookText, 'foreach \(\$name in ([^)]+)\)') |
                ForEach-Object { [regex]::Matches($_.Groups[1].Value, "'([^']+)'") } | ForEach-Object { $_.Groups[1].Value })
        $settings = Get-Content -Raw -LiteralPath (Join-Path $script:contracts 'admin-settings.md')
        $pinSection = ($settings -split '(?m)^## ')[-1]
        $contract = @([regex]::Matches($pinSection, '(?m)^\| `([A-Za-z]+)` \|') | ForEach-Object { $_.Groups[1].Value })

        $required.Count | Should -BeGreaterThan 0
        $contract.Count | Should -BeGreaterThan 0
        foreach ($name in @($required) + @($contract) + @($optional) | Sort-Object -Unique) {
            $declared | Should -Contain $name
        }
    }

    It 'runs the runbook hourly on the PowerShell 7.4 runtime as the operator identity' {
        Skip-WithoutBicep
        $byType = { param($Type) $script:resources | Where-Object { $_.Resource.type -eq $Type } | ForEach-Object Resource }
        $runtime = @(& $byType 'Microsoft.Automation/automationAccounts/runtimeEnvironments')
        $runtime.Count | Should -Be 1
        $runtime[0].properties.runtime.language | Should -BeExactly 'PowerShell'
        $runtime[0].properties.runtime.version | Should -BeExactly '7.4'
        $azVersion = Resolve-TemplateValue -Value $runtime[0].properties.defaultPackages.Az -Context ($script:resources |
                Where-Object { $_.Resource.type -eq 'Microsoft.Automation/automationAccounts/runtimeEnvironments' }).Context
        $azVersion | Should -BeExactly "[parameters('azPackageVersion')]"
        $script:template.parameters.azPackageVersion.defaultValue | Should -BeExactly '12.3.0'

        $runbook = @(& $byType 'Microsoft.Automation/automationAccounts/runbooks')
        $runbook.Count | Should -Be 1
        $runbook[0].properties.runtimeEnvironment | Should -BeExactly 'tuxlet-powershell-7-4'
        $runbook[0].properties.publishContentLink.uri | Should -BeExactly "[parameters('runbookContentUri')]"
        $packages = @(& $byType 'Microsoft.Automation/automationAccounts/runtimeEnvironments/packages')
        $customModule = @($packages | Where-Object { $_.name -match "'Tuxlet\.Maintenance'\)\]$" })
        $customModule.Count | Should -Be 1
        $customModule[0].properties.contentLink.uri | Should -BeExactly "[parameters('moduleContentUri')]"
        $customModule[0].dependsOn | Should -Contain 'azPackages'
        $accountsPackage = @($packages | Where-Object { $_.name -match "'Az\.Accounts'\)\]$" })
        $accountsPackage.Count | Should -Be 1
        $accountsPackage[0].properties.contentLink.uri | Should -BeExactly 'https://www.powershellgallery.com/api/v2/package/Az.Accounts/5.5.3'
        $dependencies = @($packages | Where-Object { $_.copy.name -eq 'azPackages' })
        $dependencies.Count | Should -Be 1
        $dependencies[0].dependsOn | Should -Contain 'azAccountsPackage'
        $dependencyContext = ($script:resources | Where-Object { $_.Resource -eq $dependencies[0] }).Context
        $pins = $dependencyContext.Template.variables.azDependencies
        @($pins.name) | Should -Be @('Az.Compute', 'Az.ResourceGraph', 'Az.Resources')
        @($pins.version) | Should -Be @('11.9.0', '1.3.0', '10.2.0')

        $schedule = @(& $byType 'Microsoft.Automation/automationAccounts/schedules')
        $schedule.Count | Should -Be 1
        $schedule[0].properties.frequency | Should -BeExactly 'Hour'
        $schedule[0].properties.interval | Should -Be 1
        $jobs = @(& $byType 'Microsoft.Automation/automationAccounts/jobSchedules')
        $jobs.Count | Should -Be 1
        $jobs[0].properties.runbook.name | Should -BeExactly 'Start-TuxletMaintenance'
        $job = $script:resources | Where-Object { $_.Resource.type -eq 'Microsoft.Automation/automationAccounts/jobSchedules' }
        Resolve-TemplateValue -Value $jobs[0].properties.parameters.SubscriptionId -Context $job.Context |
            Should -BeExactly '[subscription().subscriptionId]'
        $schedule[0].name | Should -Match ([regex]::Escape("'$($jobs[0].properties.schedule.name)')]"))

        $account = @(& $byType 'Microsoft.Automation/automationAccounts')
        $account.Count | Should -Be 1
        $account[0].identity.type | Should -BeExactly 'UserAssigned'
        $identity = @(& $byType 'Microsoft.ManagedIdentity/userAssignedIdentities')
        $identity.Count | Should -Be 1
        $identity[0].name | Should -BeExactly 'tuxlet-maint-operator'
    }

    It 'activates the schedule only after operator imports, settings and role assignments complete' {
        Skip-WithoutBicep
        $job = $script:resources | Where-Object { $_.Resource.type -eq 'Microsoft.Automation/automationAccounts/jobSchedules' }
        $job.Context.Deployment.dependsOn | Should -Contain 'operatorAssignment'
        $job.Context.Deployment.dependsOn | Should -Contain 'operator'
        $job.Context.Deployment.condition | Should -BeExactly "[parameters('scheduleEnabled')]"
        $script:template.parameters.scheduleEnabled.defaultValue | Should -BeFalse -Because 'initial deployment must not attach the hourly job before integration checks'
        $job.Context.Deployment | Should -Not -BeNullOrEmpty
        $job.Context.Parent.Deployment | Should -BeNullOrEmpty -Because 'schedule activation is ordered at subscription scope'
    }

    It 'ships a parameters example with placeholders only and every required parameter' {
        Skip-WithoutBicep
        $text = Get-Content -Raw -LiteralPath $script:paramsExample
        $text | Should -Match "(?m)^using 'main\.bicep'"
        $guids = [regex]::Matches($text, '[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}') | ForEach-Object Value
        $guids | Where-Object { $_ -ne '00000000-0000-0000-0000-000000000000' } | Should -BeNullOrEmpty
        foreach ($name in $script:template.parameters.Keys) {
            if (-not $script:template.parameters[$name].Contains('defaultValue')) {
                $text | Should -Match "(?m)^param $name = " -Because "$name is required"
            }
        }
    }
}
