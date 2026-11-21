module Tuxlet.Admin.Core.Test.Small.MaintenanceTests

open System
open System.Collections.Concurrent
open System.Text.Json
open System.Threading
open System.Threading.Tasks
open Microsoft.Extensions.Time.Testing
open Xunit
open Tuxlet.Admin
open Tuxlet.Admin.Core.Test.Small.Fixtures

let private hours (count: float) = TimeSpan.FromHours count

[<Fact>]
let ``The script only refreshes package indexes`` () =
    Assert.Equal(
        "#!/bin/sh\nset -eu\nexport DEBIAN_FRONTEND=noninteractive\napt-get -o DPkg::Lock::Timeout=600 update\n",
        AptUpdate.Script
    )

    Assert.DoesNotContain("upgrade", AptUpdate.Script)

[<Fact>]
let ``Nothing is due while maintenance is off`` () =
    for policy in [ AptUpdateDisabled; AptUpdateMisconfigured ] do
        Assert.False(AptUpdate.isDue policy None start)
        Assert.False(AptUpdate.isDue policy (Some(start - hours 1000.0)) start)
        Assert.Equal(None, AptUpdate.nextRunAt policy None start)
        Assert.Equal(None, AptUpdate.nextRunAt policy (Some start) start)

[<Fact>]
let ``The first run is due immediately`` () =
    Assert.True(AptUpdate.isDue (AptUpdateEvery 24) None start)
    Assert.Equal(Some start, AptUpdate.nextRunAt (AptUpdateEvery 24) None start)

[<Fact>]
let ``Later runs wait for the interval since the last start`` () =
    let last = Some start
    let policy = AptUpdateEvery 6

    Assert.False(AptUpdate.isDue policy last (start + hours 6.0 - TimeSpan.FromTicks 1L))
    Assert.True(AptUpdate.isDue policy last (start + hours 6.0))
    Assert.Equal(Some(start + hours 6.0), AptUpdate.nextRunAt policy last (start + hours 1.0))
    Assert.Equal(Some(start + hours 9.0), AptUpdate.nextRunAt policy last (start + hours 9.0))

[<Fact>]
let ``Changing the interval applies to the next decision`` () =
    let last = Some start

    Assert.False(AptUpdate.isDue (AptUpdateEvery 24) last (start + hours 2.0))
    Assert.True(AptUpdate.isDue (AptUpdateEvery 1) last (start + hours 2.0))

[<Theory>]
[<InlineData("running", true)>]
[<InlineData("Running", true)>]
[<InlineData("stopped", false)>]
[<InlineData("deallocated", false)>]
[<InlineData("starting", false)>]
let ``Only the running power state counts as running`` (state: string, expected: bool) =
    Assert.Equal(Some expected, AptUpdate.isRunning (ArmJson.instanceView state))

[<Fact>]
let ``Instance views without statuses are not running and garbage is unreadable`` () =
    Assert.Equal(Some false, AptUpdate.isRunning """{"properties":{}}""")
    Assert.Equal(Some false, AptUpdate.isRunning """{"properties":{"instanceView":{"statuses":[{"code":5}]}}}""")
    Assert.Equal(None, AptUpdate.isRunning "not json")
    Assert.Equal(None, AptUpdate.isRunning "[]")

[<Fact>]
let ``The run command body is fixed apart from location and run ID`` () =
    let runId = Guid.Parse "77777777-7777-7777-7777-777777777777"

    use document = JsonDocument.Parse(AptUpdate.runCommandBody deployment "westeurope" runId)
    let root = document.RootElement
    let properties = root.GetProperty "properties"
    let parameter = properties.GetProperty("parameters").Item 0

    Assert.Equal("westeurope", root.GetProperty("location").GetString())
    Assert.Equal(deploymentName, root.GetProperty("tags").GetProperty(Tags.Deployment).GetString())
    Assert.Equal(AptUpdate.Script, properties.GetProperty("source").GetProperty("script").GetString())
    Assert.Equal(1, properties.GetProperty("source").EnumerateObject() |> Seq.length)
    Assert.Equal(1, properties.GetProperty("parameters").GetArrayLength())
    Assert.Equal("TUXLET_MAINTENANCE_RUN", parameter.GetProperty("name").GetString())
    Assert.Equal("77777777-7777-7777-7777-777777777777", parameter.GetProperty("value").GetString())
    Assert.False(properties.GetProperty("asyncExecution").GetBoolean())
    Assert.Equal(1800, properties.GetProperty("timeoutInSeconds").GetInt32())
    Assert.False(properties.GetProperty("treatFailureAsDeploymentFailure").GetBoolean())

    Assert.Equal<string list>(
        [ "source"; "parameters"; "asyncExecution"; "timeoutInSeconds"; "treatFailureAsDeploymentFailure" ],
        [ for property in properties.EnumerateObject() -> property.Name ]
    )

