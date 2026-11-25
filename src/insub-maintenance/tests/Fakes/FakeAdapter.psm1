# Fake maintenance adapter for tests. All shared state is a tree of ConcurrentDictionary and
# ConcurrentQueue objects, so it can cross ForEach-Object -Parallel runspaces by reference
# (research R10). Script methods are created per runspace by New-FakeAdapter.

$script:Ordinal = [System.StringComparer]::Ordinal
$script:IgnoreCase = [System.StringComparer]::OrdinalIgnoreCase
$script:KeySeparator = [string][char]0x1F

function New-FakeMap {
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Test fake; builds in-memory objects only.')]
    param([System.StringComparer]$Comparer = $script:IgnoreCase)
    , [System.Collections.Concurrent.ConcurrentDictionary[string, object]]::new($Comparer)
}

function ConvertTo-FakeStored {
    param([AllowNull()][object]$Value)
    if ($null -eq $Value) { return $null }
    if ($Value -is [System.Collections.IDictionary]) {
        $map = New-FakeMap -Comparer $script:IgnoreCase
        foreach ($key in @($Value.Keys)) {
            $map[[string]$key] = ConvertTo-FakeStored -Value $Value[$key]
        }
        return , $map
    }
    if ($Value -is [string]) { return $Value }
    if ($Value -is [System.Collections.IEnumerable]) {
        $items = [System.Collections.Generic.List[object]]::new()
        foreach ($item in $Value) { $items.Add((ConvertTo-FakeStored -Value $item)) }
        return , $items.ToArray()
    }
    return $Value
}

function ConvertFrom-FakeStored {
    param([AllowNull()][object]$Value)
    if ($null -eq $Value) { return $null }
    if ($Value -is [System.Collections.IDictionary]) {
        $table = @{}
        foreach ($key in @($Value.Keys)) {
            $table[[string]$key] = ConvertFrom-FakeStored -Value $Value[$key]
        }
        return $table
    }
    if ($Value -is [string]) { return $Value }
    if ($Value -is [System.Collections.IEnumerable]) {
        $items = [System.Collections.Generic.List[object]]::new()
        foreach ($item in $Value) { $items.Add((ConvertFrom-FakeStored -Value $item)) }
        return , $items.ToArray()
    }
    return $Value
}

function Resolve-FakeVmId {
    param([object]$Vm)
    if ($Vm -is [string]) { return $Vm }
    if ($Vm -is [System.Collections.IDictionary]) { return [string]$Vm['Id'] }
    return [string]$Vm.Id
}

function Get-FakeVmEntry {
    param($State, [string]$VmId)
    $entry = $null
    if (-not $State['Vms'].TryGetValue($VmId, [ref]$entry) -or $entry['Deleted']) {
        throw [System.Management.Automation.ItemNotFoundException]::new("NotFound: VM '$VmId' does not exist.")
    }
    # A restarting VM reaches 'running' once the clock passes RunningAt.
    if ($entry['PowerState'] -eq 'starting' -and $null -ne $entry['RunningAt'] -and
        [DateTimeOffset]$State['Now'] -ge [DateTimeOffset]$entry['RunningAt']) {
        $entry['PowerState'] = 'running'
        $entry['RunningAt'] = $null
    }
    $entry
}

function Get-FakeFault {
    # Consumes and returns the first matching fault, or $null. A Block fault parks the calling
    # runspace on its gate (outside the faults lock), then lets the call proceed normally.
    param($State, [string]$Label, [string]$Method, [string]$Target)
    $faults = $State['Faults']
    $found = $null
    [System.Threading.Monitor]::Enter($faults)
    try {
        foreach ($key in @($faults.Keys | Sort-Object)) {
            $fault = $faults[$key]
            if ($fault['Method'] -ne $Method) { continue }
            if ($Target -notlike $fault['Target']) { continue }
            if ($fault['Label'] -and $fault['Label'] -cne $Label) { continue }
            $remaining = [int]$fault['Remaining']
            if ($remaining -eq 0) { continue }
            $skip = [int]$fault['Skip']
            if ($skip -gt 0) {
                $fault['Skip'] = $skip - 1
                continue
            }
            if ($remaining -gt 0) { $fault['Remaining'] = $remaining - 1 }
            $found = @{ Mode = [string]$fault['Mode']; Message = [string]$fault['Message']; Gate = [string]$fault['Gate'] }
            break
        }
    }
    finally {
        [System.Threading.Monitor]::Exit($faults)
    }
    if ($null -ne $found -and $found.Mode -eq 'Block') {
        $gate = $State['Gates'][$found.Gate]
        $gate['Holder'] = $Label
        $gate['Reached'].Set()
        if (-not $gate['Release'].Wait([TimeSpan]::FromSeconds([int]$gate['TimeoutSeconds']))) {
            throw [System.TimeoutException]::new("Fake gate '$($found.Gate)' was never opened.")
        }
        return $null
    }
    $found
}

