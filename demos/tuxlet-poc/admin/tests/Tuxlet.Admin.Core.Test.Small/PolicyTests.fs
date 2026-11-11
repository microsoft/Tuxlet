module Tuxlet.Admin.Core.Test.Small.PolicyTests

open System
open Xunit
open Tuxlet.Admin
open Tuxlet.Admin.Core.Test.Small.Fixtures

let private policyBody (pairs: (string * string) list) = ArmJson.resource policyGroup pairs

let private policy (pairs: (string * string) list) =
    Policy.parse deployment (policyBody ((Tags.Deployment, deploymentName) :: pairs))

let private limitFor principal pairs =
    policy pairs |> Result.bind (Policy.vmLimitFor principal)

let private userOverride = Tags.vmLimitFor user

[<Fact>]
let ``Per-user override tags use the lowercase hyphenated object ID`` () =
    Assert.Equal("TuxletVmLimit-44444444-4444-4444-4444-444444444444", userOverride)

    Assert.Equal(
        "TuxletVmLimit-abcdef00-0000-0000-0000-000000000000",
        Tags.vmLimitFor (Guid.Parse "ABCDEF00-0000-0000-0000-000000000000")
    )

[<Theory>]
[<InlineData("0", 0)>]
[<InlineData("7", 7)>]
[<InlineData("007", 7)>]
[<InlineData("1000", 1000)>]
[<InlineData("0000000000000000000012", 12)>]
let ``Counts accept plain decimal digits within range`` (text: string, expected: int) =
    Assert.Equal(Some expected, Tags.parseCount 0 1000 text)

[<Theory>]
[<InlineData("")>]
[<InlineData(" 5")>]
[<InlineData("5 ")>]
[<InlineData("+5")>]
[<InlineData("-1")>]
[<InlineData("1001")>]
[<InlineData("1e3")>]
[<InlineData("5.0")>]
[<InlineData("1,000")>]
[<InlineData("٣")>]
[<InlineData("99999999999999999999")>]
let ``Counts reject anything but in-range ASCII digits`` (text: string) =
    Assert.Equal(None, Tags.parseCount 0 1000 text)
    Assert.Equal(None, Tags.parseCount 0 1000 null)

[<Fact>]
let ``Tag names are matched without regard to case`` () =
    let tags = Fixtures.tags [ "tuxletvmlimit", "3"; "TUXLETOWNER", "x" ]

    Assert.Equal(Some "3", tags.TryFind Tags.VmLimit)
    Assert.Equal(Some "x", tags.TryFind Tags.Owner)
    Assert.Equal(None, tags.TryFind "TuxletOther")

[<Fact>]
let ``Tag names that collide once case is ignored are rejected`` () =
    Assert.True((TagSet.TryCreate [ "a", "1"; "A", "2" ]).IsNone)
    Assert.Equal(Error MalformedPolicy, Policy.parse deployment """{"name":"tuxlet-core","tags":{"TuxletDeployment":"tuxlet-shared","TuxletVmLimit":"1","tuxletvmlimit":"2"}}""")

[<Fact>]
let ``The policy group must carry this deployment's tag`` () =
    Assert.True((policy []).IsOk)
    Assert.True((Policy.parse deployment """{"name":"tuxlet-core","tags":{"tuxletdeployment":"tuxlet-shared"}}""").IsOk)
    Assert.Equal(Error DeploymentMismatch, Policy.parse deployment (ArmJson.resource policyGroup []))
    Assert.Equal(Error DeploymentMismatch, Policy.parse deployment """{"name":"tuxlet-core"}""")
    Assert.Equal(Error DeploymentMismatch, Policy.parse deployment """{"name":"tuxlet-core","tags":null}""")

    for other in [ "tuxlet-other"; "TUXLET-SHARED"; " tuxlet-shared"; "" ] do
        Assert.Equal(
            Error DeploymentMismatch,
            Policy.parse deployment (ArmJson.resource policyGroup [ Tags.Deployment, other ])
        )

[<Theory>]
[<InlineData("")>]
[<InlineData("not json")>]
[<InlineData("[]")>]
[<InlineData("null")>]
[<InlineData("""{"tags":[]}""")>]
[<InlineData("""{"tags":"TuxletDeployment"}""")>]
[<InlineData("""{"tags":{"TuxletDeployment":"tuxlet-shared","TuxletVmLimit":3}}""")>]
let ``Malformed policy responses fail closed`` (body: string) =
    Assert.Equal(Error MalformedPolicy, Policy.parse deployment body)

