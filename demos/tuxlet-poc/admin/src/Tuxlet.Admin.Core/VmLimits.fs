namespace Tuxlet.Admin

open System
open System.Collections.Generic
open System.Threading
open System.Threading.Tasks
open FsToolkit.ErrorHandling

/// A VM name held for a user between admission and the VM appearing in Azure.
type Reservation =
    { PrincipalId: Guid
      VmName: string
      ResourceGroup: string
      ExpiresAt: DateTimeOffset }

/// What admission decided, with the usage count it reports.
type AdmissionDecision =
    /// The user already has a VM with this name.
    | VmExists of used: int
    | LimitReached of used: int
    /// Admitted (new or refreshed reservation); used includes this VM.
    | Admit of used: int * expiresAt: DateTimeOffset

/// Pure per-user VM limit accounting. Names are compared without regard to case, as Azure does.
[<RequireQualifiedAccess>]
module Admission =
    let ReservationLifetime = TimeSpan.FromMinutes 15.0

    let private names = StringComparer.OrdinalIgnoreCase

    let private isFor (principal: Guid) (vmName: string) (reservation: Reservation) =
        reservation.PrincipalId = principal && names.Equals(reservation.VmName, vmName)

    /// Drops expired reservations, and the user's reservations whose VM now exists in their inventory.
    let prune
        (now: DateTimeOffset)
        (principal: Guid)
        (existing: string list)
        (reservations: Reservation list)
        : Reservation list =
        reservations
        |> List.filter (fun reservation ->
            reservation.ExpiresAt > now
            && not (
                reservation.PrincipalId = principal
                && existing |> List.exists (fun name -> names.Equals(name, reservation.VmName))
            ))

    /// Distinct VM names counted against the user: existing VMs plus unexpired reservations.
    let used (principal: Guid) (existing: string list) (reservations: Reservation list) : int =
        let counted = HashSet<string>(existing, names)

        for reservation in reservations do
            if reservation.PrincipalId = principal then
                counted.Add reservation.VmName |> ignore

        counted.Count

    let remaining (limit: int option) (used: int) : int option =
        limit |> Option.map (fun limit -> max 0 (limit - used))

    /// Decides one admission and returns the reservations to keep. A repeated admission of a reserved
    /// name refreshes its expiry without counting it twice.
    let admit
        (now: DateTimeOffset)
        (limit: int option)
        (principal: Guid)
        (vmName: string)
        (resourceGroup: string)
        (existing: string list)
        (reservations: Reservation list)
        : AdmissionDecision * Reservation list =
        let current = prune now principal existing reservations
        let usedNow = used principal existing current
        let expiresAt = now + ReservationLifetime

        if existing |> List.exists (fun name -> names.Equals(name, vmName)) then
            VmExists usedNow, current
        elif current |> List.exists (isFor principal vmName) then
            let refreshed =
                current
                |> List.map (fun reservation ->
                    if isFor principal vmName reservation then
                        { reservation with
                            ResourceGroup = resourceGroup
                            ExpiresAt = expiresAt }
                    else
                        reservation)

            Admit(usedNow, expiresAt), refreshed
        else
            match limit with
            | Some limit when usedNow >= limit -> LimitReached usedNow, current
            | _ ->
                let reservation =
                    { PrincipalId = principal
                      VmName = vmName
                      ResourceGroup = resourceGroup
                      ExpiresAt = expiresAt }

                Admit(usedNow + 1, expiresAt), reservation :: current

/// The caller's VM allowance.
[<Sealed; AllowNullLiteral>]
type UserLimits
    (
        principalId: string,
        subscriptionId: string,
        limit: Nullable<int>,
        used: int,
        remaining: Nullable<int>,
        resourceGroups: int
    ) =
    member _.PrincipalId = principalId
    member _.SubscriptionId = subscriptionId

    /// Null when unlimited.
    member _.Limit = limit
    member _.Used = used

    /// Null when unlimited.
    member _.Remaining = remaining

    /// Number of the caller's resource groups the service can see.
    member _.ResourceGroups = resourceGroups