let private runId = Guid.Parse "77777777-7777-7777-7777-777777777777"
let private current = string runId

[<Fact>]
let ``Success requires the Succeeded state and exit code zero`` () =
    Assert.Equal(
        Finished("Succeeded", Some 0, true),
        AptUpdate.classify runId (ArmJson.runCommand current "Succeeded" "Succeeded" (Some 0))
    )

    Assert.Equal(
        Finished("Succeeded", Some 100, false),
        AptUpdate.classify runId (ArmJson.runCommand current "Succeeded" "Succeeded" (Some 100))
    )

    Assert.Equal(
        Finished("Succeeded", None, false),
        AptUpdate.classify runId (ArmJson.runCommand current "Succeeded" "Succeeded" None)
    )

    Assert.Equal(
        Finished("Failed", Some 0, false),
        AptUpdate.classify runId (ArmJson.runCommand current "Failed" "Failed" (Some 0))
    )

    Assert.Equal(
        Finished("TimedOut", None, false),
        AptUpdate.classify runId (ArmJson.runCommand current "Succeeded" "TimedOut" None)
    )

[<Theory>]
[<InlineData("Updating", "Running")>]
[<InlineData("Succeeded", "Running")>]
[<InlineData("Succeeded", "Pending")>]
[<InlineData("Creating", "Succeeded")>]
[<InlineData("Failed", "Unknown")>]
let ``Runs keep polling until provisioning and execution are both terminal`` (provisioning: string, execution: string) =
    Assert.Equal(InProgress, AptUpdate.classify runId (ArmJson.runCommand current provisioning execution (Some 0)))

[<Fact>]
let ``A status that still shows an earlier run keeps polling`` () =
    let earlier = ArmJson.runCommand "88888888-8888-8888-8888-888888888888" "Succeeded" "Succeeded" (Some 0)

    Assert.Equal(InProgress, AptUpdate.classify runId earlier)

[<Theory>]
[<InlineData("")>]
[<InlineData("not json")>]
[<InlineData("{}")>]
[<InlineData("""{"properties":"x"}""")>]
let ``Unparseable statuses are unreadable`` (body: string) =
    Assert.Equal(Unreadable, AptUpdate.classify runId body)

[<Fact>]
let ``Throttling, server errors, and no answer are transient`` () =
    Assert.Equal<bool list>(
        [ true; true; true; true; false; false; false ],
        [ 0; 429; 500; 503; 400; 403; 404 ] |> List.map AptUpdate.isTransient
    )

