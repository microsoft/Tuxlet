namespace Tuxlet.Admin

open System
open System.Text.Json
open FsToolkit.ErrorHandling

/// Why administrator policy cannot be trusted. Every case fails closed.
type PolicyError =
    /// The policy resource group could not be read.
    | PolicyUnavailable
    /// Azure answered with something that is not a resource group with string tags.
    | MalformedPolicy
    /// The policy resource group is not tagged as belonging to this deployment.
    | DeploymentMismatch
    /// The VM limit that applies to the caller is present but not a whole number from 0 to 1000.
    | InvalidVmLimit

[<RequireQualifiedAccess>]
module PolicyError =
    /// Client-safe text; it never echoes tag names or values.
    let message (error: PolicyError) : string =
        match error with
        | PolicyUnavailable -> "Deployment policy is unavailable."
        | MalformedPolicy -> "Deployment policy is invalid."
        | DeploymentMismatch -> "Deployment policy does not belong to this deployment."
        | InvalidVmLimit -> "The VM limit policy is invalid; an administrator must correct it."

    /// Stable, secret-free label for logs and tests.
    let reason (error: PolicyError) : string =
        match error with
        | PolicyUnavailable -> "policy-unavailable"
        | MalformedPolicy -> "malformed-policy"
        | DeploymentMismatch -> "deployment-mismatch"
        | InvalidVmLimit -> "invalid-vm-limit"

/// Whether scheduled package index refreshes are on.
type AptUpdatePolicy =
    | AptUpdateDisabled
    | AptUpdateEvery of hours: int
    /// The tag is present but invalid, so maintenance stays off and the problem is reported.
    | AptUpdateMisconfigured

/// Administrator policy, written by administrators as tags on the bootstrap resource group.
/// Azure RBAC on that group is the administrative authority; this service only reads it.
[<RequireQualifiedAccess>]
module Policy =
    [<Literal>]
    let MaxVmLimit = 1000

    [<Literal>]
    let MaxAptUpdateHours = 720

    [<Literal>]
    let InvalidAptUpdateMessage =
        "TuxletAptUpdateHours must be a whole number of hours from 1 to 720."

    /// Parses the policy resource group and proves it belongs to this deployment.
    let parse (deployment: Deployment) (body: string) : Result<TagSet, PolicyError> =
        result {
            let! root =
                Json.tryParse body
                |> Option.filter (fun root -> root.ValueKind = JsonValueKind.Object)
                |> Result.requireSome MalformedPolicy

            let! tags = Tags.read root |> Result.requireSome MalformedPolicy

            do!
                tags.TryFind Tags.Deployment = Some deployment.Name
                |> Result.requireTrue DeploymentMismatch

            return tags
        }

    let private parseLimit (text: string) : Result<int option, PolicyError> =
        Tags.parseCount 0 MaxVmLimit text
        |> Result.requireSome InvalidVmLimit
        |> Result.map Some

    /// The caller's limit: their override when present, otherwise the default, otherwise unlimited (None).
    /// Only the value that applies is validated, and an invalid one fails closed.
    let vmLimitFor (principal: Guid) (tags: TagSet) : Result<int option, PolicyError> =
        match tags.TryFind(Tags.vmLimitFor principal) with
        | Some value -> parseLimit value
        | None ->
            match tags.TryFind Tags.VmLimit with
            | Some value -> parseLimit value
            | None -> Ok None

    let aptUpdate (tags: TagSet) : AptUpdatePolicy =
        match tags.TryFind Tags.AptUpdateHours with
        | None -> AptUpdateDisabled
        | Some text ->
            match Tags.parseCount 1 MaxAptUpdateHours text with
            | Some hours -> AptUpdateEvery hours
            | None -> AptUpdateMisconfigured
