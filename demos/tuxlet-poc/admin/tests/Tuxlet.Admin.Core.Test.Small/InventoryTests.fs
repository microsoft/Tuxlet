module Tuxlet.Admin.Core.Test.Small.InventoryTests

open System
open Xunit
open Tuxlet.Admin
open Tuxlet.Admin.Core.Test.Small.Fixtures

let private group name pairs : ResourceGroupInfo = { Name = name; Tags = Fixtures.tags pairs }

let private tuxletGroup name owner =
    group name [ Tags.Deployment, deploymentName; Tags.Owner, owner ]

let private names (groups: ResourceGroupInfo list) = groups |> List.map _.Name

let private firstPage = ArmPaths.tuxletGroups deployment

let private link (path: string) = "https://management.azure.com" + path

[<Fact>]
let ``Paths match the Azure Resource Manager contract`` () =
    Assert.Equal(
        "/subscriptions/22222222-2222-2222-2222-222222222222/resourcegroups/tuxlet-core?api-version=2021-04-01",
        ArmPaths.policyGroup deployment
    )

    Assert.Equal(
        "/subscriptions/22222222-2222-2222-2222-222222222222/resourcegroups?api-version=2021-04-01&$filter=tagName%20eq%20%27TuxletDeployment%27%20and%20tagValue%20eq%20%27tuxlet-shared%27",
        ArmPaths.tuxletGroups deployment
    )

    Assert.Equal(
        "/subscriptions/22222222-2222-2222-2222-222222222222/resourceGroups/tuxlet-alice/providers/Microsoft.Compute/virtualMachines?api-version=2024-07-01",
        ArmPaths.virtualMachines deployment userGroup
    )

[<Fact>]
let ``The tag filter escapes quotes and encodes reserved characters`` () =
    let odd = { deployment with Name = "a'b&c=d" }

    Assert.EndsWith(
        "&$filter=tagName%20eq%20%27TuxletDeployment%27%20and%20tagValue%20eq%20%27a%27%27b%26c%3Dd%27",
        ArmPaths.tuxletGroups odd
    )

[<Fact>]
let ``Group names are escaped as path segments`` () =
    Assert.Contains("/resourceGroups/rg%28a%29/", ArmPaths.virtualMachines deployment "rg(a)")

[<Fact>]
let ``Run command paths are scoped to the VM`` () =
    let vm = ArmJson.vmId userGroup "dev1"

    Assert.Equal(vm + "?api-version=2024-07-01&$expand=instanceView", ArmPaths.instanceView vm)

    Assert.Equal(
        vm + "/runCommands/tuxlet-apt-update?api-version=2024-07-01",
        ArmPaths.runCommand vm AptUpdate.RunCommandName
    )

    Assert.Equal(
        vm + "/runCommands/tuxlet-apt-update?api-version=2024-07-01&$expand=instanceView",
        ArmPaths.runCommandStatus vm AptUpdate.RunCommandName
    )

[<Fact>]
let ``Only plain VM IDs in the subscription and expected group are trusted`` () =
    let good = ArmJson.vmId userGroup "dev1"

    Assert.Equal(Some good, ArmPaths.tryVirtualMachine deployment userGroup good)
    Assert.Equal(Some good, ArmPaths.tryVirtualMachine deployment "TUXLET-ALICE" good)

    let bad =
        [ null
          ""
          ArmJson.vmId otherGroup "dev1"
          good.Replace(subscription, "99999999-9999-9999-9999-999999999999")
          good + "/extensions/x"
          good + "?api-version=1"
          "https://evil.example" + good
          good.Replace("/virtualMachines/", "/virtualMachineScaleSets/")
          good.Replace("dev1", "dev 1")
          good.Replace("dev1", "../dev1") ]

    for id in bad do
        Assert.Equal(None, ArmPaths.tryVirtualMachine deployment userGroup id)

[<Fact>]
let ``Continuation links are followed only on the management host`` () =
    Assert.Equal(Some "/subscriptions/x?page=2", ArmPaths.tryNextLink "https://management.azure.com/subscriptions/x?page=2")
    Assert.Equal(Some "/subscriptions/x", ArmPaths.tryNextLink "https://MANAGEMENT.azure.com:443/subscriptions/x")

    for bad in
        [ "http://management.azure.com/subscriptions/x"
          "https://management.azure.com.evil.example/subscriptions/x"
          "https://evil.example/subscriptions/x"
          "https://management.azure.com:8443/subscriptions/x"
          "https://user@management.azure.com/subscriptions/x"
          "/subscriptions/x"
          "not a link" ] do
        Assert.Equal(None, ArmPaths.tryNextLink bad)