/// A deployment with VMs whose power state and run command behavior each test controls.
type private Rig(policy: (string * string) list) =
    let arm = FakeArm()
    let time = FakeTimeProvider start
    let powerStates = ConcurrentDictionary<string, string>()
    let runs = ConcurrentDictionary<string, string>()
    let polls = ConcurrentDictionary<string, int>()
    let vms = ConcurrentDictionary<string, string list>()
    let delay = ref (fun (_: TimeSpan) (_: CancellationToken) -> Task.CompletedTask)
    let onPut = ref (fun (_: string) -> ArmResponse.Of(201, "{}"))

    let onStatus =
        ref (fun (_: string) (run: string) (_: int) ->
            ArmResponse.Of(200, ArmJson.runCommand run "Succeeded" "Succeeded" (Some 0)))

    let statusSuffix =
        "/runCommands/" + AptUpdate.RunCommandName + "?api-version=2024-07-01&$expand=instanceView"

    let runIdOf (body: string) =
        use document = JsonDocument.Parse body

        let parameters = document.RootElement.GetProperty("properties").GetProperty("parameters")
        parameters[0].GetProperty("value").GetString()

    let answer (url: string) (body: string option) =
        match body with
        | Some put ->
            let vmPath = url.Substring(0, url.IndexOf("/runCommands/", StringComparison.Ordinal))
            runs[vmPath] <- runIdOf put
            Some(onPut.Value vmPath)
        | None when url.EndsWith(statusSuffix, StringComparison.Ordinal) ->
            let vmPath = url.Substring(0, url.Length - statusSuffix.Length)
            let poll = polls.AddOrUpdate(vmPath, 1, fun _ count -> count + 1)
            Some(onStatus.Value vmPath runs[vmPath] poll)
        | None ->
            match powerStates.TryGetValue url with
            | true, "missing" -> Some(ArmResponse.Of(404, "{}"))
            | true, "broken" -> Some(ArmResponse.Of(500, ""))
            | true, state -> Some(ArmResponse.Of(200, ArmJson.instanceView state))
            | false, _ -> None

    let service =
        new AptMaintenanceService(
            deployment,
            arm,
            time,
            Func<TimeSpan, CancellationToken, Task>(fun span token -> delay.Value span token)
        )

    do
        arm.PolicyTags <- (Tags.Deployment, deploymentName) :: policy
        arm.Groups <- [ ArmJson.group userGroup (string user); ArmJson.group otherGroup (string otherUser) ]
        arm.Intercept <- answer

    new(intervalHours: string) = Rig [ Tags.AptUpdateHours, intervalHours ]

    member _.Arm = arm
    member _.Time = time
    member _.Service = service

    member _.Delay
        with set value = delay.Value <- value

    member _.OnPut
        with set value = onPut.Value <- value

    member _.OnStatus
        with set value = onStatus.Value <- value

    member _.Polls(vmPath: string) =
        match polls.TryGetValue vmPath with
        | true, count -> count
        | false, _ -> 0

    /// Adds a VM; the power state "missing" answers 404 and "broken" answers 500.
    member _.Add(group: string, name: string, powerState: string, ?osType: string) =
        let entry = ArmJson.vmWith group name (defaultArg osType "Linux") []
        let listed = vms.AddOrUpdate(group, [ entry ], fun _ existing -> existing @ [ entry ])
        arm.SetVms(group, listed)
        powerStates[ArmPaths.instanceView (ArmJson.vmId group name)] <- powerState
        ArmJson.vmId group name

    member _.RunIds = arm.Puts |> List.map (snd >> runIdOf)

    member this.RunAsync() = this.Service.RunOnceAsync(cancel ())

let private resultFor (tick: MaintenanceTick) (vmPath: string) =
    tick.Vms |> Array.find (fun vm -> vm.ResourceId = vmPath)

let private counts (summary: AptRunSummary) =
    summary.Targeted, summary.Succeeded, summary.Failed, summary.Skipped

[<Fact>]
let ``Only running Linux VMs are updated and nothing is started`` () =
    task {
        let rig = Rig "24"
        let dev1 = rig.Add(userGroup, "dev1", "running")
        let dev2 = rig.Add(userGroup, "dev2", "stopped")
        let win = rig.Add(userGroup, "win1", "running", "Windows")
        let bob1 = rig.Add(otherGroup, "bob1", "running")
        let bob2 = rig.Add(otherGroup, "bob2", "deallocated")

        let! tick = rig.RunAsync()

        Assert.Equal(MaintenanceTickStatus.Completed, tick.Status)
        Assert.Equal((4, 2, 0, 2), counts tick.Summary)
        Assert.Equal(start, tick.Summary.StartedAt)
        Assert.Equal(VmRunOutcome.Succeeded, (resultFor tick dev1).Outcome)
        Assert.Equal(Nullable 0, (resultFor tick dev1).ExitCode)
        Assert.Equal(VmRunOutcome.Succeeded, (resultFor tick bob1).Outcome)
        Assert.Equal("not-running", (resultFor tick dev2).State)
        Assert.Equal(VmRunOutcome.Skipped, (resultFor tick bob2).Outcome)
        Assert.DoesNotContain(tick.Vms, fun vm -> vm.ResourceId = win)
        Assert.DoesNotContain(rig.Arm.Gets, fun url -> url.StartsWith(win, StringComparison.Ordinal))

        let putUrls = rig.Arm.Puts |> List.map fst |> List.sort

        Assert.Equal<string list>(
            [ ArmPaths.runCommand bob1 AptUpdate.RunCommandName; ArmPaths.runCommand dev1 AptUpdate.RunCommandName ]
            |> List.sort,
            putUrls
        )
    }

