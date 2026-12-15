function Import-AzureAdapterModule {
    <#
    .SYNOPSIS
        Loads the Az modules the real adapter calls. Separate so tests can mock it.
    #>
    [CmdletBinding()]
    param()

    Import-Module -Name Az.Accounts -MinimumVersion 5.5.3 -ErrorAction Stop -Verbose:$false
    Import-Module -Name Az.Compute, Az.ResourceGraph, Az.Resources -ErrorAction Stop -Verbose:$false
}

function Get-AzurePlainToken {
    <#
    .SYNOPSIS
        Returns a bearer token for a resource as plain text, for a request header only.
    #>
    [CmdletBinding()]
    [OutputType([string])]
    param(
        [Parameter(Mandatory)]
        [string]$ResourceUrl
    )

    $token = (Get-AzAccessToken -ResourceUrl $ResourceUrl -AsSecureString -ErrorAction Stop).Token
    if ($token -is [securestring]) {
        return [System.Net.NetworkCredential]::new('', $token).Password
    }
    [string]$token
}

function Invoke-AzureTableRequest {
    <#
    .SYNOPSIS
        Sends one Azure Table storage REST request with the operator's bearer token.
    .DESCRIPTION
        Uses Invoke-WebRequest -SkipHttpErrorCheck so the caller maps status codes (409, 412,
        404) itself and can read the ETag and continuation headers. Transport failures are
        rethrown without the request headers, so the token never reaches an error record.
    .OUTPUTS
        @{ Status = [int]; Headers; Content = [string] }
    #>
    [CmdletBinding()]
    [OutputType([hashtable])]
    param(
        [Parameter(Mandatory)]
        [ValidateSet('Get', 'Post', 'Put')]
        [string]$Method,

        [Parameter(Mandatory)]
        [string]$Uri,

        [System.Collections.IDictionary]$Entity,

        [string]$IfMatch
    )

    $headers = @{
        'Authorization' = "Bearer $(Get-AzurePlainToken -ResourceUrl 'https://storage.azure.com/')"
        'x-ms-version'  = '2020-12-06'
        'x-ms-date'     = [DateTimeOffset]::UtcNow.ToString('r', [System.Globalization.CultureInfo]::InvariantCulture)
        'Accept'        = 'application/json;odata=nometadata'
    }
    if ($IfMatch) {
        $headers['If-Match'] = $IfMatch
    }
    if ($Method -eq 'Post') {
        $headers['Prefer'] = 'return-no-content'
    }

    $request = @{
        Method             = $Method
        Uri                = $Uri
        Headers            = $headers
        SkipHttpErrorCheck = $true
        ErrorAction        = 'Stop'
        Verbose            = $false
    }
    if ($null -ne $Entity) {
        $request['Body'] = [System.Text.Encoding]::UTF8.GetBytes((ConvertTo-AzureTableEntity -Entity $Entity | ConvertTo-Json -Depth 5 -Compress))
        $request['ContentType'] = 'application/json'
    }

    try {
        $response = Invoke-WebRequest @request
    }
    catch {
        throw "Table request $Method $($Uri -replace '\?.*$', '') failed: $($_.Exception.Message)"
    }

    @{
        Status  = [int]$response.StatusCode
        Headers = $response.Headers
        Content = [string]$response.Content
    }
}

function Get-AzureTableHeader {
    [CmdletBinding()]
    [OutputType([string])]
    param(
        [AllowNull()]
        [object]$Headers,

        [Parameter(Mandatory)]
        [string]$Name
    )

    if ($null -eq $Headers -or -not $Headers.ContainsKey($Name)) {
        return $null
    }
    [string](@($Headers[$Name])[0])
}

function Get-AzureTableEntityUri {
    [CmdletBinding()]
    [OutputType([string])]
    param(
        [Parameter(Mandatory)] [string]$Endpoint,
        [Parameter(Mandatory)] [string]$Table,
        [Parameter(Mandatory)] [AllowEmptyString()] [string]$PartitionKey,
        [Parameter(Mandatory)] [AllowEmptyString()] [string]$RowKey
    )

    $pk = [uri]::EscapeDataString($PartitionKey.Replace("'", "''"))
    $rk = [uri]::EscapeDataString($RowKey.Replace("'", "''"))
    "$Endpoint/$Table(PartitionKey='$pk',RowKey='$rk')"
}

