module Tuxlet.Admin.Core.Test.Small.AdmissionTests

open System
open System.Threading.Tasks
open Microsoft.Extensions.Time.Testing
open Xunit
open Tuxlet.Admin
open Tuxlet.Admin.Core.Test.Small.Fixtures

let private lifetime = TimeSpan.FromMinutes 15.0

let private reservation principal name expiresAt =
    { PrincipalId = principal
      VmName = name
      ResourceGroup = userGroup
      ExpiresAt = expiresAt }

let private admitPure limit existing reservations name =
    Admission.admit start limit user name userGroup existing reservations

[<Fact>]
let ``A new name is admitted and reserved for fifteen minutes`` () =
    let decision, kept = admitPure (Some 2) [ "dev1" ] [] "dev2"

    Assert.Equal(Admit(2, start + lifetime), decision)
    Assert.Equal<Reservation list>([ reservation user "dev2" (start + lifetime) ], kept)

[<Fact>]
let ``Without a limit every new name is admitted`` () =
    let existing = [ for index in 1..50 -> $"dev{index}" ]
    let decision, _ = admitPure None existing [] "another"

    Assert.Equal(Admit(51, start + lifetime), decision)

[<Fact>]
let ``The limit counts existing VMs and reservations`` () =
    let held = [ reservation user "dev2" (start + TimeSpan.FromMinutes 1.0) ]
    let decision, kept = admitPure (Some 2) [ "dev1" ] held "dev3"

    Assert.Equal(LimitReached 2, decision)
    Assert.Equal<Reservation list>(held, kept)

[<Fact>]
let ``A zero limit blocks new VMs`` () =
    let decision, kept = admitPure (Some 0) [] [] "dev1"

    Assert.Equal(LimitReached 0, decision)
    Assert.Empty kept

[<Fact>]
let ``Existing VM names are refused without regard to case`` () =
    let decision, _ = admitPure None [ "Dev1" ] [] "DEV1"

    Assert.Equal(VmExists 1, decision)

[<Fact>]
let ``Existing names are refused even when the user is over the limit`` () =
    let decision, _ = admitPure (Some 0) [ "dev1"; "dev2" ] [] "dev1"

    Assert.Equal(VmExists 2, decision)

[<Fact>]
let ``Re-admitting a reserved name refreshes it without counting twice`` () =
    let held = [ reservation user "dev1" (start + TimeSpan.FromMinutes 1.0) ]
    let decision, kept = admitPure (Some 1) [] held "DEV1"

    Assert.Equal(Admit(1, start + lifetime), decision)
    Assert.Equal<Reservation list>([ reservation user "dev1" (start + lifetime) ], kept)

[<Fact>]
let ``Expired reservations no longer count`` () =
    let held =
        [ reservation user "old" start
          reservation user "older" (start - TimeSpan.FromSeconds 1.0)
          reservation otherUser "theirs" (start - TimeSpan.FromSeconds 1.0) ]

    let decision, kept = admitPure (Some 1) [] held "dev1"

    Assert.Equal(Admit(1, start + lifetime), decision)
    Assert.Equal<string list>([ "dev1" ], kept |> List.map _.VmName)

[<Fact>]
let ``A reservation is released once its VM exists`` () =
    let held = [ reservation user "dev1" (start + lifetime) ]

    Assert.Empty(Admission.prune start user [ "DEV1" ] held)
    Assert.Equal(1, Admission.used user [ "DEV1" ] held)

[<Fact>]
let ``Other users' reservations are neither counted nor pruned by this user's VMs`` () =
    let theirs = reservation otherUser "dev1" (start + lifetime)

    Assert.Equal<Reservation list>([ theirs ], Admission.prune start user [ "dev1" ] [ theirs ])
    Assert.Equal(0, Admission.used user [] [ theirs ])

    let decision, kept = admitPure (Some 1) [] [ theirs ] "dev1"

    Assert.Equal(Admit(1, start + lifetime), decision)
    Assert.Equal(2, kept.Length)

[<Fact>]
let ``Remaining never goes below zero`` () =
    Assert.Equal(None, Admission.remaining None 5)
    Assert.Equal(Some 2, Admission.remaining (Some 5) 3)
    Assert.Equal(Some 0, Admission.remaining (Some 2) 3)

type private Service =
    { Arm: FakeArm
      Time: FakeTimeProvider
      Limits: VmLimitService }

let private service (policy: (string * string) list) =
    let arm = FakeArm()
    arm.PolicyTags <- (Tags.Deployment, deploymentName) :: policy

    arm.Groups <-
        [ ArmJson.group userGroup (string user)
          ArmJson.group otherGroup (string otherUser)
          ArmJson.resource policyGroup [ Tags.Deployment, deploymentName; Tags.Owner, string user ]
          ArmJson.resource deploymentName [ Tags.Deployment, deploymentName; Tags.Owner, string user ] ]

    let time = FakeTimeProvider start

    { Arm = arm
      Time = time
      Limits = new VmLimitService(deployment, arm, time) }

