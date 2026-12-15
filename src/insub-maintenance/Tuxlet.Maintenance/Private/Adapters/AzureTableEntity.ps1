function ConvertTo-AzureTableEntity {
    <#
    .SYNOPSIS
        Flattens an entity hashtable into properties Azure Table storage can hold.
    .DESCRIPTION
        Table properties must be scalar. Nested dictionaries and arrays are stored as compact JSON
        under '<name>__json'. Null values cannot be stored, so their names go in '__nulls' (a JSON
        array) and are restored as null on read. ETag, Timestamp and odata.* are dropped.
        Date values are written as record time strings so they read back as strings.
    #>
    [CmdletBinding()]
    [OutputType([System.Collections.Specialized.OrderedDictionary])]
    param(
        [Parameter(Mandatory)]
        [System.Collections.IDictionary]$Entity
    )

    $flat = [ordered]@{}
    $nulls = [System.Collections.Generic.List[string]]::new()
    foreach ($key in @($Entity.Keys | Sort-Object)) {
        $name = [string]$key
        if ($name -in 'ETag', 'Timestamp' -or $name.StartsWith('odata.')) { continue }
        $value = $Entity[$key]
        if ($null -eq $value) {
            $nulls.Add($name)
        }
        elseif ($value -is [DateTimeOffset] -or $value -is [DateTime]) {
            $flat[$name] = ConvertTo-RecordTime -Value ([DateTimeOffset]$value)
        }
        elseif ($value -is [System.Collections.IDictionary] -or ($value -is [System.Collections.IEnumerable] -and $value -isnot [string])) {
            $flat["${name}__json"] = ConvertTo-Json -InputObject $value -Depth 20 -Compress
        }
        else {
            $flat[$name] = $value
        }
    }
    if ($nulls.Count -gt 0) {
        $flat['__nulls'] = ConvertTo-Json -InputObject $nulls.ToArray() -Compress
    }
    $flat
}

function ConvertFrom-AzureTableEntity {
    <#
    .SYNOPSIS
        Restores an entity written by ConvertTo-AzureTableEntity from its JSON form.
    .DESCRIPTION
        Parses with System.Text.Json so ISO 8601 strings stay strings (ConvertFrom-Json would turn
        them into DateTime values). Accepts the JSON text of one entity, or an already parsed
        dictionary from ConvertFrom-AzureTableJson.
    #>
    [CmdletBinding()]
    [OutputType([hashtable])]
    param(
        [Parameter(Mandatory, ParameterSetName = 'Json')]
        [string]$Json,

        [Parameter(Mandatory, ParameterSetName = 'Dictionary')]
        [System.Collections.IDictionary]$Entity,

        [AllowNull()]
        [AllowEmptyString()]
        [string]$ETag
    )

    if ($PSCmdlet.ParameterSetName -eq 'Json') {
        $Entity = ConvertFrom-AzureTableJson -Json $Json
    }

    $record = @{}
    foreach ($key in $Entity.Keys) {
        $name = [string]$key
        if ($name -eq '__nulls') {
            foreach ($nullName in (ConvertFrom-AzureTableJson -Json ([string]$Entity[$key]))) {
                $record[[string]$nullName] = $null
            }
        }
        elseif ($name.EndsWith('__json')) {
            $record[$name.Substring(0, $name.Length - 6)] = ConvertFrom-AzureTableJson -Json ([string]$Entity[$key])
        }
        elseif ($name -eq 'odata.etag') {
            if (-not $ETag) { $ETag = [string]$Entity[$key] }
        }
        elseif (-not $name.StartsWith('odata.') -and -not $name.Contains('@odata.')) {
            $record[$name] = $Entity[$key]
        }
    }
    if ($ETag) {
        $record['ETag'] = $ETag
    }
    $record
}

function ConvertFrom-AzureTableJson {
    <#
    .SYNOPSIS
        Parses JSON into hashtables, object arrays and scalars, leaving every string as a string.
    #>
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [string]$Json
    )

    $document = [System.Text.Json.JsonDocument]::Parse($Json)
    try {
        $value = ConvertFrom-JsonElement -Element $document.RootElement
        if ($value -is [array]) { , $value } else { $value }
    }
    finally {
        $document.Dispose()
    }
}

function ConvertFrom-JsonElement {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [System.Text.Json.JsonElement]$Element
    )

    switch ($Element.ValueKind) {
        'Object' {
            $result = @{}
            foreach ($property in $Element.EnumerateObject()) {
                $result[$property.Name] = ConvertFrom-JsonElement -Element $property.Value
            }
            return $result
        }
        'Array' {
            $items = [System.Collections.Generic.List[object]]::new()
            foreach ($item in $Element.EnumerateArray()) {
                $items.Add((ConvertFrom-JsonElement -Element $item))
            }
            return , $items.ToArray()
        }
        'String' { return $Element.GetString() }
        'Number' {
            $int = 0
            if ($Element.TryGetInt32([ref]$int)) { return $int }
            $long = [long]0
            if ($Element.TryGetInt64([ref]$long)) { return $long }
            return $Element.GetDouble()
        }
        'True' { return $true }
        'False' { return $false }
        default { return $null }
    }
}
