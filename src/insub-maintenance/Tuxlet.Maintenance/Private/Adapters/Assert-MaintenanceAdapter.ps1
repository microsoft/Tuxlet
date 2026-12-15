function Assert-MaintenanceAdapter {
    <#
    .SYNOPSIS
        Throws unless the object implements the maintenance adapter contract.
    .DESCRIPTION
        The adapter is the only code that calls Azure, GitHub or the clock. Every other function
        takes it as -Adapter and reads time through $Adapter.Now(). The adapter is a
        PSCustomObject whose members are script methods with these signatures and return shapes:

        Now()                       [DateTimeOffset] in UTC.
        Sleep(seconds)              Waits; the fake advances its clock instead. Used to poll the
                                    power state after a restart.
        GetIdentity()               [string] principal (object) ID of the acting identity.
        GetSubscriptionTags()       [hashtable] tag name to value (case-insensitive keys).
        GetVms()                    VM hashtables: @{ Id; Name; ResourceGroup; PowerState
                                    ('running'|'stopped'|'deallocated'|...); Tags = @{}; ImageReference =
                                    @{ Publisher; Offer; Sku }; PatchMode }. Wrap the call in @().
        HttpGet(url)                @{ Status = [int]; Bytes = [byte[]]; Headers = case-insensitive
                                    dictionary, values may be string or string[] }. The body is never
                                    decoded. Transport errors throw; HTTP errors do not.
        InstallPatches(vm, classes, excludeMasks, maxMinutes)
                                    @{ Status = 'Succeeded'|'Failed' }. A timeout throws
                                    System.TimeoutException; other failures throw other exceptions.
        AssessPatches(vm)           @{ Status = 'Succeeded'|'Failed'; AvailablePatches =
                                    @(@{ Name; Classification }); RebootPending = [bool] }. Classification
                                    is a string, or a string[] when the platform reports several; a
                                    patch is in a class when any of them matches.
        RunSessionCheck(vm, scriptText)
                                    [string] raw standard output of the script. A timeout throws
                                    System.TimeoutException.
        RestartVm(vm)               Issues one restart. Returns nothing meaningful.
        GetPowerState(vm)           [string] power state, for example 'running' or 'stopped'. A VM that
                                    no longer exists throws System.Management.Automation.ItemNotFoundException.
        TableGet(table, pk, rk)     The entity hashtable including PartitionKey, RowKey and ETag, or $null.
        TableInsert(table, entity)  'Created'|'Conflict'.
        TableReplace(table, entity, etag)
                                    'Replaced'|'PreconditionFailed'. A missing entity is also
                                    'PreconditionFailed'.
        TableUpsert(table, entity)  'Upserted'.
        TableQuery(table, pk)       Every entity in the partition, ordered by RowKey. Wrap the call in @().

        A vm argument is a VM hashtable from GetVms() or a VM resource ID string. Entities are
        hashtables with PartitionKey and RowKey; values may be nested hashtables or arrays, and the
        adapter is responsible for round-tripping them. Exceptions thrown by a script method reach
        callers wrapped in MethodInvocationException; inspect $_.Exception.GetBaseException().
    #>
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [AllowNull()]
        [object]$Adapter
    )

    $required = @(
        'Now', 'Sleep', 'GetIdentity', 'GetSubscriptionTags', 'GetVms', 'HttpGet', 'InstallPatches',
        'AssessPatches', 'RunSessionCheck', 'RestartVm', 'GetPowerState', 'TableGet',
        'TableInsert', 'TableReplace', 'TableUpsert', 'TableQuery'
    )

    if ($null -eq $Adapter) {
        throw 'Maintenance adapter is null.'
    }

    $missing = foreach ($name in $required) {
        $member = $Adapter.PSObject.Methods[$name]
        if ($null -eq $member -or $member.MemberType -ne 'ScriptMethod') {
            $name
        }
    }

    if ($missing) {
        throw "Maintenance adapter is missing script methods: $(@($missing) -join ', ')."
    }
}
