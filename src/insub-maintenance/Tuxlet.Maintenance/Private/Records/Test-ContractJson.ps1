function Test-ContractJson {
    <#
    .SYNOPSIS
        Validates JSON text against a contract schema in $script:SchemaRoot.
    .OUTPUTS
        @{ Valid = [bool]; Errors = [string[]] }
    #>
    [CmdletBinding()]
    [OutputType([hashtable])]
    param(
        [Parameter(Mandatory)]
        [ValidateSet('maintenance-plan', 'digest-index', 'run-record', 'vm-result', 'health')]
        [string]$Name,

        [Parameter(Mandatory)]
        [AllowEmptyString()]
        [string]$Json
    )

    $schemaFile = Join-Path $script:SchemaRoot "$Name.schema.json"
    $validationErrors = @()
    $valid = $false
    if (-not [string]::IsNullOrWhiteSpace($Json)) {
        try {
            $valid = Test-Json -Json $Json -SchemaFile $schemaFile -ErrorVariable validationErrors -ErrorAction SilentlyContinue
        }
        catch {
            $valid = $false
            $validationErrors = @("$_")
        }
    }
    else {
        $validationErrors = @('Empty JSON document.')
    }

    @{
        Valid  = [bool]$valid
        Errors = [string[]]@($validationErrors | ForEach-Object { "$_" })
    }
}
