namespace Tuxlet.Admin.Core.Test.Small

open System
open System.Collections.Concurrent
open System.Text.Json
open System.Threading.Tasks
open Xunit
open Tuxlet.Admin

/// Shared identities for every test. All values are obviously fake.
module Fixtures =
    let tenant = "11111111-1111-1111-1111-111111111111"
    let subscription = "22222222-2222-2222-2222-222222222222"
    let apiAudience = "33333333-3333-3333-3333-333333333333"
    let user = Guid.Parse "44444444-4444-4444-4444-444444444444"
    let otherUser = Guid.Parse "55555555-5555-5555-5555-555555555555"
    let deploymentName = "tuxlet-shared"
    let policyGroup = "tuxlet-core"
    let userGroup = "tuxlet-alice"
    let otherGroup = "tuxlet-bob"

    let deployment =
        { TenantId = tenant
          SubscriptionId = subscription
          ApiAudience = apiAudience
          Name = deploymentName
          PolicyResourceGroup = policyGroup }

    let start = DateTimeOffset(2026, 1, 1, 8, 0, 0, TimeSpan.Zero)

    let caller = Caller user
    let otherCaller = Caller otherUser

    let cancel () = TestContext.Current.CancellationToken

    let tags (pairs: (string * string) list) : TagSet = TagSet.TryCreate pairs |> Option.get

    let claims objectId tenantId scope =
        { ObjectId = objectId
          TenantId = tenantId
          Scope = scope }

/// Azure-shaped JSON for fakes.
module ArmJson =
    let private serialize (value: obj) = JsonSerializer.Serialize value

    let resource (name: string) (tags: (string * string) list) : string =
        serialize {| name = name; tags = dict tags |}

    /// A Tuxlet resource group owned by the given object ID text.
    let group (name: string) (owner: string) : string =
        resource name [ Tags.Deployment, Fixtures.deploymentName; Tags.Owner, owner ]

    let vmId (group: string) (name: string) : string =
        $"/subscriptions/{Fixtures.subscription}/resourceGroups/{group}/providers/Microsoft.Compute/virtualMachines/{name}"

    let vmWith (group: string) (name: string) (osType: string) (vmTags: (string * string) list) : string =
        serialize
            {| id = vmId group name
               name = name
               location = "westeurope"
               tags = dict vmTags
               properties = {| storageProfile = {| osDisk = {| osType = osType |} |} |} |}

    let vm (group: string) (name: string) : string = vmWith group name "Linux" []

    let page (items: string list) (nextLink: string option) : string =
        let values = String.concat "," items

        let next =
            match nextLink with
            | Some link -> ",\"nextLink\":" + serialize link
            | None -> ""

        "{\"value\":[" + values + "]" + next + "}"

    let instanceView (powerState: string) : string =
        serialize
            {| properties =
                {| instanceView =
                    {| statuses =
                        [| {| code = "ProvisioningState/succeeded" |}
                           {| code = "PowerState/" + powerState |} |] |} |} |}

    /// A run command GET with instance view for the given run.
    let runCommand (runId: string) (provisioning: string) (execution: string) (exitCode: int option) : string =
        let view =
            match exitCode with
            | Some code -> box {| executionState = execution; exitCode = code |}
            | None -> box {| executionState = execution |}

        serialize
            {| properties =
                {| provisioningState = provisioning
                   parameters = [| {| name = AptUpdate.RunParameter; value = runId |} |]
                   instanceView = view |} |}

/// Answers ARM requests from an in-memory deployment and records every call.
type FakeArm() =
    let gets = ConcurrentQueue<string>()
    let puts = ConcurrentQueue<string * string>()
    let vms = ConcurrentDictionary<string, string list>(StringComparer.OrdinalIgnoreCase)

    member val PolicyTags: (string * string) list = [ Tags.Deployment, Fixtures.deploymentName ] with get, set

    member val Groups: string list = [] with get, set

    /// Consulted before the defaults; None falls through. The body is set for PUTs.
    member val Intercept: string -> string option -> ArmResponse option = (fun _ _ -> None) with get, set

    /// Awaited before each GET is answered, e.g. to hold a request open.
    member val BeforeGet: string -> Task = (fun _ -> Task.CompletedTask) with get, set

    member _.SetVms(group: string, items: string list) = vms[group] <- items

    member _.Gets = List.ofSeq gets
    member _.Puts = List.ofSeq puts

    member this.Answer(url: string, body: string option) : ArmResponse =
        match this.Intercept url body with
        | Some response -> response
        | None when body.IsSome -> ArmResponse.Of(404, "{}")
        | None when url = ArmPaths.policyGroup Fixtures.deployment ->
            ArmResponse.Of(200, ArmJson.resource Fixtures.policyGroup this.PolicyTags)
        | None when url = ArmPaths.tuxletGroups Fixtures.deployment -> ArmResponse.Of(200, ArmJson.page this.Groups None)
        | None ->
            match vms |> Seq.tryFind (fun pair -> url = ArmPaths.virtualMachines Fixtures.deployment pair.Key) with
            | Some pair -> ArmResponse.Of(200, ArmJson.page pair.Value None)
            | None when url.Contains "/providers/Microsoft.Compute/virtualMachines?" ->
                ArmResponse.Of(200, ArmJson.page [] None)
            | None -> ArmResponse.Of(404, "{}")

    interface IArmGateway with
        member this.GetAsync(url, _cancellationToken) =
            task {
                gets.Enqueue url
                do! this.BeforeGet url
                return this.Answer(url, None)
            }

        member this.PutAsync(url, body, _cancellationToken) =
            puts.Enqueue((url, body))
            Task.FromResult(this.Answer(url, Some body))

/// Verifier that maps known tokens to results and records what it was asked.
type FakeTokenVerifier(results: (string * TokenVerificationResult) list) =
    let known = dict results
    let calls = ConcurrentQueue<string>()

    member _.Calls = List.ofSeq calls

    interface ITokenVerifier with
        member _.VerifyAsync(token, _cancellationToken) =
            calls.Enqueue token

            match known.TryGetValue token with
            | true, result -> Task.FromResult result
            | false, _ -> Task.FromResult TokenVerificationResult.Rejected