[<Fact>]
let ``Policy and shared groups are never maintained`` () =
    task {
        let rig = Rig "24"
        rig.Arm.Groups <-
            [ ArmJson.resource policyGroup [ Tags.Deployment, deploymentName ]
              ArmJson.resource deploymentName [ Tags.Deployment, deploymentName ]
              ArmJson.resource "tuxlet-foreign" [ Tags.Deployment, "tuxlet-other" ]
              ArmJson.resource "tuxlet-unowned" [ Tags.Deployment, deploymentName ] ]

        rig.Add(policyGroup, "core1", "running") |> ignore
        rig.Add(deploymentName, "net1", "running") |> ignore
        rig.Add("tuxlet-foreign", "x1", "running") |> ignore
        let unowned = rig.Add("tuxlet-unowned", "dev1", "running")

        let! tick = rig.RunAsync()

        Assert.Equal((1, 1, 0, 0), counts tick.Summary)
        Assert.Equal<string list>([ ArmPaths.runCommand unowned AptUpdate.RunCommandName ], rig.Arm.Puts |> List.map fst)
    }

[<Fact>]
let ``Every VM gets the constant script and each run a fresh run ID`` () =
    task {
        let rig = Rig "24"
        rig.Add(userGroup, "dev1", "running") |> ignore
        rig.Add(otherGroup, "bob1", "running") |> ignore

        let! _ = rig.RunAsync()
        rig.Time.Advance(hours 24.0)
        let! second = rig.RunAsync()

        Assert.Equal(MaintenanceTickStatus.Completed, second.Status)
        Assert.Equal(4, rig.Arm.Puts.Length)

        for _, body in rig.Arm.Puts do
            use document = JsonDocument.Parse body
            let properties = document.RootElement.GetProperty "properties"

            Assert.Equal(AptUpdate.Script, properties.GetProperty("source").GetProperty("script").GetString())
            Assert.Equal("westeurope", document.RootElement.GetProperty("location").GetString())

        let ids = rig.RunIds
        Assert.All(ids, fun id -> Assert.True(fst (Guid.TryParseExact(id, "D"))))
        Assert.Equal(2, ids |> List.distinct |> List.length)
        Assert.Equal(ids[0], ids[1])
        Assert.Equal(ids[2], ids[3])
    }

[<Fact>]
let ``At most four VMs are updated at once`` () =
    task {
        let rig = Rig "24"
        let views = [ for index in 1..10 -> ArmPaths.instanceView (rig.Add(userGroup, $"dev{index}", "running")) ]
        let sync = obj ()
        let active = ref 0
        let peak = ref 0
        let fourArrived = TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously)

        rig.Arm.BeforeGet <-
            fun url ->
                if List.contains url views then
                    task {
                        lock sync (fun () ->
                            active.Value <- active.Value + 1
                            peak.Value <- max peak.Value active.Value

                            if active.Value = AptUpdate.MaxConcurrentVms then
                                fourArrived.TrySetResult() |> ignore)

                        do! fourArrived.Task.WaitAsync(TimeSpan.FromSeconds 10.0)
                        do! Task.Delay(TimeSpan.FromMilliseconds 20.0)
                        lock sync (fun () -> active.Value <- active.Value - 1)
                    }
                else
                    Task.CompletedTask

        let! tick = rig.RunAsync()

        Assert.Equal((10, 10, 0, 0), counts tick.Summary)
        Assert.Equal(4, peak.Value)
    }

