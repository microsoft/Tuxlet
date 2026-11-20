namespace Tuxlet.Admin

open System.Threading
open System.Threading.Tasks

/// Reads policy and inventory through the ARM gateway. Every non-2xx answer or unexpected shape fails closed.
[<RequireQualifiedAccess>]
module ArmQueries =
    let readPolicy
        (arm: IArmGateway)
        (deployment: Deployment)
        (cancellationToken: CancellationToken)
        : Task<Result<TagSet, PolicyError>> =
        task {
            let! response = arm.GetAsync(ArmPaths.policyGroup deployment, cancellationToken)

            return
                if response.IsSuccess then
                    Policy.parse deployment response.Body
                else
                    Error PolicyUnavailable
        }

    /// Reads every page of a list, following only trusted continuation links.
    let private listAll
        (arm: IArmGateway)
        (readItem: System.Text.Json.JsonElement -> 'item option)
        (firstUrl: string)
        (cancellationToken: CancellationToken)
        : Task<Result<'item list, InventoryError>> =
        task {
            let items = ResizeArray<'item>()
            let mutable next = Some firstUrl
            let mutable pages = 0
            let mutable failure = None

            while next.IsSome && failure.IsNone do
                if pages >= Inventory.MaxPages then
                    failure <- Some TooManyPages
                else
                    pages <- pages + 1
                    let! response = arm.GetAsync(next.Value, cancellationToken)

                    if not response.IsSuccess then
                        failure <- Some InventoryUnavailable
                    else
                        match Inventory.parsePage readItem response.Body with
                        | Error error -> failure <- Some error
                        | Ok(page, None) ->
                            items.AddRange page
                            next <- None
                        | Ok(page, Some link) ->
                            match ArmPaths.tryNextLink link with
                            | Some path ->
                                items.AddRange page
                                next <- Some path
                            | None -> failure <- Some UntrustedNextLink

            return
                match failure with
                | Some error -> Error error
                | None -> Ok(List.ofSeq items)
        }

    /// Every resource group of the deployment that can hold user VMs, whoever owns it.
    let listTuxletGroups
        (arm: IArmGateway)
        (deployment: Deployment)
        (cancellationToken: CancellationToken)
        : Task<Result<ResourceGroupInfo list, InventoryError>> =
        task {
            let! groups = listAll arm Inventory.readResourceGroup (ArmPaths.tuxletGroups deployment) cancellationToken
            return groups |> Result.map (Inventory.tuxletGroups deployment)
        }

    /// Every VM in the given groups, paired with its group.
    let listVirtualMachines
        (arm: IArmGateway)
        (deployment: Deployment)
        (groups: ResourceGroupInfo list)
        (cancellationToken: CancellationToken)
        : Task<Result<(ResourceGroupInfo * VirtualMachineInfo) list, InventoryError>> =
        task {
            let found = ResizeArray()
            let mutable failure = None

            for group in groups do
                if failure.IsNone then
                    let! vms =
                        listAll
                            arm
                            Inventory.readVirtualMachine
                            (ArmPaths.virtualMachines deployment group.Name)
                            cancellationToken

                    match vms with
                    | Ok vms -> found.AddRange(vms |> List.map (fun vm -> group, vm))
                    | Error error -> failure <- Some error

            return
                match failure with
                | Some error -> Error error
                | None -> Ok(List.ofSeq found)
        }