function Add-FakeTime {
    # Advances the shared clock atomically, so parallel runspaces never lose an advance.
    param($State, [TimeSpan]$By)
    [System.Threading.Monitor]::Enter($State)
    try {
        $State['Now'] = ([DateTimeOffset]$State['Now']).Add($By)
    }
    finally {
        [System.Threading.Monitor]::Exit($State)
    }
}

function New-FakeFaultException {
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Test fake; builds in-memory objects only.')]
    param([hashtable]$Fault, [string]$Method)
    $message = if ($Fault.Message) { $Fault.Message } else { "Injected $($Fault.Mode) fault in $Method." }
    if ($Fault.Mode -eq 'Timeout') {
        return [System.TimeoutException]::new($message)
    }
    [System.InvalidOperationException]::new($message)
}

function Write-FakeCall {
    param($State, [string]$Label, [string]$Method, [string]$Target, $Fault)
    $State['Calls'].Enqueue(@{
            Method = $Method
            Target = $Target
            At     = $State['Now']
            Fault  = if ($Fault) { $Fault.Mode } else { $null }
            Label  = $Label
        })
}

function Write-FakeMutation {
    param($State, [string]$Label, [string]$Method, [string]$VmId, $Fault, [string]$Table, [string]$PartitionKey, [string]$RowKey)
    $State['MutationLog'].Enqueue(@{
            Method       = $Method
            VmId         = $VmId
            At           = $State['Now']
            Table        = $Table
            PartitionKey = $PartitionKey
            RowKey       = $RowKey
            Fault        = if ($Fault) { $Fault.Mode } else { $null }
            Label        = $Label
        })
}

function New-FakeETag {
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Test fake; builds in-memory objects only.')]
    param()
    'W/"{0}"' -f [guid]::NewGuid().ToString('N')
}

function Get-FakeTableKey {
    param([string]$PartitionKey, [string]$RowKey)
    $PartitionKey + $script:KeySeparator + $RowKey
}

function Get-FakeTable {
    param($State, [string]$Table)
    , $State['Tables'].GetOrAdd($Table, (New-FakeMap -Comparer $script:Ordinal))
}

function Assert-FakeEntity {
    param($Entity)
    if ($Entity -isnot [System.Collections.IDictionary] -or
        [string]::IsNullOrEmpty([string]$Entity['PartitionKey']) -or
        $null -eq $Entity['RowKey']) {
        throw [System.ArgumentException]::new('Entity must be a dictionary with PartitionKey and RowKey.')
    }
}

function New-FakeStoredEntity {
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Test fake; builds in-memory objects only.')]
    param($Entity)
    $stored = ConvertTo-FakeStored -Value $Entity
    $null = $stored.TryRemove('ETag', [ref]$null)
    $stored['ETag'] = New-FakeETag
    , $stored
}

function New-FakeState {
    <#
    .SYNOPSIS
        Creates the shared fake state: clock, identity, subscription tags, VMs, HTTP routes,
        tables, faults, the mutation log and the call log.
    #>
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Test fake; builds in-memory objects only.')]
    [CmdletBinding()]
    param(
        [DateTimeOffset]$Now = [DateTimeOffset]::new(2026, 11, 28, 3, 0, 0, [TimeSpan]::Zero),
        [string]$Identity = '00000000-0000-0000-0000-0000000000a1'
    )

    $state = New-FakeMap
    $state['Now'] = $Now
    $state['Identity'] = $Identity
    $state['SubscriptionTags'] = New-FakeMap
    $state['Vms'] = New-FakeMap
    $state['HttpRoutes'] = New-FakeMap -Comparer $script:Ordinal
    $state['Tables'] = New-FakeMap -Comparer $script:Ordinal
    $state['Faults'] = New-FakeMap -Comparer $script:Ordinal
    $state['Gates'] = New-FakeMap -Comparer $script:Ordinal
    $state['MutationLog'] = [System.Collections.Concurrent.ConcurrentQueue[object]]::new()
    $state['Calls'] = [System.Collections.Concurrent.ConcurrentQueue[object]]::new()
    , $state
}