function New-AzureTableError {
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Formats an error message only.')]
    [CmdletBinding()]
    [OutputType([string])]
    param(
        [Parameter(Mandatory)] [string]$Operation,
        [Parameter(Mandatory)] [string]$Table,
        [Parameter(Mandatory)] [hashtable]$Response
    )

    $detail = [string]$Response['Content']
    if ($detail.Length -gt 300) { $detail = $detail.Substring(0, 300) }
    "Table $Operation on '$Table' returned HTTP $($Response['Status']). $detail".Trim()
}

# Adapter factories the module exports so a runbook's -AdapterFactory can name them (tasks.md T028).
# The list lives here so Az-facing names stay inside Private/Adapters.
$script:AdapterFactoryCommands = @('New-AzureAdapter')

function New-AzureAdapter {
    <#
    .SYNOPSIS
        Creates the production maintenance adapter backed by Azure (research R2, R3, R6, R7).
    .DESCRIPTION
        Exported so the runbook's -AdapterFactory can name it (tasks.md T028). Connects with the
        operator managed identity and selects the configured subscription, even if a previous
        job left an Az context in the sandbox. Tokens are fetched per
        request and never stored on the adapter or written to any stream.
    .PARAMETER SubscriptionId
        The subscription this deployment maintains.
    .PARAMETER TableEndpoint
        The storage account's Table endpoint, for example https://<account>.table.core.windows.net.
    .PARAMETER OperatorClientId
        The client ID of the operator user-assigned managed identity.
    #>
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'Builds an unattended operator adapter using its configured managed identity.')]
    [CmdletBinding()]
    [OutputType([pscustomobject])]
    param(
        [Parameter(Mandatory)]
        [ValidatePattern('^[0-9a-fA-F-]{36}$')]
        [string]$SubscriptionId,

        [Parameter(Mandatory)]
        [ValidatePattern('^https://')]
        [string]$TableEndpoint,

        [Parameter(Mandatory)]
        [string]$OperatorClientId
    )

    Import-AzureAdapterModule
    $null = Disable-AzContextAutosave -Scope Process -ErrorAction Stop
    $null = Connect-AzAccount -Identity -AccountId $OperatorClientId -Subscription $SubscriptionId -Scope Process -ErrorAction Stop

    $adapter = [pscustomobject]@{
        PSTypeName     = 'Tuxlet.Maintenance.AzureAdapter'
        SubscriptionId = $SubscriptionId.ToLowerInvariant()
        TableEndpoint  = $TableEndpoint.TrimEnd('/')
    }

    $methods = [ordered]@{
        Now                 = { [DateTimeOffset]::UtcNow }

        GetIdentity         = {
            Get-JwtObjectId -Token (Get-AzurePlainToken -ResourceUrl 'https://management.azure.com/')
        }

        GetSubscriptionTags = {
            $tags = @{}
            $resource = Get-AzTag -ResourceId "/subscriptions/$($this.SubscriptionId)" -ErrorAction Stop
            $values = $resource.Properties.TagsProperty
            if ($null -ne $values) {
                foreach ($key in $values.Keys) { $tags[[string]$key] = [string]$values[$key] }
            }
            $tags
        }

        GetVms              = {
            $query = "Resources | where type =~ 'microsoft.compute/virtualmachines' | project id, name, resourceGroup, tags, " +
            'imageReference = properties.storageProfile.imageReference, ' +
            'patchMode = properties.osProfile.linuxConfiguration.patchSettings.patchMode, ' +
            'powerState = properties.extended.instanceView.powerState.code | order by id asc'
            $vms = [System.Collections.Generic.List[hashtable]]::new()
            $skipToken = $null
            do {
                $page = @{ Query = $query; Subscription = @($this.SubscriptionId); First = 1000; ErrorAction = 'Stop' }
                if ($skipToken) { $page['SkipToken'] = $skipToken }
                $response = Search-AzGraph @page
                foreach ($row in @($response.Data | Where-Object { $null -ne $_ })) {
                    $vms.Add((ConvertFrom-AzureVmRow -Row $row))
                }
                $skipToken = $response.SkipToken
            } while ($skipToken)
            , $vms.ToArray()
        }

        HttpGet             = {
            param([string]$Url)
            $response = Invoke-WebRequest -Uri $Url -Method Get -SkipHttpErrorCheck -TimeoutSec 60 -ErrorAction Stop -Verbose:$false
            $headers = [System.Collections.Generic.Dictionary[string, string[]]]::new([StringComparer]::OrdinalIgnoreCase)
            foreach ($key in $response.Headers.Keys) { $headers[[string]$key] = [string[]]@($response.Headers[$key]) }
            @{
                Status  = [int]$response.StatusCode
                Bytes   = [byte[]]$response.RawContentStream.ToArray()
                Headers = $headers
            }
        }

        InstallPatches      = {
            param($Vm, [string[]]$Classes, [string[]]$ExcludeMasks, [int]$MaxMinutes)
            $resourceId = if ($Vm -is [string]) { $Vm } else { [string]$Vm['Id'] }
            $result = Invoke-AzVMInstallPatch -ResourceId $resourceId -Linux -RebootSetting 'NeverReboot' `
                -ClassificationToIncludeForLinux $Classes -PackageNameMaskToExclude $ExcludeMasks `
                -MaximumDuration "PT$($MaxMinutes)M" -ErrorAction Stop
            if ($result.MaintenanceWindowExceeded) {
                throw [System.TimeoutException]::new("Patch installation exceeded $MaxMinutes minutes.")
            }
            @{ Status = if ([string]$result.Status -eq 'Succeeded') { 'Succeeded' } else { 'Failed' } }
        }

        AssessPatches       = {
            param($Vm)
            $resourceId = if ($Vm -is [string]) { $Vm } else { [string]$Vm['Id'] }
            ConvertFrom-AzurePatchAssessment -Result (Invoke-AzVMPatchAssessment -ResourceId $resourceId -ErrorAction Stop)
        }

        RunSessionCheck     = {
            param($Vm, [string]$ScriptText)
            $resourceId = if ($Vm -is [string]) { $Vm } else { [string]$Vm['Id'] }
            $job = Invoke-AzVMRunCommand -ResourceId $resourceId -CommandId 'RunShellScript' -ScriptString $ScriptText -AsJob -ErrorAction Stop
            try {
                if ($null -eq (Wait-Job -Job $job -Timeout 60)) {
                    Stop-Job -Job $job
                    throw [System.TimeoutException]::new('Session check exceeded 60 seconds.')
                }
                $result = Receive-Job -Job $job -ErrorAction Stop
            }
            finally {
                Remove-Job -Job $job -Force
            }
            # Only standard output is returned; standard error is never read or recorded.
            @($result.Value | Where-Object { [string]$_.Code -like 'ComponentStatus/StdOut/*' } | ForEach-Object { [string]$_.Message }) -join "`n"
        }

        RestartVm           = {
            param($Vm)
            $resourceId = if ($Vm -is [string]) { $Vm } else { [string]$Vm['Id'] }
            $null = Restart-AzVM -Id $resourceId -ErrorAction Stop
        }

        GetPowerState       = {
            param($Vm)
            $resourceId = if ($Vm -is [string]) { $Vm } else { [string]$Vm['Id'] }
            try {
                $view = Get-AzVM -ResourceId $resourceId -Status -ErrorAction Stop
            }
            catch {
                if ([string]$_.Exception.Message -match 'NotFound|was not found|could not be found') {
                    throw [System.Management.Automation.ItemNotFoundException]::new("VM '$resourceId' no longer exists.")
                }
                throw
            }
            $code = @($view.Statuses | Where-Object { [string]$_.Code -like 'PowerState/*' } | ForEach-Object { [string]$_.Code })
            if ($code.Count -eq 0) { return 'unknown' }
            $code[0].Substring('PowerState/'.Length)
        }

        Sleep               = {
            param([int]$Seconds)
            Start-Sleep -Seconds $Seconds
        }

        TableGet            = {
            param([string]$Table, [string]$PartitionKey, [string]$RowKey)
            $response = Invoke-AzureTableRequest -Method Get -Uri (Get-AzureTableEntityUri -Endpoint $this.TableEndpoint -Table $Table -PartitionKey $PartitionKey -RowKey $RowKey)
            switch ($response['Status']) {
                200 { return ConvertFrom-AzureTableEntity -Json $response['Content'] -ETag (Get-AzureTableHeader -Headers $response['Headers'] -Name 'ETag') }
                404 { return $null }
                default { throw (New-AzureTableError -Operation 'get' -Table $Table -Response $response) }
            }
        }

        TableInsert         = {
            param([string]$Table, [System.Collections.IDictionary]$Entity)
            $response = Invoke-AzureTableRequest -Method Post -Uri "$($this.TableEndpoint)/$Table" -Entity $Entity
            switch ($response['Status']) {
                { $_ -in 201, 204 } { return 'Created' }
                409 { return 'Conflict' }
                default { throw (New-AzureTableError -Operation 'insert' -Table $Table -Response $response) }
            }
        }

        TableReplace        = {
            param([string]$Table, [System.Collections.IDictionary]$Entity, [string]$ETag)
            if (-not $ETag) { throw 'TableReplace requires an ETag.' }
            $uri = Get-AzureTableEntityUri -Endpoint $this.TableEndpoint -Table $Table -PartitionKey ([string]$Entity['PartitionKey']) -RowKey ([string]$Entity['RowKey'])
            $response = Invoke-AzureTableRequest -Method Put -Uri $uri -Entity $Entity -IfMatch $ETag
            switch ($response['Status']) {
                204 { return 'Replaced' }
                { $_ -in 404, 412 } { return 'PreconditionFailed' }
                default { throw (New-AzureTableError -Operation 'replace' -Table $Table -Response $response) }
            }
        }

        TableUpsert         = {
            param([string]$Table, [System.Collections.IDictionary]$Entity)
            $uri = Get-AzureTableEntityUri -Endpoint $this.TableEndpoint -Table $Table -PartitionKey ([string]$Entity['PartitionKey']) -RowKey ([string]$Entity['RowKey'])
            $response = Invoke-AzureTableRequest -Method Put -Uri $uri -Entity $Entity
            if ($response['Status'] -ne 204) { throw (New-AzureTableError -Operation 'upsert' -Table $Table -Response $response) }
            'Upserted'
        }

        TableQuery          = {
            param([string]$Table, [string]$PartitionKey)
            $filter = [uri]::EscapeDataString("PartitionKey eq '$($PartitionKey.Replace("'", "''"))'")
            $rows = [System.Collections.Generic.List[hashtable]]::new()
            $continuation = ''
            do {
                $response = Invoke-AzureTableRequest -Method Get -Uri "$($this.TableEndpoint)/$Table()?`$filter=$filter$continuation"
                if ($response['Status'] -ne 200) { throw (New-AzureTableError -Operation 'query' -Table $Table -Response $response) }
                $page = ConvertFrom-AzureTableJson -Json $response['Content']
                foreach ($entity in @($page['value'])) {
                    if ($null -ne $entity) { $rows.Add((ConvertFrom-AzureTableEntity -Entity $entity)) }
                }
                $nextPartition = Get-AzureTableHeader -Headers $response['Headers'] -Name 'x-ms-continuation-NextPartitionKey'
                $nextRow = Get-AzureTableHeader -Headers $response['Headers'] -Name 'x-ms-continuation-NextRowKey'
                $continuation = if ($nextPartition) {
                    "&NextPartitionKey=$([uri]::EscapeDataString($nextPartition))" + $(if ($nextRow) { "&NextRowKey=$([uri]::EscapeDataString($nextRow))" })
                }
                else { '' }
            } while ($continuation)
            # The service returns a partition in RowKey order.
            , $rows.ToArray()
        }
    }

    foreach ($name in $methods.Keys) {
        $adapter | Add-Member -MemberType ScriptMethod -Name $name -Value $methods[$name]
    }
    $adapter
}