[<Fact>]
let ``Tuxlet groups exclude the policy and shared network groups`` () =
    let groups =
        [ tuxletGroup userGroup (string user)
          group "TUXLET-CORE" [ Tags.Deployment, deploymentName ]
          group "Tuxlet-Shared" [ Tags.Deployment, deploymentName ]
          tuxletGroup otherGroup (string otherUser) ]

    Assert.Equal<string list>([ userGroup; otherGroup ], names (Inventory.tuxletGroups deployment groups))

[<Fact>]
let ``Tuxlet groups must carry this deployment's tag exactly`` () =
    let groups =
        [ group "a" [ Tags.Deployment, deploymentName ]
          group "b" [ "tuxletdeployment", deploymentName ]
          group "c" [ Tags.Deployment, "TUXLET-SHARED" ]
          group "d" [ Tags.Deployment, "tuxlet-other" ]
          group "e" [] ]

    Assert.Equal<string list>([ "a"; "b" ], names (Inventory.tuxletGroups deployment groups))

[<Fact>]
let ``Ownership compares object IDs without regard to case`` () =
    let owner = Guid.Parse "abcdef01-2345-6789-abcd-ef0123456789"

    let groups =
        [ tuxletGroup "lower" "abcdef01-2345-6789-abcd-ef0123456789"
          group "upper" [ Tags.Deployment, deploymentName; "TUXLETOWNER", "ABCDEF01-2345-6789-ABCD-EF0123456789" ]
          tuxletGroup "other" (string otherUser)
          tuxletGroup "braced" "{abcdef01-2345-6789-abcd-ef0123456789}"
          tuxletGroup "garbage" "alice"
          group "unowned" [ Tags.Deployment, deploymentName ] ]

    Assert.Equal<string list>([ "lower"; "upper" ], names (Inventory.ownedBy owner groups))

[<Fact>]
let ``VM listings read OS type but never VM tags`` () =
    let body =
        ArmJson.page
            [ ArmJson.vmWith userGroup "dev1" "Linux" [ Tags.Owner, string otherUser ]
              ArmJson.vmWith userGroup "win1" "Windows" [] ]
            None

    match Inventory.parsePage Inventory.readVirtualMachine body with
    | Ok(vms, None) ->
        Assert.Equal<string list>([ "dev1"; "win1" ], vms |> List.map _.Name)
        Assert.Equal<bool list>([ true; false ], vms |> List.map Inventory.isLinux)
        Assert.Equal(Some "westeurope", vms.Head.Location)
    | other -> failwithf "unexpected %A" other

[<Theory>]
[<InlineData("")>]
[<InlineData("{}")>]
[<InlineData("""{"value":{}}""")>]
[<InlineData("""{"value":[{"id":"x"}]}""")>]
[<InlineData("""{"value":[],"nextLink":5}""")>]
[<InlineData("""{"value":[{"name":"rg","tags":{"a":1}}]}""")>]
let ``Malformed pages fail closed`` (body: string) =
    Assert.Equal(Error MalformedInventory, Inventory.parsePage Inventory.readResourceGroup body |> Result.map ignore)

[<Fact>]
let ``Listing follows every page and re-checks tags`` () =
    task {
        let arm = FakeArm()
        let second = "/subscriptions/x/resourcegroups?page=2"
        let third = "/subscriptions/x/resourcegroups?page=3"

        arm.Intercept <-
            fun url _ ->
                if url = firstPage then
                    Some(ArmResponse.Of(200, ArmJson.page [ ArmJson.group "rg1" (string user) ] (Some(link second))))
                elif url = second then
                    Some(
                        ArmResponse.Of(
                            200,
                            ArmJson.page
                                [ ArmJson.resource "wrong" [ Tags.Deployment, "tuxlet-other" ]
                                  ArmJson.resource policyGroup [ Tags.Deployment, deploymentName ] ]
                                (Some(link third))
                        )
                    )
                elif url = third then
                    Some(ArmResponse.Of(200, ArmJson.page [ ArmJson.group "rg3" (string otherUser) ] None))
                else
                    None

        let! groups = ArmQueries.listTuxletGroups arm deployment (cancel ())

        match groups with
        | Ok groups -> Assert.Equal<string list>([ "rg1"; "rg3" ], names groups)
        | Error error -> failwithf "unexpected %A" error

        Assert.Equal<string list>([ firstPage; second; third ], arm.Gets)
    }