[<Fact>]
let ``One VM's failure never stops the others`` () =
    task {
        let rig = Rig "24"
        let throws = rig.Add(userGroup, "throws", "running")
        let rejected = rig.Add(userGroup, "rejected", "running")
        let failed = rig.Add(userGroup, "failed", "running")
        let exit100 = rig.Add(userGroup, "exit100", "running")
        let broken = rig.Add(userGroup, "broken", "broken")
        let missing = rig.Add(userGroup, "missing", "missing")
        let good = rig.Add(otherGroup, "good", "running")

        rig.OnPut <-
            fun vmPath ->
                if vmPath = throws then invalidOp "boom"
                elif vmPath = rejected then ArmResponse.Of(409, "{}")
                else ArmResponse.Of(200, "{}")

        rig.OnStatus <-
            fun vmPath run _ ->
                if vmPath = failed then
                    ArmResponse.Of(200, ArmJson.runCommand run "Succeeded" "Failed" (Some 1))
                elif vmPath = exit100 then
                    ArmResponse.Of(200, ArmJson.runCommand run "Succeeded" "Succeeded" (Some 100))
                else
                    ArmResponse.Of(200, ArmJson.runCommand run "Succeeded" "Succeeded" (Some 0))

        let! tick = rig.RunAsync()

        Assert.Equal(MaintenanceTickStatus.Completed, tick.Status)
        Assert.Equal((7, 1, 5, 1), counts tick.Summary)
        Assert.Equal("error", (resultFor tick throws).State)
        Assert.Equal("run-command-rejected", (resultFor tick rejected).State)
        Assert.Equal(("Failed", Nullable 1), ((resultFor tick failed).State, (resultFor tick failed).ExitCode))
        Assert.Equal(VmRunOutcome.Failed, (resultFor tick exit100).Outcome)
        Assert.Equal(Nullable 100, (resultFor tick exit100).ExitCode)
        Assert.Equal("instance-view-unavailable", (resultFor tick broken).State)
        Assert.Equal(("not-found", VmRunOutcome.Skipped), ((resultFor tick missing).State, (resultFor tick missing).Outcome))
        Assert.Equal(VmRunOutcome.Succeeded, (resultFor tick good).Outcome)
    }

[<Fact>]
let ``VMs with untrusted IDs are never touched`` () =
    task {
        let rig = Rig "24"
        let foreign = ArmJson.vmId otherGroup "dev1"

        rig.Arm.SetVms(
            userGroup,
            [ """{"id":""" + JsonSerializer.Serialize foreign + ""","name":"dev1","location":"westeurope","properties":{"storageProfile":{"osDisk":{"osType":"Linux"}}}}""" ]
        )

        let! tick = rig.RunAsync()

        Assert.Equal((1, 0, 1, 0), counts tick.Summary)
        Assert.Equal("invalid-resource-id", tick.Vms[0].State)
        Assert.DoesNotContain(rig.Arm.Gets, fun url -> url.StartsWith(foreign, StringComparison.Ordinal))
        Assert.Empty rig.Arm.Puts
    }

[<Fact>]
let ``Transient status errors are retried and stale runs keep polling`` () =
    task {
        let rig = Rig "24"
        let dev1 = rig.Add(userGroup, "dev1", "running")
        let delays = ConcurrentQueue<TimeSpan>()

        rig.Delay <-
            fun span _ ->
                delays.Enqueue span
                Task.CompletedTask

        rig.OnStatus <-
            fun _ run poll ->
                match poll with
                | 1 -> ArmResponse.Unreachable
                | 2 -> ArmResponse.Of(429, "")
                | 3 -> ArmResponse.Of(200, ArmJson.runCommand "88888888-8888-8888-8888-888888888888" "Succeeded" "Succeeded" (Some 0))
                | 4 -> ArmResponse.Of(200, ArmJson.runCommand run "Updating" "Running" None)
                | _ -> ArmResponse.Of(200, ArmJson.runCommand run "Succeeded" "Succeeded" (Some 0))

        let! tick = rig.RunAsync()

        Assert.Equal(VmRunOutcome.Succeeded, (resultFor tick dev1).Outcome)
        Assert.Equal(5, rig.Polls dev1)
        Assert.All(delays, fun span -> Assert.Equal(TimeSpan.FromSeconds 15.0, span))
    }

[<Fact>]
let ``A permanent status error fails the VM`` () =
    task {
        let rig = Rig "24"
        let dev1 = rig.Add(userGroup, "dev1", "running")
        rig.OnStatus <- fun _ _ _ -> ArmResponse.Of(403, "{}")

        let! tick = rig.RunAsync()

        Assert.Equal("status-unavailable", (resultFor tick dev1).State)
        Assert.Equal(1, rig.Polls dev1)
    }