/// Either the caller's limits or a denial, never both.
[<Sealed>]
type LimitsOutcome private (limits: UserLimits, denial: ApiDenial) =
    member _.IsSuccess = not (isNull limits)
    member _.Limits = limits
    member _.Denial = denial
    static member Success(limits: UserLimits) = LimitsOutcome(limits, null)
    static member Denied(denial: ApiDenial) = LimitsOutcome(null, denial)

/// Result category of an admission request.
type AdmissionStatus =
    | Admitted = 0
    | InvalidVmName = 1
    | InvalidResourceGroup = 2
    | ResourceGroupNotOwned = 3
    | VmExists = 4
    | LimitReached = 5
    | Unavailable = 6

/// The answer to an admission request. Usage fields are meaningful for Admitted, VmExists, and LimitReached.
[<Sealed>]
type AdmissionOutcome
    internal
    (
        status: AdmissionStatus,
        message: string,
        principalId: string,
        vmName: string,
        resourceGroup: string,
        limit: Nullable<int>,
        used: int,
        remaining: Nullable<int>,
        reservationExpiresAt: Nullable<DateTimeOffset>,
        denial: ApiDenial
    ) =
    member _.Status = status
    member _.IsAdmitted = status = AdmissionStatus.Admitted

    /// Client-safe text for every status except Admitted and Unavailable.
    member _.Message = message
    member _.PrincipalId = principalId
    member _.VmName = vmName
    member _.ResourceGroup = resourceGroup
    member _.Limit = limit
    member _.Used = used
    member _.Remaining = remaining
    member _.ReservationExpiresAt = reservationExpiresAt

    /// Set only when Unavailable.
    member _.Denial = denial

[<RequireQualifiedAccess>]
module AdmissionMessages =
    [<Literal>]
    let InvalidVmName = "Invalid VM name."

    [<Literal>]
    let InvalidResourceGroup = "Invalid resource group name."

    [<Literal>]
    let ResourceGroupNotOwned =
        "Resource group is not visible to the administration API as yours; an administrator must re-run onboarding."

    [<Literal>]
    let VmExists = "VM already exists."

    [<Literal>]
    let LimitReached = "VM limit reached."

