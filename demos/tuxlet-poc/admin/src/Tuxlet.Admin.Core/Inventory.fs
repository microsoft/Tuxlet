namespace Tuxlet.Admin

open System
open System.Text.Json
open FsToolkit.ErrorHandling

/// A resource group as listed by Azure.
type ResourceGroupInfo = { Name: string; Tags: TagSet }

/// A VM as listed by Azure. VM-level tags are deliberately not read: users with VM Contributor can edit them.
type VirtualMachineInfo =
    {
        Id: string
        Name: string
        Location: string option
        /// properties.storageProfile.osDisk.osType, e.g. "Linux".
        OsType: string option
    }

/// Why the deployment's inventory cannot be read. Every case fails closed.
type InventoryError =
    | InventoryUnavailable
    | MalformedInventory
    /// A continuation link pointed somewhere other than Azure Resource Manager.
    | UntrustedNextLink
    | TooManyPages

[<RequireQualifiedAccess>]
module InventoryError =
    /// Client-safe text; it never echoes Azure response content.
    let message (error: InventoryError) : string =
        match error with
        | InventoryUnavailable -> "VM inventory is unavailable."
        | MalformedInventory
        | UntrustedNextLink -> "VM inventory response is invalid."
        | TooManyPages -> "VM inventory is too large to read."

    let reason (error: InventoryError) : string =
        match error with
        | InventoryUnavailable -> "inventory-unavailable"
        | MalformedInventory -> "malformed-inventory"
        | UntrustedNextLink -> "untrusted-next-link"
        | TooManyPages -> "too-many-pages"

[<RequireQualifiedAccess>]
module Inventory =
    /// Upper bound on pages followed for one listing, which also stops continuation loops.
    [<Literal>]
    let MaxPages = 100

    /// Parses one page of an Azure list: an object with a "value" array and an optional "nextLink".
    let parsePage
        (readItem: JsonElement -> 'item option)
        (body: string)
        : Result<'item list * string option, InventoryError> =
        result {
            let! root =
                Json.tryParse body
                |> Option.filter (fun root -> root.ValueKind = JsonValueKind.Object)
                |> Result.requireSome MalformedInventory

            let! nextLink =
                match Json.tryProperty "nextLink" root with
                | None -> Ok None
                | Some link when link.ValueKind = JsonValueKind.Null -> Ok None
                | Some link when link.ValueKind = JsonValueKind.String ->
                    Ok(Some(link.GetString()) |> Option.filter (fun text -> text.Length > 0))
                | Some _ -> Error MalformedInventory

            let! values =
                Json.tryProperty "value" root
                |> Option.filter (fun value -> value.ValueKind = JsonValueKind.Array)
                |> Result.requireSome MalformedInventory

            let items = [ for item in values.EnumerateArray() -> readItem item ]
            do! items |> List.forall Option.isSome |> Result.requireTrue MalformedInventory

            return List.choose id items, nextLink
        }

    let readResourceGroup (element: JsonElement) : ResourceGroupInfo option =
        option {
            let! name = Json.tryText "name" element
            let! tags = Tags.read element
            return { Name = name; Tags = tags }
        }

    let readVirtualMachine (element: JsonElement) : VirtualMachineInfo option =
        option {
            let! id = Json.tryText "id" element
            let! name = Json.tryText "name" element

            return
                { Id = id
                  Name = name
                  Location = Json.tryText "location" element
                  OsType =
                    Json.tryPath [ "properties"; "storageProfile"; "osDisk"; "osType" ] element
                    |> Option.bind Json.tryString }
        }

    /// Groups that can hold user VMs: tagged exactly for this deployment, excluding the policy group and
    /// the shared network group (named after the deployment).
    let tuxletGroups (deployment: Deployment) (groups: ResourceGroupInfo list) : ResourceGroupInfo list =
        groups
        |> List.filter (fun group ->
            group.Tags.TryFind Tags.Deployment = Some deployment.Name
            && not (ResourceNames.same group.Name deployment.PolicyResourceGroup)
            && not (ResourceNames.same group.Name deployment.Name))

    /// The owner recorded on the group, when it is a well-formed object ID.
    let ownerOf (group: ResourceGroupInfo) : Guid option =
        group.Tags.TryFind Tags.Owner
        |> Option.bind (fun text ->
            match Guid.TryParseExact(text, "D") with
            | true, owner -> Some owner
            | false, _ -> None)

    let ownedBy (principal: Guid) (groups: ResourceGroupInfo list) : ResourceGroupInfo list =
        groups |> List.filter (fun group -> ownerOf group = Some principal)

    let isLinux (vm: VirtualMachineInfo) : bool =
        vm.OsType
        |> Option.exists (fun osType -> String.Equals(osType, "Linux", StringComparison.OrdinalIgnoreCase))