let private admit (target: Service) name =
    target.Limits.AdmitAsync(caller, name, userGroup, cancel ())

let private limits (target: Service) =
    task {
        let! outcome = target.Limits.GetLimitsAsync(caller, cancel ())
        Assert.True outcome.IsSuccess
        return outcome.Limits
    }

[<Fact>]
let ``Limits report usage across the caller's resource groups`` () =
    task {
        let target = service [ Tags.VmLimit, "5" ]
        target.Arm.Groups <- ArmJson.group "tuxlet-alice2" (string user) :: target.Arm.Groups
        target.Arm.SetVms(userGroup, [ ArmJson.vm userGroup "dev1" ])
        target.Arm.SetVms("tuxlet-alice2", [ ArmJson.vm "tuxlet-alice2" "dev2" ])
        target.Arm.SetVms(otherGroup, [ ArmJson.vm otherGroup "bob1" ])

        let! result = limits target

        Assert.Equal("44444444-4444-4444-4444-444444444444", result.PrincipalId)
        Assert.Equal(subscription, result.SubscriptionId)
        Assert.Equal(Nullable 5, result.Limit)
        Assert.Equal(2, result.Used)
        Assert.Equal(Nullable 3, result.Remaining)
        Assert.Equal(2, result.ResourceGroups)
    }

[<Fact>]
let ``Unlimited callers have no limit or remaining count`` () =
    task {
        let target = service []
        target.Arm.SetVms(userGroup, [ ArmJson.vm userGroup "dev1" ])

        let! result = limits target

        Assert.False result.Limit.HasValue
        Assert.False result.Remaining.HasValue
        Assert.Equal(1, result.Used)
        Assert.Equal(1, result.ResourceGroups)
    }

[<Fact>]
let ``Policy and shared groups never count as the caller's`` () =
    task {
        let target = service []
        target.Arm.SetVms(policyGroup, [ ArmJson.vm policyGroup "core1" ])
        target.Arm.SetVms(deploymentName, [ ArmJson.vm deploymentName "net1" ])

        let! result = limits target

        Assert.Equal(0, result.Used)
        Assert.Equal(1, result.ResourceGroups)

        Assert.DoesNotContain(
            target.Arm.Gets,
            fun url -> url = ArmPaths.virtualMachines deployment policyGroup || url = ArmPaths.virtualMachines deployment deploymentName
        )
    }

[<Fact>]
let ``VM tags never change whose VM it is`` () =
    task {
        let target = service [ Tags.VmLimit, "5" ]

        target.Arm.SetVms(userGroup, [ ArmJson.vmWith userGroup "dev1" "Linux" [ Tags.Owner, string otherUser ] ])
        target.Arm.SetVms(otherGroup, [ ArmJson.vmWith otherGroup "bob1" "Linux" [ Tags.Owner, string user ] ])

        let! result = limits target

        Assert.Equal(1, result.Used)
        Assert.DoesNotContain(target.Arm.Gets, fun url -> url = ArmPaths.virtualMachines deployment otherGroup)
    }

[<Fact>]
let ``Admission reports the reservation`` () =
    task {
        let target = service [ Tags.VmLimit, "3" ]
        target.Arm.SetVms(userGroup, [ ArmJson.vm userGroup "dev1" ])

        let! outcome = admit target "dev2"

        Assert.Equal(AdmissionStatus.Admitted, outcome.Status)
        Assert.True outcome.IsAdmitted
        Assert.Null outcome.Message
        Assert.Null outcome.Denial
        Assert.Equal(caller.PrincipalId, outcome.PrincipalId)
        Assert.Equal("dev2", outcome.VmName)
        Assert.Equal(userGroup, outcome.ResourceGroup)
        Assert.Equal(Nullable 3, outcome.Limit)
        Assert.Equal(2, outcome.Used)
        Assert.Equal(Nullable 1, outcome.Remaining)
        Assert.Equal(Nullable(start + lifetime), outcome.ReservationExpiresAt)

        let! after = limits target
        Assert.Equal(2, after.Used)
    }

[<Fact>]
let ``Admission stops at the limit`` () =
    task {
        let target = service [ Tags.VmLimit, "2" ]
        target.Arm.SetVms(userGroup, [ ArmJson.vm userGroup "dev1" ])

        let! first = admit target "dev2"
        let! second = admit target "dev3"

        Assert.Equal(AdmissionStatus.Admitted, first.Status)
        Assert.Equal(AdmissionStatus.LimitReached, second.Status)
        Assert.Equal("VM limit reached.", second.Message)
        Assert.Equal(Nullable 2, second.Limit)
        Assert.Equal(2, second.Used)
        Assert.False second.ReservationExpiresAt.HasValue
    }