[<Fact>]
let ``Without limit tags users are unlimited`` () =
    Assert.Equal(Ok None, limitFor user [])
    Assert.Equal(Ok None, limitFor user [ Tags.vmLimitFor otherUser, "2" ])

[<Fact>]
let ``The default limit applies when the user has no override`` () =
    Assert.Equal(Ok(Some 3), limitFor user [ Tags.VmLimit, "3" ])
    Assert.Equal(Ok(Some 3), limitFor user [ "TUXLETVMLIMIT", "3"; Tags.vmLimitFor otherUser, "9" ])

[<Fact>]
let ``A per-user override beats the default`` () =
    Assert.Equal(Ok(Some 10), limitFor user [ Tags.VmLimit, "3"; userOverride, "10" ])
    Assert.Equal(Ok(Some 1), limitFor user [ Tags.VmLimit, "3"; userOverride, "1" ])
    Assert.Equal(Ok(Some 5), limitFor user [ userOverride, "5" ])

[<Fact>]
let ``Override tag names are matched without regard to case`` () =
    let shouted = userOverride.ToUpperInvariant()

    Assert.Equal(Ok(Some 8), limitFor user [ Tags.VmLimit, "3"; shouted, "8" ])

[<Fact>]
let ``Overrides keyed by a non-canonical GUID form are ignored`` () =
    let braced = "TuxletVmLimit-{44444444-4444-4444-4444-444444444444}"
    let bare = "TuxletVmLimit-44444444444444444444444444444444"

    Assert.Equal(Ok(Some 3), limitFor user [ Tags.VmLimit, "3"; braced, "50"; bare, "60" ])

[<Fact>]
let ``A zero limit is a valid limit that blocks new VMs`` () =
    Assert.Equal(Ok(Some 0), limitFor user [ Tags.VmLimit, "0" ])
    Assert.Equal(Ok(Some 0), limitFor user [ Tags.VmLimit, "5"; userOverride, "0" ])

[<Theory>]
[<InlineData("")>]
[<InlineData("-1")>]
[<InlineData("1001")>]
[<InlineData("three")>]
[<InlineData(" 3")>]
[<InlineData("3.5")>]
let ``An invalid applicable limit fails closed`` (bad: string) =
    Assert.Equal(Error InvalidVmLimit, limitFor user [ Tags.VmLimit, bad ])
    Assert.Equal(Error InvalidVmLimit, limitFor user [ Tags.VmLimit, "3"; userOverride, bad ])

[<Fact>]
let ``Only the limit that applies is validated`` () =
    Assert.Equal(Ok(Some 4), limitFor user [ Tags.VmLimit, "oops"; userOverride, "4" ])
    Assert.Equal(Ok(Some 2), limitFor user [ Tags.VmLimit, "2"; Tags.vmLimitFor otherUser, "oops" ])

[<Fact>]
let ``Apt updates are off without the tag`` () =
    Assert.Equal(AptUpdateDisabled, Policy.aptUpdate TagSet.Empty)

[<Theory>]
[<InlineData("1", 1)>]
[<InlineData("24", 24)>]
[<InlineData("720", 720)>]
[<InlineData("0168", 168)>]
let ``Apt updates run at the configured interval`` (text: string, hours: int) =
    Assert.Equal(AptUpdateEvery hours, Policy.aptUpdate (Fixtures.tags [ "tuxletaptupdatehours", text ]))

[<Theory>]
[<InlineData("0")>]
[<InlineData("721")>]
[<InlineData("")>]
[<InlineData("daily")>]
[<InlineData("-24")>]
[<InlineData("12.5")>]
let ``An invalid apt update interval disables maintenance and is reported`` (text: string) =
    Assert.Equal(AptUpdateMisconfigured, Policy.aptUpdate (Fixtures.tags [ Tags.AptUpdateHours, text ]))

[<Fact>]
let ``Policy error text never echoes tag content`` () =
    for error in [ PolicyUnavailable; MalformedPolicy; DeploymentMismatch; InvalidVmLimit ] do
        let message = PolicyError.message error
        Assert.False(String.IsNullOrWhiteSpace message)
        Assert.DoesNotContain(deploymentName, message)
        Assert.False(String.IsNullOrWhiteSpace(PolicyError.reason error))