function Add-FakeVm {
    <#
    .SYNOPSIS
        Adds a VM to the fake state. PendingPatches are hashtables with Name, Classification and
        RequiresReboot.
    .DESCRIPTION
        Behaviour switches (all stored on the VM map, so tests may also change them later):
        - GraphPowerState: the power state GetVms reports instead of PowerState (a stale listing).
        - Deleted: GetVms still lists the VM; every other VM method throws NotFound.
        - InstallMinutes: InstallPatches advances the clock by this much when it applies at least one
          patch; an install with nothing to do is instant.
        - AfterInstall: 'stopped', 'deallocated' or 'deleted'; InstallPatches applies, then the VM
          ends in that state (a developer acting mid-run).
        - SessionCheckOutput: RunSessionCheck returns this text instead of the JSON count.
        - SessionCheckSeconds: RunSessionCheck advances the clock by this much.
        - RestartSeconds: after RestartVm the VM is 'starting' for this long; -1 means it never
          returns to running. 0 (default) keeps it running.
    #>
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)] $State,
        [Parameter(Mandatory)] [string]$Id,
        [string]$PowerState = 'running',
        [hashtable]$Tags = @{},
        [hashtable]$ImageReference = @{ Publisher = 'Canonical'; Offer = '0001-com-ubuntu-server-jammy'; Sku = '22_04-lts-gen2' },
        [string]$PatchMode = 'ImageDefault',
        [hashtable[]]$PendingPatches = @(),
        [bool]$RebootPending = $false,
        [int]$SshSessions = 0,
        [string]$GraphPowerState,
        [switch]$Deleted,
        [int]$InstallMinutes = 0,
        [ValidateSet('', 'stopped', 'deallocated', 'deleted')] [string]$AfterInstall = '',
        [AllowNull()] [string]$SessionCheckOutput,
        [int]$SessionCheckSeconds = 0,
        [int]$RestartSeconds = 0
    )

    $segments = $Id.Trim('/').Split('/')
    $rgIndex = [Array]::FindIndex($segments, [Predicate[string]] { param($s) $s -eq 'resourceGroups' })

    $vm = New-FakeMap
    $vm['Id'] = $Id
    $vm['Name'] = $segments[-1]
    $vm['ResourceGroup'] = if ($rgIndex -ge 0 -and $rgIndex + 1 -lt $segments.Length) { $segments[$rgIndex + 1] } else { $null }
    $vm['PowerState'] = $PowerState
    $vm['Tags'] = ConvertTo-FakeStored -Value $Tags
    $vm['ImageReference'] = ConvertTo-FakeStored -Value $ImageReference
    $vm['PatchMode'] = $PatchMode
    $patches = New-FakeMap
    foreach ($patch in $PendingPatches) {
        $patches[[string]$patch.Name] = ConvertTo-FakeStored -Value @{
            Name           = [string]$patch.Name
            Classification = [string]$patch.Classification
            RequiresReboot = [bool]$patch.RequiresReboot
        }
    }
    $vm['PendingPatches'] = $patches
    $vm['RebootPending'] = $RebootPending
    $vm['SshSessions'] = $SshSessions
    $vm['BootCount'] = 0
    $vm['GraphPowerState'] = if ($GraphPowerState) { $GraphPowerState } else { $null }
    $vm['Deleted'] = [bool]$Deleted
    $vm['InstallMinutes'] = $InstallMinutes
    $vm['AfterInstall'] = $AfterInstall
    $vm['SessionCheckOutput'] = if ($PSBoundParameters.ContainsKey('SessionCheckOutput')) { $SessionCheckOutput } else { $null }
    $vm['SessionCheckSeconds'] = $SessionCheckSeconds
    $vm['RestartSeconds'] = $RestartSeconds
    $vm['RunningAt'] = $null
    $State['Vms'][$Id] = $vm
    , $vm
}

