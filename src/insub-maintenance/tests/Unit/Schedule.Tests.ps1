BeforeAll {
    $moduleRoot = Join-Path $PSScriptRoot '..\..\Tuxlet.Maintenance'
    Import-Module (Join-Path $moduleRoot 'Tuxlet.Maintenance.psd1') -Force
}

Describe 'ConvertFrom-WindowSetting' {
    It 'parses a valid window' {
        InModuleScope Tuxlet.Maintenance {
            $window = ConvertFrom-WindowSetting -Value 'Sat 02:00 4h UTC'
            $window.dayOfWeek | Should -BeExactly 'Sat'
            $window.startUtc | Should -BeExactly '02:00'
            $window.durationHours | Should -Be 4
        }
    }

    It 'rejects <Value>' -TestCases @(
        @{ Value = 'Sunday 02:00 4h UTC' }
        @{ Value = 'sat 02:00 4h UTC' }
        @{ Value = 'Sat 02:00 0h UTC' }
        @{ Value = 'Sat 02:00 9h UTC' }
        @{ Value = 'Sat 24:00 4h UTC' }
        @{ Value = 'Sat 02:00 4h' }
        @{ Value = '' }
    ) {
        InModuleScope Tuxlet.Maintenance -Parameters @{ Value = $Value } {
            param($Value)
            ConvertFrom-WindowSetting -Value $Value | Should -BeNullOrEmpty
        }
    }
}

Describe 'Get-EffectiveWindow' {
    BeforeAll {
        $script:plan = @{
            maxIntervalDays = 7
            defaultWindow   = @{ dayOfWeek = 'Sat'; startUtc = '02:00'; durationHours = 4 }
        }
    }

    It 'uses a valid administrator window' {
        InModuleScope Tuxlet.Maintenance -Parameters @{ Plan = $script:plan } {
            param($Plan)
            $result = Get-EffectiveWindow -Plan $Plan -AdminTag 'Wed 22:00 2h UTC'
            $result.Source | Should -Be 'admin'
            $result.SettingStatus | Should -Be 'valid'
            $result.Window.dayOfWeek | Should -Be 'Wed'
        }
    }

    It 'falls back to the default when the tag is absent' {
        InModuleScope Tuxlet.Maintenance -Parameters @{ Plan = $script:plan } {
            param($Plan)
            $result = Get-EffectiveWindow -Plan $Plan -AdminTag $null
            $result.Source | Should -Be 'default'
            $result.SettingStatus | Should -Be 'absent'
        }
    }

    It 'treats an empty or unparseable tag as invalid' -TestCases @(@{ Tag = '' }, @{ Tag = 'Sat 02:00 9h UTC' }) {
        InModuleScope Tuxlet.Maintenance -Parameters @{ Plan = $script:plan; Tag = $Tag } {
            param($Plan, $Tag)
            $result = Get-EffectiveWindow -Plan $Plan -AdminTag $Tag
            $result.Source | Should -Be 'default'
            $result.SettingStatus | Should -Be 'invalid'
            $result.Window.dayOfWeek | Should -Be 'Sat'
        }
    }

    It 'rejects the administrator window when maxIntervalDays is 3' {
        $plan = @{ maxIntervalDays = 3; defaultWindow = $script:plan.defaultWindow }
        InModuleScope Tuxlet.Maintenance -Parameters @{ Plan = $plan } {
            param($Plan)
            $result = Get-EffectiveWindow -Plan $Plan -AdminTag 'Wed 22:00 2h UTC'
            $result.Source | Should -Be 'default'
            $result.SettingStatus | Should -Be 'invalid'
        }
    }
}