[<Fact>]
let ``VM listings follow pagination per group`` () =
    task {
        let arm = FakeArm()
        let next = "/subscriptions/x/vms?page=2"
        let groups = [ tuxletGroup userGroup (string user) ]

        arm.Intercept <-
            fun url _ ->
                if url = ArmPaths.virtualMachines deployment userGroup then
                    Some(ArmResponse.Of(200, ArmJson.page [ ArmJson.vm userGroup "a" ] (Some(link next))))
                elif url = next then
                    Some(ArmResponse.Of(200, ArmJson.page [ ArmJson.vm userGroup "b" ] None))
                else
                    None

        let! vms = ArmQueries.listVirtualMachines arm deployment groups (cancel ())

        match vms with
        | Ok vms -> Assert.Equal<string list>([ "a"; "b" ], vms |> List.map (snd >> _.Name))
        | Error error -> failwithf "unexpected %A" error
    }

[<Fact>]
let ``Untrusted continuation links fail closed`` () =
    task {
        let arm = FakeArm()

        arm.Intercept <-
            fun url _ ->
                if url = firstPage then
                    Some(ArmResponse.Of(200, ArmJson.page [] (Some "https://evil.example/steal")))
                else
                    None

        let! groups = ArmQueries.listTuxletGroups arm deployment (cancel ())

        Assert.Equal(Error UntrustedNextLink, groups |> Result.map ignore)
        Assert.Equal(1, arm.Gets.Length)
    }

[<Fact>]
let ``Endless continuation stops after the page limit`` () =
    task {
        let arm = FakeArm()

        arm.Intercept <-
            fun url _ ->
                if url.Contains "/resourcegroups" then
                    Some(ArmResponse.Of(200, ArmJson.page [] (Some(link "/subscriptions/x/resourcegroups?again"))))
                else
                    None

        let! groups = ArmQueries.listTuxletGroups arm deployment (cancel ())

        Assert.Equal(Error TooManyPages, groups |> Result.map ignore)
        Assert.Equal(Inventory.MaxPages, arm.Gets.Length)
    }

[<Theory>]
[<InlineData(0)>]
[<InlineData(403)>]
[<InlineData(404)>]
[<InlineData(429)>]
[<InlineData(500)>]
let ``Failed inventory reads fail closed`` (status: int) =
    task {
        let arm = FakeArm()

        arm.Intercept <- fun url _ -> if url = firstPage then Some(ArmResponse.Of(status, "{}")) else None

        let! groups = ArmQueries.listTuxletGroups arm deployment (cancel ())

        Assert.Equal(Error InventoryUnavailable, groups |> Result.map ignore)
    }

[<Fact>]
let ``A failed later page fails the whole listing`` () =
    task {
        let arm = FakeArm()
        let second = "/subscriptions/x/resourcegroups?page=2"

        arm.Intercept <-
            fun url _ ->
                if url = firstPage then
                    Some(ArmResponse.Of(200, ArmJson.page [ ArmJson.group "rg1" (string user) ] (Some(link second))))
                elif url = second then
                    Some(ArmResponse.Of(500, ""))
                else
                    None

        let! groups = ArmQueries.listTuxletGroups arm deployment (cancel ())

        Assert.Equal(Error InventoryUnavailable, groups |> Result.map ignore)
    }

[<Fact>]
let ``A failed VM listing fails the whole inventory`` () =
    task {
        let arm = FakeArm()
        let groups = [ tuxletGroup userGroup (string user); tuxletGroup "tuxlet-alice2" (string user) ]

        arm.Intercept <-
            fun url _ ->
                if url = ArmPaths.virtualMachines deployment userGroup then
                    Some(ArmResponse.Of(403, "{}"))
                else
                    None

        let! vms = ArmQueries.listVirtualMachines arm deployment groups (cancel ())

        Assert.Equal(Error InventoryUnavailable, vms |> Result.map ignore)
    }

[<Theory>]
[<InlineData(0)>]
[<InlineData(403)>]
[<InlineData(404)>]
let ``Unreadable policy fails closed`` (status: int) =
    task {
        let arm = FakeArm()

        arm.Intercept <-
            fun url _ ->
                if url = ArmPaths.policyGroup deployment then
                    Some(ArmResponse.Of(status, ""))
                else
                    None

        let! policy = ArmQueries.readPolicy arm deployment (cancel ())

        Assert.Equal(Error PolicyUnavailable, policy |> Result.map ignore)
    }

[<Fact>]
let ``Policy from another deployment fails closed`` () =
    task {
        let arm = FakeArm(PolicyTags = [ Tags.Deployment, "tuxlet-other"; Tags.VmLimit, "5" ])

        let! policy = ArmQueries.readPolicy arm deployment (cancel ())

        Assert.Equal(Error DeploymentMismatch, policy |> Result.map ignore)
    }