function Add-FakeFault {
    <#
    .SYNOPSIS
        Injects a fault. Target is a -like pattern over the call target: the VM ID for VM
        methods, the URL for HttpGet, and '<table>/<pk>/<rk>' (or '<table>/<pk>' for TableQuery)
        for table methods. Count -1 means always. Skip lets that many matching calls through
        before the fault applies.
    .DESCRIPTION
        Modes: Throw (fails before applying), Timeout (throws System.TimeoutException before
        applying), ApplyThenThrow (applies, then throws, simulating a lost response) and Block
        (parks the caller on the named Gate until Open-FakeGate, then proceeds normally).
        Label limits the fault to adapters built with that -Label.
    #>
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)] $State,
        [Parameter(Mandatory)] [string]$Method,
        [string]$Target = '*',
        [Parameter(Mandatory)] [ValidateSet('Throw', 'Timeout', 'ApplyThenThrow', 'Block')] [string]$Mode,
        [int]$Count = -1,
        [ValidateRange(0, [int]::MaxValue)] [int]$Skip = 0,
        [string]$Message,
        [string]$Label,
        [string]$Gate,
        [ValidateRange(1, 600)] [int]$GateTimeoutSeconds = 60
    )

    if ($Mode -eq 'Block') {
        if (-not $Gate) { throw 'A Block fault needs -Gate.' }
        $gateMap = New-FakeMap -Comparer $script:Ordinal
        $gateMap['Reached'] = [System.Threading.ManualResetEventSlim]::new($false)
        $gateMap['Release'] = [System.Threading.ManualResetEventSlim]::new($false)
        $gateMap['TimeoutSeconds'] = $GateTimeoutSeconds
        $gateMap['Holder'] = $null
        $State['Gates'][$Gate] = $gateMap
    }

    $faults = $State['Faults']
    [System.Threading.Monitor]::Enter($faults)
    try {
        $key = 'f{0:d6}' -f $faults.Count
        $faults[$key] = ConvertTo-FakeStored -Value @{
            Method    = $Method
            Target    = $Target
            Mode      = $Mode
            Remaining = $Count
            Skip      = $Skip
            Message   = $Message
            Label     = $Label
            Gate      = $Gate
        }
    }
    finally {
        [System.Threading.Monitor]::Exit($faults)
    }
}

function Wait-FakeGate {
    <#
    .SYNOPSIS
        Waits until a runspace is parked on the gate and returns the label of the adapter that
        reached it. Throws after TimeoutSeconds, so a test fails rather than hangs.
    #>
    [CmdletBinding()]
    [OutputType([string])]
    param([Parameter(Mandatory)] $State, [Parameter(Mandatory)] [string]$Name, [int]$TimeoutSeconds = 60)
    $gate = $State['Gates'][$Name]
    if (-not $gate['Reached'].Wait([TimeSpan]::FromSeconds($TimeoutSeconds))) {
        throw "Fake gate '$Name' was not reached within $TimeoutSeconds seconds."
    }
    [string]$gate['Holder']
}

function Open-FakeGate {
    <#
    .SYNOPSIS
        Releases the runspace parked on the gate.
    #>
    [CmdletBinding()]
    param([Parameter(Mandatory)] $State, [Parameter(Mandatory)] [string]$Name)
    $State['Gates'][$Name]['Release'].Set()
}

function Set-FakeHttpRoute {
    <#
    .SYNOPSIS
        Sets the response for an exact URL. Unknown URLs return 404 with an empty body.
    #>
    [CmdletBinding(DefaultParameterSetName = 'Text')]
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Test fake; changes in-memory state only.')]
    param(
        [Parameter(Mandatory)] $State,
        [Parameter(Mandatory)] [string]$Url,
        [int]$Status = 200,
        [Parameter(ParameterSetName = 'Bytes')] [byte[]]$Bytes,
        [Parameter(ParameterSetName = 'Text')] [string]$Text = '',
        [hashtable]$Headers = @{}
    )

    $body = if ($PSCmdlet.ParameterSetName -eq 'Bytes') { $Bytes } else { [System.Text.UTF8Encoding]::new($false).GetBytes($Text) }
    if ($null -eq $body) { $body = [byte[]]::new(0) }
    $route = New-FakeMap
    $route['Status'] = $Status
    $route['Bytes'] = [byte[]]$body
    $route['Headers'] = ConvertTo-FakeStored -Value $Headers
    $State['HttpRoutes'][$Url] = $route
}