Describe 'Get-WindowOccurrence' {
    BeforeAll {
        $script:saturday = @{ dayOfWeek = 'Sat'; startUtc = '02:00'; durationHours = 4 }
    }

    It 'returns the occurrence when now is inside the window' {
        $now = [DateTimeOffset]::new(2026, 11, 28, 3, 0, 0, [TimeSpan]::Zero)
        InModuleScope Tuxlet.Maintenance -Parameters @{ Window = $script:saturday; Now = $now } {
            param($Window, $Now)
            $occurrence = Get-WindowOccurrence -Window $Window -Now $Now
            $occurrence.Start | Should -Be ([DateTimeOffset]::new(2026, 11, 28, 2, 0, 0, [TimeSpan]::Zero))
            $occurrence.End | Should -Be ([DateTimeOffset]::new(2026, 11, 28, 6, 0, 0, [TimeSpan]::Zero))
        }
    }

    It 'includes the start instant and excludes the end instant' {
        $start = [DateTimeOffset]::new(2026, 11, 28, 2, 0, 0, [TimeSpan]::Zero)
        InModuleScope Tuxlet.Maintenance -Parameters @{ Window = $script:saturday; Start = $start } {
            param($Window, $Start)
            (Get-WindowOccurrence -Window $Window -Now $Start).Start | Should -Be $Start
            Get-WindowOccurrence -Window $Window -Now $Start.AddHours(4) | Should -BeNullOrEmpty
        }
    }

    It 'returns nothing before or after the window' -TestCases @(
        @{ Now = [DateTimeOffset]::new(2026, 11, 28, 1, 59, 0, [TimeSpan]::Zero) }
        @{ Now = [DateTimeOffset]::new(2026, 11, 28, 6, 30, 0, [TimeSpan]::Zero) }
        @{ Now = [DateTimeOffset]::new(2026, 11, 25, 3, 0, 0, [TimeSpan]::Zero) }
    ) {
        InModuleScope Tuxlet.Maintenance -Parameters @{ Window = $script:saturday; Now = $Now } {
            param($Window, $Now)
            Get-WindowOccurrence -Window $Window -Now $Now | Should -BeNullOrEmpty
        }
    }

    It 'handles a window that crosses the week boundary' {
        $window = @{ dayOfWeek = 'Sat'; startUtc = '22:00'; durationHours = 8 }
        $sundayMorning = [DateTimeOffset]::new(2026, 11, 29, 5, 0, 0, [TimeSpan]::Zero)
        InModuleScope Tuxlet.Maintenance -Parameters @{ Window = $window; Now = $sundayMorning } {
            param($Window, $Now)
            $occurrence = Get-WindowOccurrence -Window $Window -Now $Now
            $occurrence.Start | Should -Be ([DateTimeOffset]::new(2026, 11, 28, 22, 0, 0, [TimeSpan]::Zero))
            $occurrence.End | Should -Be ([DateTimeOffset]::new(2026, 11, 29, 6, 0, 0, [TimeSpan]::Zero))
        }
    }

    It 'normalizes a non-UTC now to UTC' {
        $now = [DateTimeOffset]::new(2026, 11, 27, 19, 0, 0, [TimeSpan]::FromHours(-8))
        InModuleScope Tuxlet.Maintenance -Parameters @{ Window = $script:saturday; Now = $now } {
            param($Window, $Now)
            $occurrence = Get-WindowOccurrence -Window $Window -Now $Now
            $occurrence.Start.Offset | Should -Be ([TimeSpan]::Zero)
            $occurrence.Start | Should -Be ([DateTimeOffset]::new(2026, 11, 28, 2, 0, 0, [TimeSpan]::Zero))
        }
    }
}

Describe 'Get-RunId' {
    It 'formats {subscriptionId}:{yyyyMMddTHHmmZ} with a lowercase subscription' {
        $start = [DateTimeOffset]::new(2026, 11, 28, 2, 0, 0, [TimeSpan]::Zero)
        InModuleScope Tuxlet.Maintenance -Parameters @{ Start = $start } {
            param($Start)
            $runId = Get-RunId -SubscriptionId '0000000A-0000-0000-0000-000000000000' -Start $Start
            $runId | Should -BeExactly '0000000a-0000-0000-0000-000000000000:20261128T0200Z'
            $runId | Should -MatchExactly '^[0-9a-f-]{36}:[0-9]{8}T[0-9]{4}Z$'
        }
    }
}

Describe 'Get-VmRowKey' {
    It 'is stable under case changes and key-safe' {
        InModuleScope Tuxlet.Maintenance {
            $lower = Get-VmRowKey -VmId '/subscriptions/00000000-0000-0000-0000-000000000000/resourceGroups/rg-dev/providers/Microsoft.Compute/virtualMachines/vm1'
            $upper = Get-VmRowKey -VmId '/SUBSCRIPTIONS/00000000-0000-0000-0000-000000000000/RESOURCEGROUPS/RG-DEV/PROVIDERS/MICROSOFT.COMPUTE/VIRTUALMACHINES/VM1'
            $lower | Should -BeExactly $upper
            $lower | Should -MatchExactly '^[0-9a-f]{64}$'
        }
    }

    It 'differs between VMs' {
        InModuleScope Tuxlet.Maintenance {
            $a = Get-VmRowKey -VmId '/subscriptions/x/resourceGroups/rg/providers/Microsoft.Compute/virtualMachines/vm1'
            $b = Get-VmRowKey -VmId '/subscriptions/x/resourceGroups/rg/providers/Microsoft.Compute/virtualMachines/vm2'
            $a | Should -Not -Be $b
        }
    }
}