[<Fact>]
let ``A zero limit blocks every new VM`` () =
    task {
        let target = service [ Tags.VmLimit, "9"; Tags.vmLimitFor user, "0" ]

        let! outcome = admit target "dev1"

        Assert.Equal(AdmissionStatus.LimitReached, outcome.Status)
        Assert.Equal(0, outcome.Used)
    }

[<Fact>]
let ``Re-admitting the same name is idempotent`` () =
    task {
        let target = service [ Tags.VmLimit, "1" ]

        let! first = admit target "dev1"
        target.Time.Advance(TimeSpan.FromMinutes 10.0)
        let! again = admit target "DEV1"

        Assert.Equal(AdmissionStatus.Admitted, first.Status)
        Assert.Equal(AdmissionStatus.Admitted, again.Status)
        Assert.Equal(1, again.Used)
        Assert.Equal(Nullable 0, again.Remaining)
        Assert.Equal(Nullable(start + TimeSpan.FromMinutes 10.0 + lifetime), again.ReservationExpiresAt)

        target.Time.Advance(TimeSpan.FromMinutes 10.0)
        let! other = admit target "dev2"
        Assert.Equal(AdmissionStatus.LimitReached, other.Status)
    }

[<Fact>]
let ``Existing names are refused`` () =
    task {
        let target = service []
        target.Arm.SetVms(userGroup, [ ArmJson.vm userGroup "Dev1" ])

        let! outcome = admit target "dev1"

        Assert.Equal(AdmissionStatus.VmExists, outcome.Status)
        Assert.Equal("VM already exists.", outcome.Message)
        Assert.Equal(1, outcome.Used)
    }

[<Fact>]
let ``Reservations expire after fifteen minutes`` () =
    task {
        let target = service [ Tags.VmLimit, "1" ]

        let! _ = admit target "dev1"
        target.Time.Advance(lifetime - TimeSpan.FromSeconds 1.0)
        let! blocked = admit target "dev2"
        target.Time.Advance(TimeSpan.FromSeconds 1.0)
        let! freed = admit target "dev2"
        let! usage = limits target

        Assert.Equal(AdmissionStatus.LimitReached, blocked.Status)
        Assert.Equal(AdmissionStatus.Admitted, freed.Status)
        Assert.Equal(1, usage.Used)
    }

[<Fact>]
let ``A reservation is released once its VM appears`` () =
    task {
        let target = service [ Tags.VmLimit, "2" ]

        let! _ = admit target "dev1"
        target.Arm.SetVms(userGroup, [ ArmJson.vm userGroup "dev1" ])
        let! appeared = limits target
        Assert.Equal(1, appeared.Used)

        target.Arm.SetVms(userGroup, [])
        let! deleted = limits target
        Assert.Equal(0, deleted.Used)

        let! exists = admit target "dev2"
        Assert.Equal(1, exists.Used)
    }

[<Fact>]
let ``The resource group must be the caller's`` () =
    task {
        let target = service []

        for group in [ otherGroup; policyGroup; deploymentName; "tuxlet-unknown" ] do
            let! outcome = target.Limits.AdmitAsync(caller, "dev1", group, cancel ())

            Assert.Equal(AdmissionStatus.ResourceGroupNotOwned, outcome.Status)
            Assert.False outcome.IsAdmitted

            Assert.Equal(
                "Resource group is not visible to the administration API as yours; an administrator must re-run onboarding.",
                outcome.Message
            )

        let! shouted = target.Limits.AdmitAsync(caller, "dev1", userGroup.ToUpperInvariant(), cancel ())
        Assert.Equal(AdmissionStatus.Admitted, shouted.Status)
    }

[<Fact>]
let ``A group the service cannot see is not the caller's`` () =
    task {
        let target = service []
        target.Arm.Groups <- []

        let! outcome = admit target "dev1"
        let! usage = limits target

        Assert.Equal(AdmissionStatus.ResourceGroupNotOwned, outcome.Status)
        Assert.Equal(0, usage.ResourceGroups)
    }

[<Theory>]
[<InlineData("")>]
[<InlineData("-dev")>]
[<InlineData("_dev")>]
[<InlineData("dev.1")>]
[<InlineData("dev 1")>]
[<InlineData("dév")>]
[<InlineData("dev/1")>]
[<InlineData("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")>]
let ``Invalid VM names are refused before Azure is asked`` (name: string) =
    task {
        let target = service []

        let! outcome = admit target name

        Assert.Equal(AdmissionStatus.InvalidVmName, outcome.Status)
        Assert.Equal("Invalid VM name.", outcome.Message)
        Assert.Empty target.Arm.Gets
    }