function New-GitRefsAdvertisement {
    <#
    .SYNOPSIS
        Builds a git smart-HTTP info/refs?service=git-upload-pack body (pkt-lines) as bytes.
    .PARAMETER AnnotatedTags
        Tag name to @(tagObjectSha, peeledCommitSha). Emits refs/tags/<name> and refs/tags/<name>^{}.
    #>
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Test fake; builds in-memory objects only.')]
    [CmdletBinding()]
    [OutputType([byte[]])]
    param(
        [string]$HeadSha,
        [hashtable]$Branches = @{},
        [hashtable]$LightweightTags = @{},
        [hashtable]$AnnotatedTags = @{}
    )

    $refs = [System.Collections.Generic.List[string[]]]::new()
    if ($HeadSha) { $refs.Add(@($HeadSha, 'HEAD')) }
    foreach ($name in @($Branches.Keys | Sort-Object)) { $refs.Add(@($Branches[$name], "refs/heads/$name")) }
    $tagNames = @(@($LightweightTags.Keys) + @($AnnotatedTags.Keys) | Sort-Object -Unique)
    foreach ($name in $tagNames) {
        if ($AnnotatedTags.ContainsKey($name)) {
            $refs.Add(@($AnnotatedTags[$name][0], "refs/tags/$name"))
            $refs.Add(@($AnnotatedTags[$name][1], "refs/tags/$name^{}"))
        }
        else {
            $refs.Add(@($LightweightTags[$name], "refs/tags/$name"))
        }
    }

    $encoding = [System.Text.UTF8Encoding]::new($false)
    $format = { param([string]$payload) '{0:x4}{1}' -f ($encoding.GetByteCount($payload) + 4), $payload }
    $capabilities = 'multi_ack thin-pack side-band side-band-64k ofs-delta shallow no-progress include-tag agent=git/fake'

    $builder = [System.Text.StringBuilder]::new()
    $null = $builder.Append((& $format "# service=git-upload-pack`n")).Append('0000')
    if ($refs.Count -eq 0) {
        $null = $builder.Append((& $format ("{0} capabilities^{{}}`0{1}`n" -f ('0' * 40), $capabilities)))
    }
    for ($i = 0; $i -lt $refs.Count; $i++) {
        $line = if ($i -eq 0) { "$($refs[$i][0]) $($refs[$i][1])`0$capabilities`n" } else { "$($refs[$i][0]) $($refs[$i][1])`n" }
        $null = $builder.Append((& $format $line))
    }
    $null = $builder.Append('0000')
    , $encoding.GetBytes($builder.ToString())
}