/// Enforces per-user VM limits. Policy comes from tags on the policy resource group; usage counts every VM
/// in the caller's resource groups plus names admitted but not yet created. Any failure fails closed.
/// Admission is serialized in-process, which is sufficient because the service runs as a single replica.
[<Sealed>]
type VmLimitService(deployment: Deployment, arm: IArmGateway, time: TimeProvider) =
    let gate = new SemaphoreSlim(1, 1)
    let sync = obj ()
    let mutable reservations: Reservation list = []

    let toNullable (value: 'value option) : Nullable<'value> =
        match value with
        | Some value -> Nullable value
        | None -> Nullable()

    let policyDenial (error: PolicyError) =
        ApiDenial.Unavailable(PolicyError.message error, PolicyError.reason error)

    let inventoryDenial (error: InventoryError) =
        ApiDenial.Unavailable(InventoryError.message error, InventoryError.reason error)

    /// The caller's effective limit and the resource groups the service can see as theirs.
    let readAllowance (caller: Caller) (cancellationToken: CancellationToken) =
        taskResult {
            let! tags = ArmQueries.readPolicy arm deployment cancellationToken |> TaskResult.mapError policyDenial
            let! limit = Policy.vmLimitFor caller.ObjectId tags |> Result.mapError policyDenial

            let! groups =
                ArmQueries.listTuxletGroups arm deployment cancellationToken
                |> TaskResult.mapError inventoryDenial

            return limit, Inventory.ownedBy caller.ObjectId groups
        }

    let listVmNames (owned: ResourceGroupInfo list) (cancellationToken: CancellationToken) =
        ArmQueries.listVirtualMachines arm deployment owned cancellationToken
        |> TaskResult.map (List.map (fun (_, vm) -> vm.Name))
        |> TaskResult.mapError inventoryDenial

    let outcome status message (caller: Caller) vmName resourceGroup limit used expiresAt denial =
        AdmissionOutcome(
            status,
            message,
            caller.PrincipalId,
            vmName,
            resourceGroup,
            toNullable limit,
            used,
            toNullable (if status = AdmissionStatus.Unavailable then None else Admission.remaining limit used),
            toNullable expiresAt,
            denial
        )

    let refuse status message caller vmName resourceGroup =
        outcome status message caller vmName resourceGroup None 0 None null

    let admit (caller: Caller) (vmName: string) (resourceGroup: string) (cancellationToken: CancellationToken) =
        task {
            match! readAllowance caller cancellationToken with
            | Error denial ->
                return outcome AdmissionStatus.Unavailable null caller vmName resourceGroup None 0 None denial
            | Ok(_, owned) when not (owned |> List.exists (fun group -> ResourceNames.same group.Name resourceGroup)) ->
                return
                    refuse
                        AdmissionStatus.ResourceGroupNotOwned
                        AdmissionMessages.ResourceGroupNotOwned
                        caller
                        vmName
                        resourceGroup
            | Ok(limit, owned) ->
                match! listVmNames owned cancellationToken with
                | Error denial ->
                    return outcome AdmissionStatus.Unavailable null caller vmName resourceGroup None 0 None denial
                | Ok existing ->
                    let now = time.GetUtcNow()

                    let decision =
                        lock sync (fun () ->
                            let decision, kept =
                                Admission.admit now limit caller.ObjectId vmName resourceGroup existing reservations

                            reservations <- kept
                            decision)

                    return
                        match decision with
                        | VmExists used ->
                            outcome
                                AdmissionStatus.VmExists
                                AdmissionMessages.VmExists
                                caller
                                vmName
                                resourceGroup
                                limit
                                used
                                None
                                null
                        | LimitReached used ->
                            outcome
                                AdmissionStatus.LimitReached
                                AdmissionMessages.LimitReached
                                caller
                                vmName
                                resourceGroup
                                limit
                                used
                                None
                                null
                        | Admit(used, expiresAt) ->
                            outcome
                                AdmissionStatus.Admitted
                                null
                                caller
                                vmName
                                resourceGroup
                                limit
                                used
                                (Some expiresAt)
                                null
        }

    /// Reports the caller's limit, usage, and visible resource groups.
    member _.GetLimitsAsync(caller: Caller, cancellationToken: CancellationToken) : Task<LimitsOutcome> =
        task {
            let! result =
                taskResult {
                    let! limit, owned = readAllowance caller cancellationToken
                    let! existing = listVmNames owned cancellationToken
                    let now = time.GetUtcNow()

                    let used =
                        lock sync (fun () ->
                            reservations <- Admission.prune now caller.ObjectId existing reservations
                            Admission.used caller.ObjectId existing reservations)

                    return
                        UserLimits(
                            caller.PrincipalId,
                            deployment.SubscriptionId,
                            toNullable limit,
                            used,
                            toNullable (Admission.remaining limit used),
                            owned.Length
                        )
                }

            return
                match result with
                | Ok limits -> LimitsOutcome.Success limits
                | Error denial -> LimitsOutcome.Denied denial
        }

    /// Admits one new VM name for the caller in one of their resource groups, or explains why not.
    member _.AdmitAsync
        (caller: Caller, vmName: string, resourceGroup: string, cancellationToken: CancellationToken)
        : Task<AdmissionOutcome> =
        task {
            if not (ResourceNames.isValidVmName vmName) then
                return refuse AdmissionStatus.InvalidVmName AdmissionMessages.InvalidVmName caller vmName resourceGroup
            elif not (ResourceNames.isValidResourceGroup resourceGroup) then
                return
                    refuse
                        AdmissionStatus.InvalidResourceGroup
                        AdmissionMessages.InvalidResourceGroup
                        caller
                        vmName
                        resourceGroup
            else
                do! gate.WaitAsync cancellationToken

                try
                    return! admit caller vmName resourceGroup cancellationToken
                finally
                    gate.Release() |> ignore
        }

    interface IDisposable with
        member _.Dispose() = gate.Dispose()