[<Fact>]
let ``Runs that never finish time out after thirty-five minutes`` () =
    task {
        let rig = Rig "24"
        let dev1 = rig.Add(userGroup, "dev1", "running")

        rig.Delay <-
            fun span _ ->
                rig.Time.Advance span
                Task.CompletedTask

        rig.OnStatus <- fun _ run _ -> ArmResponse.Of(200, ArmJson.runCommand run "Updating" "Running" None)

        let! tick = rig.RunAsync()

        Assert.Equal((1, 0, 1, 0), counts tick.Summary)
        Assert.Equal("timed-out", (resultFor tick dev1).State)
        Assert.Equal(140, rig.Polls dev1)
        Assert.Equal(start + TimeSpan.FromMinutes 35.0, tick.Summary.CompletedAt)
    }

[<Fact>]
let ``Runs repeat only after the interval`` () =
    task {
        let rig = Rig "6"
        rig.Add(userGroup, "dev1", "running") |> ignore

        let! first = rig.RunAsync()
        let! early = rig.RunAsync()
        rig.Time.Advance(hours 6.0 - TimeSpan.FromSeconds 1.0)
        let! almost = rig.RunAsync()
        rig.Time.Advance(TimeSpan.FromSeconds 1.0)
        let! due = rig.RunAsync()

        Assert.Equal<MaintenanceTickStatus list>(
            [ MaintenanceTickStatus.Completed
              MaintenanceTickStatus.NotDue
              MaintenanceTickStatus.NotDue
              MaintenanceTickStatus.Completed ],
            [ first.Status; early.Status; almost.Status; due.Status ]
        )

        Assert.Equal(2, rig.Arm.Puts.Length)
    }

[<Fact>]
let ``Maintenance is off without the tag and reads no inventory`` () =
    task {
        let rig = Rig []
        rig.Add(userGroup, "dev1", "running") |> ignore

        let! tick = rig.RunAsync()
        let! status = rig.Service.GetStatusAsync(cancel ())

        Assert.Equal(MaintenanceTickStatus.Disabled, tick.Status)
        Assert.Null tick.Reason
        Assert.Equal<string list>([ ArmPaths.policyGroup deployment; ArmPaths.policyGroup deployment ], rig.Arm.Gets)
        Assert.False status.Status.Enabled
        Assert.Null status.Status.PolicyError
        Assert.False status.Status.NextRunAt.HasValue
        Assert.False status.Status.IntervalHours.HasValue
    }

[<Theory>]
[<InlineData("0")>]
[<InlineData("721")>]
[<InlineData("weekly")>]
let ``An invalid interval disables maintenance and is reported`` (bad: string) =
    task {
        let rig = Rig bad
        rig.Add(userGroup, "dev1", "running") |> ignore

        let! tick = rig.RunAsync()
        let! status = rig.Service.GetStatusAsync(cancel ())

        Assert.Equal(MaintenanceTickStatus.Disabled, tick.Status)
        Assert.Equal("invalid-apt-update-hours", tick.Reason)
        Assert.Empty rig.Arm.Puts
        Assert.True status.IsSuccess
        Assert.False status.Status.Enabled
        Assert.Equal(Policy.InvalidAptUpdateMessage, status.Status.PolicyError)
        Assert.False status.Status.NextRunAt.HasValue
    }

[<Fact>]
let ``Disabling maintenance stops further runs`` () =
    task {
        let rig = Rig "1"
        rig.Add(userGroup, "dev1", "running") |> ignore

        let! _ = rig.RunAsync()
        rig.Arm.PolicyTags <- [ Tags.Deployment, deploymentName ]
        rig.Time.Advance(hours 2.0)
        let! tick = rig.RunAsync()

        Assert.Equal(MaintenanceTickStatus.Disabled, tick.Status)
        Assert.Equal(1, rig.Arm.Puts.Length)
    }

[<Fact>]
let ``Unreadable policy skips the run and fails the status closed`` () =
    task {
        let rig = Rig "24"
        rig.Add(userGroup, "dev1", "running") |> ignore
        rig.Arm.PolicyTags <- [ Tags.Deployment, "tuxlet-other"; Tags.AptUpdateHours, "24" ]

        let! tick = rig.RunAsync()
        let! status = rig.Service.GetStatusAsync(cancel ())

        Assert.Equal(MaintenanceTickStatus.PolicyFailed, tick.Status)
        Assert.Equal("deployment-mismatch", tick.Reason)
        Assert.Empty rig.Arm.Puts
        Assert.False status.IsSuccess
        Assert.Equal(503, status.Denial.StatusCode)
    }