function New-FakeAdapter {
    <#
    .SYNOPSIS
        Builds a script-method adapter over a fake state. Call once per runspace.
    .PARAMETER Label
        Tags every call and mutation log entry, so a test can tell parallel jobs apart.
    #>
    [CmdletBinding()]
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Returns a new in-memory object only.')]
    param(
        [Parameter(Mandatory)] $State,
        [string]$Label
    )

    $adapter = [pscustomobject]@{
        PSTypeName = 'Tuxlet.FakeMaintenanceAdapter'
        State      = $State
        Label      = $Label
    }

    $methods = [ordered]@{
        Now                 = {
            [DateTimeOffset]$this.State['Now']
        }
        Sleep               = {
            param([int]$seconds)
            Write-FakeCall -State $this.State -Label $this.Label -Method 'Sleep' -Target ([string]$seconds)
            Add-FakeTime -State $this.State -By ([TimeSpan]::FromSeconds($seconds))
        }
        GetIdentity         = {
            Write-FakeCall -State $this.State -Label $this.Label -Method 'GetIdentity' -Target ''
            [string]$this.State['Identity']
        }
        GetSubscriptionTags = {
            $fault = Get-FakeFault -State $this.State -Label $this.Label -Method 'GetSubscriptionTags' -Target ''
            Write-FakeCall -State $this.State -Label $this.Label -Method 'GetSubscriptionTags' -Target '' -Fault $fault
            if ($fault) { throw (New-FakeFaultException -Fault $fault -Method 'GetSubscriptionTags') }
            ConvertFrom-FakeStored -Value $this.State['SubscriptionTags']
        }
        GetVms              = {
            $fault = Get-FakeFault -State $this.State -Label $this.Label -Method 'GetVms' -Target ''
            Write-FakeCall -State $this.State -Label $this.Label -Method 'GetVms' -Target '' -Fault $fault
            if ($fault) { throw (New-FakeFaultException -Fault $fault -Method 'GetVms') }
            foreach ($id in @($this.State['Vms'].Keys | Sort-Object)) {
                $vm = $this.State['Vms'][$id]
                @{
                    Id             = $vm['Id']
                    Name           = $vm['Name']
                    ResourceGroup  = $vm['ResourceGroup']
                    PowerState     = if ($vm['GraphPowerState']) { $vm['GraphPowerState'] } else { $vm['PowerState'] }
                    Tags           = ConvertFrom-FakeStored -Value $vm['Tags']
                    ImageReference = ConvertFrom-FakeStored -Value $vm['ImageReference']
                    PatchMode      = $vm['PatchMode']
                }
            }
        }
        HttpGet             = {
            param([string]$url)
            $fault = Get-FakeFault -State $this.State -Label $this.Label -Method 'HttpGet' -Target $url
            Write-FakeCall -State $this.State -Label $this.Label -Method 'HttpGet' -Target $url -Fault $fault
            if ($fault) { throw (New-FakeFaultException -Fault $fault -Method 'HttpGet') }
            $route = $null
            if (-not $this.State['HttpRoutes'].TryGetValue($url, [ref]$route)) {
                return @{ Status = 404; Bytes = [byte[]]::new(0); Headers = @{} }
            }
            @{
                Status  = [int]$route['Status']
                Bytes   = [byte[]]$route['Bytes'].Clone()
                Headers = ConvertFrom-FakeStored -Value $route['Headers']
            }
        }
        InstallPatches      = {
            param($vm, $classes, $excludeMasks, $maxMinutes)
            $null = $maxMinutes
            $id = Resolve-FakeVmId -Vm $vm
            $fault = Get-FakeFault -State $this.State -Label $this.Label -Method 'InstallPatches' -Target $id
            Write-FakeCall -State $this.State -Label $this.Label -Method 'InstallPatches' -Target $id -Fault $fault
            Write-FakeMutation -State $this.State -Label $this.Label -Method 'InstallPatches' -VmId $id -Fault $fault
            if ($fault -and $fault.Mode -ne 'ApplyThenThrow') { throw (New-FakeFaultException -Fault $fault -Method 'InstallPatches') }
            $entry = Get-FakeVmEntry -State $this.State -VmId $id
            [System.Threading.Monitor]::Enter($entry)
            try {
                if ($entry['PowerState'] -ne 'running') {
                    throw [System.InvalidOperationException]::new("VM '$id' is not running.")
                }
                $pending = $entry['PendingPatches']
                $applied = 0
                foreach ($name in @($pending.Keys)) {
                    $patch = $pending[$name]
                    if ($patch['Classification'] -notin @($classes)) { continue }
                    $excluded = $false
                    foreach ($mask in @($excludeMasks)) {
                        if ($mask -and $patch['Name'] -like $mask) { $excluded = $true; break }
                    }
                    if ($excluded) { continue }
                    $null = $pending.TryRemove($name, [ref]$null)
                    $applied++
                    if ($patch['RequiresReboot']) { $entry['RebootPending'] = $true }
                }
                switch ([string]$entry['AfterInstall']) {
                    'deleted' { $entry['Deleted'] = $true }
                    { $_ -in 'stopped', 'deallocated' } { $entry['PowerState'] = $_ }
                }
            }
            finally {
                [System.Threading.Monitor]::Exit($entry)
            }
            if ([int]$entry['InstallMinutes'] -gt 0 -and $applied -gt 0) {
                Add-FakeTime -State $this.State -By ([TimeSpan]::FromMinutes([int]$entry['InstallMinutes']))
            }
            if ($fault) { throw (New-FakeFaultException -Fault $fault -Method 'InstallPatches') }
            @{ Status = 'Succeeded' }
        }
        AssessPatches       = {
            param($vm)
            $id = Resolve-FakeVmId -Vm $vm
            $fault = Get-FakeFault -State $this.State -Label $this.Label -Method 'AssessPatches' -Target $id
            Write-FakeCall -State $this.State -Label $this.Label -Method 'AssessPatches' -Target $id -Fault $fault
            if ($fault -and $fault.Mode -ne 'ApplyThenThrow') { throw (New-FakeFaultException -Fault $fault -Method 'AssessPatches') }
            $entry = Get-FakeVmEntry -State $this.State -VmId $id
            [System.Threading.Monitor]::Enter($entry)
            try {
                $result = if ($entry['PowerState'] -ne 'running') {
                    @{ Status = 'Failed'; AvailablePatches = @(); RebootPending = $false }
                }
                else {
                    $pending = $entry['PendingPatches']
                    @{
                        Status           = 'Succeeded'
                        AvailablePatches = @(foreach ($name in @($pending.Keys | Sort-Object)) {
                                @{ Name = $pending[$name]['Name']; Classification = $pending[$name]['Classification'] }
                            })
                        RebootPending    = [bool]$entry['RebootPending']
                    }
                }
            }
            finally {
                [System.Threading.Monitor]::Exit($entry)
            }
            if ($fault) { throw (New-FakeFaultException -Fault $fault -Method 'AssessPatches') }
            $result
        }
        RunSessionCheck     = {
            param($vm, [string]$scriptText)
            $null = $scriptText
            $id = Resolve-FakeVmId -Vm $vm
            $fault = Get-FakeFault -State $this.State -Label $this.Label -Method 'RunSessionCheck' -Target $id
            Write-FakeCall -State $this.State -Label $this.Label -Method 'RunSessionCheck' -Target $id -Fault $fault
            Write-FakeMutation -State $this.State -Label $this.Label -Method 'RunSessionCheck' -VmId $id -Fault $fault
            if ($fault -and $fault.Mode -ne 'ApplyThenThrow') { throw (New-FakeFaultException -Fault $fault -Method 'RunSessionCheck') }
            $entry = Get-FakeVmEntry -State $this.State -VmId $id
            if ($entry['PowerState'] -ne 'running') {
                throw [System.InvalidOperationException]::new("VM '$id' is not running.")
            }
            $output = if ($null -ne $entry['SessionCheckOutput']) {
                [string]$entry['SessionCheckOutput']
            }
            else {
                '{{"sshSessions":{0}}}' -f [int]$entry['SshSessions']
            }
            if ([int]$entry['SessionCheckSeconds'] -gt 0) {
                Add-FakeTime -State $this.State -By ([TimeSpan]::FromSeconds([int]$entry['SessionCheckSeconds']))
            }
            if ($fault) { throw (New-FakeFaultException -Fault $fault -Method 'RunSessionCheck') }
            $output
        }
        RestartVm           = {
            param($vm)
            $id = Resolve-FakeVmId -Vm $vm
            $fault = Get-FakeFault -State $this.State -Label $this.Label -Method 'RestartVm' -Target $id
            Write-FakeCall -State $this.State -Label $this.Label -Method 'RestartVm' -Target $id -Fault $fault
            Write-FakeMutation -State $this.State -Label $this.Label -Method 'RestartVm' -VmId $id -Fault $fault
            if ($fault -and $fault.Mode -ne 'ApplyThenThrow') { throw (New-FakeFaultException -Fault $fault -Method 'RestartVm') }
            $entry = Get-FakeVmEntry -State $this.State -VmId $id
            [System.Threading.Monitor]::Enter($entry)
            try {
                $entry['BootCount'] = [int]$entry['BootCount'] + 1
                $entry['RebootPending'] = $false
                $seconds = [int]$entry['RestartSeconds']
                if ($seconds -ne 0) {
                    $entry['PowerState'] = 'starting'
                    $entry['RunningAt'] = if ($seconds -lt 0) { [DateTimeOffset]::MaxValue } else { ([DateTimeOffset]$this.State['Now']).AddSeconds($seconds) }
                }
            }
            finally {
                [System.Threading.Monitor]::Exit($entry)
            }
            if ($fault) { throw (New-FakeFaultException -Fault $fault -Method 'RestartVm') }
        }
        GetPowerState       = {
            param($vm)
            $id = Resolve-FakeVmId -Vm $vm
            $fault = Get-FakeFault -State $this.State -Label $this.Label -Method 'GetPowerState' -Target $id
            Write-FakeCall -State $this.State -Label $this.Label -Method 'GetPowerState' -Target $id -Fault $fault
            if ($fault) { throw (New-FakeFaultException -Fault $fault -Method 'GetPowerState') }
            [string](Get-FakeVmEntry -State $this.State -VmId $id)['PowerState']
        }
        TableGet            = {
            param([string]$table, [string]$pk, [string]$rk)
            $target = "$table/$pk/$rk"
            $fault = Get-FakeFault -State $this.State -Label $this.Label -Method 'TableGet' -Target $target
            Write-FakeCall -State $this.State -Label $this.Label -Method 'TableGet' -Target $target -Fault $fault
            if ($fault) { throw (New-FakeFaultException -Fault $fault -Method 'TableGet') }
            $stored = $null
            if ((Get-FakeTable -State $this.State -Table $table).TryGetValue((Get-FakeTableKey -PartitionKey $pk -RowKey $rk), [ref]$stored)) {
                return ConvertFrom-FakeStored -Value $stored
            }
            $null
        }
        TableInsert         = {
            param([string]$table, $entity)
            Assert-FakeEntity -Entity $entity
            $pk = [string]$entity['PartitionKey']; $rk = [string]$entity['RowKey']
            $target = "$table/$pk/$rk"
            $fault = Get-FakeFault -State $this.State -Label $this.Label -Method 'TableInsert' -Target $target
            Write-FakeCall -State $this.State -Label $this.Label -Method 'TableInsert' -Target $target -Fault $fault
            Write-FakeMutation -State $this.State -Label $this.Label -Method 'TableInsert' -Fault $fault -Table $table -PartitionKey $pk -RowKey $rk
            if ($fault -and $fault.Mode -ne 'ApplyThenThrow') { throw (New-FakeFaultException -Fault $fault -Method 'TableInsert') }
            $added = (Get-FakeTable -State $this.State -Table $table).TryAdd((Get-FakeTableKey -PartitionKey $pk -RowKey $rk), (New-FakeStoredEntity -Entity $entity))
            if ($fault) { throw (New-FakeFaultException -Fault $fault -Method 'TableInsert') }
            if ($added) { 'Created' } else { 'Conflict' }
        }
        TableReplace        = {
            param([string]$table, $entity, [string]$etag)
            Assert-FakeEntity -Entity $entity
            $pk = [string]$entity['PartitionKey']; $rk = [string]$entity['RowKey']
            $target = "$table/$pk/$rk"
            $fault = Get-FakeFault -State $this.State -Label $this.Label -Method 'TableReplace' -Target $target
            Write-FakeCall -State $this.State -Label $this.Label -Method 'TableReplace' -Target $target -Fault $fault
            Write-FakeMutation -State $this.State -Label $this.Label -Method 'TableReplace' -Fault $fault -Table $table -PartitionKey $pk -RowKey $rk
            if ($fault -and $fault.Mode -ne 'ApplyThenThrow') { throw (New-FakeFaultException -Fault $fault -Method 'TableReplace') }
            $map = Get-FakeTable -State $this.State -Table $table
            $key = Get-FakeTableKey -PartitionKey $pk -RowKey $rk
            $current = $null
            $result = 'PreconditionFailed'
            if ($map.TryGetValue($key, [ref]$current) -and ($etag -eq '*' -or $current['ETag'] -ceq $etag)) {
                if ($map.TryUpdate($key, (New-FakeStoredEntity -Entity $entity), $current)) {
                    $result = 'Replaced'
                }
            }
            if ($fault) { throw (New-FakeFaultException -Fault $fault -Method 'TableReplace') }
            $result
        }
        TableUpsert         = {
            param([string]$table, $entity)
            Assert-FakeEntity -Entity $entity
            $pk = [string]$entity['PartitionKey']; $rk = [string]$entity['RowKey']
            $target = "$table/$pk/$rk"
            $fault = Get-FakeFault -State $this.State -Label $this.Label -Method 'TableUpsert' -Target $target
            Write-FakeCall -State $this.State -Label $this.Label -Method 'TableUpsert' -Target $target -Fault $fault
            Write-FakeMutation -State $this.State -Label $this.Label -Method 'TableUpsert' -Fault $fault -Table $table -PartitionKey $pk -RowKey $rk
            if ($fault -and $fault.Mode -ne 'ApplyThenThrow') { throw (New-FakeFaultException -Fault $fault -Method 'TableUpsert') }
            (Get-FakeTable -State $this.State -Table $table)[(Get-FakeTableKey -PartitionKey $pk -RowKey $rk)] = New-FakeStoredEntity -Entity $entity
            if ($fault) { throw (New-FakeFaultException -Fault $fault -Method 'TableUpsert') }
            'Upserted'
        }
        TableQuery          = {
            param([string]$table, [string]$pk)
            $target = "$table/$pk"
            $fault = Get-FakeFault -State $this.State -Label $this.Label -Method 'TableQuery' -Target $target
            Write-FakeCall -State $this.State -Label $this.Label -Method 'TableQuery' -Target $target -Fault $fault
            if ($fault) { throw (New-FakeFaultException -Fault $fault -Method 'TableQuery') }
            $rows = foreach ($stored in @((Get-FakeTable -State $this.State -Table $table).Values)) {
                if ($stored['PartitionKey'] -ceq $pk) { ConvertFrom-FakeStored -Value $stored }
            }
            @($rows) | Sort-Object -Property { $_['RowKey'] } -CaseSensitive
        }
    }

    foreach ($name in $methods.Keys) {
        $adapter | Add-Member -MemberType ScriptMethod -Name $name -Value $methods[$name]
    }
    $adapter
}

Export-ModuleMember -Function New-FakeState, New-FakeAdapter, Add-FakeVm, Add-FakeFault, Wait-FakeGate, Open-FakeGate, Set-FakeHttpRoute, New-GitRefsAdvertisement