[<Theory>]
[<InlineData("a")>]
[<InlineData("9")>]
[<InlineData("Dev-1_x")>]
[<InlineData("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")>]
let ``Names the CLI accepts are valid`` (name: string) = Assert.True(ResourceNames.isValidVmName name)

[<Theory>]
[<InlineData(null)>]
[<InlineData("")>]
[<InlineData("rg.")>]
[<InlineData("rg/x")>]
[<InlineData("rg x")>]
let ``Invalid resource group names are refused before Azure is asked`` (group: string) =
    task {
        let target = service []

        let! outcome = target.Limits.AdmitAsync(caller, "dev1", group, cancel ())

        Assert.Equal(AdmissionStatus.InvalidResourceGroup, outcome.Status)
        Assert.Empty target.Arm.Gets
    }

[<Fact>]
let ``Unreadable policy fails closed`` () =
    task {
        let target = service [ Tags.VmLimit, "5" ]
        let policy = ArmPaths.policyGroup deployment
        target.Arm.Intercept <- fun url _ -> if url = policy then Some ArmResponse.Unreachable else None

        let! outcome = admit target "dev1"
        let! usage = target.Limits.GetLimitsAsync(caller, cancel ())

        Assert.Equal(AdmissionStatus.Unavailable, outcome.Status)
        Assert.Equal(503, outcome.Denial.StatusCode)
        Assert.Equal("policy-unavailable", outcome.Denial.Reason)
        Assert.False usage.IsSuccess
        Assert.Equal(503, usage.Denial.StatusCode)
    }

[<Fact>]
let ``An invalid limit fails closed`` () =
    task {
        let target = service [ Tags.VmLimit, "lots" ]

        let! outcome = admit target "dev1"
        let! usage = target.Limits.GetLimitsAsync(caller, cancel ())

        Assert.Equal(AdmissionStatus.Unavailable, outcome.Status)
        Assert.Equal("invalid-vm-limit", outcome.Denial.Reason)
        Assert.Equal("invalid-vm-limit", usage.Denial.Reason)
    }

[<Fact>]
let ``Policy from another deployment fails closed`` () =
    task {
        let target = service []
        target.Arm.PolicyTags <- [ Tags.Deployment, "tuxlet-other" ]

        let! outcome = admit target "dev1"

        Assert.Equal(AdmissionStatus.Unavailable, outcome.Status)
        Assert.Equal("deployment-mismatch", outcome.Denial.Reason)
    }

[<Fact>]
let ``Unreadable inventory fails closed`` () =
    task {
        let target = service [ Tags.VmLimit, "5" ]
        let vms = ArmPaths.virtualMachines deployment userGroup
        target.Arm.Intercept <- fun url _ -> if url = vms then Some(ArmResponse.Of(403, "{}")) else None

        let! outcome = admit target "dev1"
        let! usage = target.Limits.GetLimitsAsync(caller, cancel ())

        Assert.Equal(AdmissionStatus.Unavailable, outcome.Status)
        Assert.Equal("inventory-unavailable", outcome.Denial.Reason)
        Assert.False outcome.Remaining.HasValue
        Assert.Equal("inventory-unavailable", usage.Denial.Reason)

        target.Arm.Intercept <- fun _ _ -> None
        let! recovered = admit target "dev1"
        Assert.Equal(1, recovered.Used)
    }

[<Fact>]
let ``Admissions are serialized`` () =
    task {
        let target = service [ Tags.VmLimit, "1" ]
        let policy = ArmPaths.policyGroup deployment
        let release = TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously)
        let held = ref false

        target.Arm.BeforeGet <-
            fun url ->
                if url = policy && not held.Value then
                    held.Value <- true
                    release.Task
                else
                    Task.CompletedTask

        let first = admit target "dev1"
        let second = admit target "dev2"

        Assert.False first.IsCompleted
        Assert.False second.IsCompleted
        Assert.Equal<string list>([ policy ], target.Arm.Gets)

        release.SetResult()
        let! results = Task.WhenAll(first, second)

        Assert.Equal<AdmissionStatus list>(
            [ AdmissionStatus.Admitted; AdmissionStatus.LimitReached ],
            results |> Array.map _.Status |> List.ofArray
        )
    }

[<Fact>]
let ``Different users have separate allowances`` () =
    task {
        let target = service [ Tags.VmLimit, "1" ]

        let! mine = admit target "dev1"
        let! theirs = target.Limits.AdmitAsync(otherCaller, "dev1", otherGroup, cancel ())
        let! usage = limits target

        Assert.Equal(AdmissionStatus.Admitted, mine.Status)
        Assert.Equal(AdmissionStatus.Admitted, theirs.Status)
        Assert.Equal(1, usage.Used)
    }