[<Fact>]
let ``An inventory failure does not count as a run`` () =
    task {
        let rig = Rig "24"
        rig.Add(userGroup, "dev1", "running") |> ignore
        let groups = ArmPaths.tuxletGroups deployment
        let failing = ref true

        rig.Arm.BeforeGet <-
            fun url ->
                if url = groups && failing.Value then
                    failing.Value <- false
                    rig.Arm.Groups <- [ "not-json" ]
                    Task.CompletedTask
                else
                    Task.CompletedTask

        let! failed = rig.RunAsync()
        let! status = rig.Service.GetStatusAsync(cancel ())
        rig.Arm.Groups <- [ ArmJson.group userGroup (string user) ]
        let! retried = rig.RunAsync()

        Assert.Equal(MaintenanceTickStatus.InventoryFailed, failed.Status)
        Assert.Equal("malformed-inventory", failed.Reason)
        Assert.Null status.Status.LastRun
        Assert.Equal(Nullable start, status.Status.NextRunAt)
        Assert.Equal(MaintenanceTickStatus.Completed, retried.Status)
    }

[<Fact>]
let ``Runs never overlap and report progress`` () =
    task {
        let rig = Rig "24"
        let dev1 = rig.Add(userGroup, "dev1", "running")
        let view = ArmPaths.instanceView dev1
        let release = TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously)
        let entered = TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously)

        rig.Arm.BeforeGet <-
            fun url ->
                if url = view then
                    entered.TrySetResult() |> ignore
                    release.Task
                else
                    Task.CompletedTask

        let first = rig.RunAsync()
        do! entered.Task.WaitAsync(TimeSpan.FromSeconds 10.0)

        let! overlapping = rig.RunAsync()
        let! during = rig.Service.GetStatusAsync(cancel ())

        release.SetResult()
        let! finished = first
        let! after = rig.Service.GetStatusAsync(cancel ())

        Assert.Equal(MaintenanceTickStatus.AlreadyRunning, overlapping.Status)
        Assert.True during.Status.Running
        Assert.Null during.Status.LastRun
        Assert.Equal(MaintenanceTickStatus.Completed, finished.Status)
        Assert.False after.Status.Running
    }

[<Fact>]
let ``Status reports the schedule and aggregate counts only`` () =
    task {
        let rig = Rig "12"
        rig.Add(userGroup, "dev1", "running") |> ignore
        rig.Add(otherGroup, "bob1", "stopped") |> ignore

        let! before = rig.Service.GetStatusAsync(cancel ())
        rig.Time.Advance(TimeSpan.FromMinutes 1.0)
        let! _ = rig.RunAsync()
        rig.Time.Advance(hours 1.0)
        let! after = rig.Service.GetStatusAsync(cancel ())

        Assert.True before.Status.Enabled
        Assert.Equal(Nullable 12, before.Status.IntervalHours)
        Assert.Null before.Status.LastRun
        Assert.Equal(Nullable start, before.Status.NextRunAt)

        let ran = start + TimeSpan.FromMinutes 1.0
        let last = after.Status.LastRun

        Assert.Equal(ran, last.StartedAt)
        Assert.Equal(ran, last.CompletedAt)
        Assert.Equal((2, 1, 0, 1), counts last)
        Assert.Equal(Nullable(ran + hours 12.0), after.Status.NextRunAt)
        Assert.False after.Status.Running
    }

[<Fact>]
let ``Shutdown cancellation stops the run`` () =
    task {
        let rig = Rig "24"
        rig.Add(userGroup, "dev1", "running") |> ignore
        use cancellation = new CancellationTokenSource()

        rig.Delay <-
            fun _ token ->
                cancellation.Cancel()
                Task.Delay(Timeout.InfiniteTimeSpan, token)

        let run = rig.Service.RunOnceAsync(cancellation.Token)

        let! error = Assert.ThrowsAnyAsync<OperationCanceledException>(fun () -> run :> Task)
        Assert.NotNull error

        let! status = rig.Service.GetStatusAsync(cancel ())
        Assert.False status.Status.Running
    }