namespace Tuxlet.Admin

open System
open System.IO
open System.Text
open System.Text.Json
open System.Threading
open System.Threading.Tasks

/// Where a run command stands after one poll.
type RunCommandState =
    /// Still provisioning or executing, or still showing an earlier run.
    | InProgress
    /// Both provisioning and execution reached a terminal state.
    | Finished of executionState: string * exitCode: int option * succeeded: bool
    | Unreadable

/// How one VM fared in a maintenance run.
type VmRunOutcome =
    | Succeeded = 0
    | Failed = 1
    | Skipped = 2

/// One VM's result, for operator logs only; it is never returned to API callers.
type VmRunResult =
    {
        ResourceId: string
        Outcome: VmRunOutcome
        /// Execution state, or a fixed label explaining a skip or failure.
        State: string
        ExitCode: Nullable<int>
    }

/// Scheduled package index refreshes on running Linux VMs, using a resource-scoped Managed Run Command.
[<RequireQualifiedAccess>]
module AptUpdate =
    /// The only script ever run. It refreshes package indexes and never upgrades packages.
    [<Literal>]
    let Script =
        "#!/bin/sh\nset -eu\nexport DEBIAN_FRONTEND=noninteractive\napt-get -o DPkg::Lock::Timeout=600 update\n"

    [<Literal>]
    let RunCommandName = "tuxlet-apt-update"

    /// Changes on every run so Azure treats each PUT as an update and executes the script again.
    [<Literal>]
    let RunParameter = "TUXLET_MAINTENANCE_RUN"

    [<Literal>]
    let MaxConcurrentVms = 4

    [<Literal>]
    let ScriptTimeoutSeconds = 1800

    let TickInterval = TimeSpan.FromMinutes 5.0
    let PollInterval = TimeSpan.FromSeconds 15.0
    let PollLimit = TimeSpan.FromMinutes 35.0

    let private sameText (left: string) (right: string) =
        String.Equals(left, right, StringComparison.OrdinalIgnoreCase)

    let private interval (hours: int) = TimeSpan.FromHours(float hours)

    /// A run is due when enabled and nothing has started yet in this process, or the interval has elapsed.
    let isDue (policy: AptUpdatePolicy) (lastStartedAt: DateTimeOffset option) (now: DateTimeOffset) : bool =
        match policy, lastStartedAt with
        | AptUpdateEvery _, None -> true
        | AptUpdateEvery hours, Some startedAt -> now >= startedAt + interval hours
        | _ -> false

    /// When the next run becomes due; None when disabled.
    let nextRunAt
        (policy: AptUpdatePolicy)
        (lastStartedAt: DateTimeOffset option)
        (now: DateTimeOffset)
        : DateTimeOffset option =
        match policy, lastStartedAt with
        | AptUpdateEvery _, None -> Some now
        | AptUpdateEvery hours, Some startedAt -> Some(max (startedAt + interval hours) now)
        | _ -> None

    /// Whether a VM instance view reports it running; None when the answer cannot be read.
    let isRunning (instanceView: string) : bool option =
        Json.tryParse instanceView
        |> Option.filter (fun root -> root.ValueKind = JsonValueKind.Object)
        |> Option.map (fun root ->
            match Json.tryPath [ "properties"; "instanceView"; "statuses" ] root with
            | Some statuses when statuses.ValueKind = JsonValueKind.Array ->
                statuses.EnumerateArray()
                |> Seq.exists (fun status ->
                    Json.tryProperty "code" status
                    |> Option.bind Json.tryString
                    |> Option.exists (sameText "PowerState/running"))
            | _ -> false)

    /// The Managed Run Command resource body. Nothing from requests or tags can change the script.
    let runCommandBody (deployment: Deployment) (location: string) (runId: Guid) : string =
        use stream = new MemoryStream()
        use writer = new Utf8JsonWriter(stream)
        writer.WriteStartObject()
        writer.WriteString("location", location)
        writer.WriteStartObject "tags"
        writer.WriteString(Tags.Deployment, deployment.Name)
        writer.WriteEndObject()
        writer.WriteStartObject "properties"
        writer.WriteStartObject "source"
        writer.WriteString("script", Script)
        writer.WriteEndObject()
        writer.WriteStartArray "parameters"
        writer.WriteStartObject()
        writer.WriteString("name", RunParameter)
        writer.WriteString("value", runId.ToString "D")
        writer.WriteEndObject()
        writer.WriteEndArray()
        writer.WriteBoolean("asyncExecution", false)
        writer.WriteNumber("timeoutInSeconds", ScriptTimeoutSeconds)
        writer.WriteBoolean("treatFailureAsDeploymentFailure", false)
        writer.WriteEndObject()
        writer.WriteEndObject()
        writer.Flush()
        Encoding.UTF8.GetString(stream.ToArray())

    let private terminalProvisioning = [ "Succeeded"; "Failed"; "Canceled" ]
    let private terminalExecution = [ "Succeeded"; "Failed"; "TimedOut"; "Canceled" ]

    let private carriesRun (runId: Guid) (parameters: JsonElement) =
        parameters.EnumerateArray()
        |> Seq.exists (fun parameter ->
            Json.tryProperty "name" parameter |> Option.bind Json.tryString = Some RunParameter
            && Json.tryProperty "value" parameter
               |> Option.bind Json.tryString
               |> Option.exists (sameText (runId.ToString "D")))

    /// Classifies a run command GET (with instance view). Success requires executionState Succeeded and exit code 0.
    let classify (runId: Guid) (body: string) : RunCommandState =
        match Json.tryParse body |> Option.bind (Json.tryProperty "properties") with
        | Some properties when properties.ValueKind = JsonValueKind.Object ->
            let stale =
                match Json.tryProperty "parameters" properties with
                | Some parameters when parameters.ValueKind = JsonValueKind.Array -> not (carriesRun runId parameters)
                | _ -> false

            let text path =
                Json.tryPath path properties |> Option.bind Json.tryString

            match stale, text [ "provisioningState" ], text [ "instanceView"; "executionState" ] with
            | false, Some provisioning, Some execution when
                terminalProvisioning |> List.exists (sameText provisioning)
                && terminalExecution |> List.exists (sameText execution)
                ->
                let exitCode =
                    Json.tryPath [ "instanceView"; "exitCode" ] properties |> Option.bind Json.tryInt

                Finished(execution, exitCode, sameText execution "Succeeded" && exitCode = Some 0)
            | _ -> InProgress
        | _ -> Unreadable

    /// Throttling, server faults, and no answer at all are worth polling again.
    let isTransient (statusCode: int) : bool = statusCode = 0 || statusCode = 429 || statusCode >= 500

/// Aggregate counts for a finished run. Safe to show any signed-in user: it names no VMs.
[<Sealed; AllowNullLiteral>]
type AptRunSummary
    (startedAt: DateTimeOffset, completedAt: DateTimeOffset, targeted: int, succeeded: int, failed: int, skipped: int) =
    member _.StartedAt = startedAt
    member _.CompletedAt = completedAt
    member _.Targeted = targeted
    member _.Succeeded = succeeded
    member _.Failed = failed
    member _.Skipped = skipped

/// What one scheduler tick did.
type MaintenanceTickStatus =
    | PolicyFailed = 0
    | Disabled = 1
    | NotDue = 2
    | AlreadyRunning = 3
    | InventoryFailed = 4
    | Completed = 5

[<Sealed>]
type MaintenanceTick
    internal (status: MaintenanceTickStatus, reason: string, summary: AptRunSummary, vms: VmRunResult array) =
    member _.Status = status

    /// Fixed label for failures and the misconfigured-policy case; null otherwise.
    member _.Reason = reason

    /// Set only when Completed.
    member _.Summary = summary

    /// Per-VM results for operator logs; empty unless Completed.
    member _.Vms: VmRunResult array = vms

/// Maintenance status for API callers.
[<Sealed; AllowNullLiteral>]
type AptUpdateStatus
    (
        enabled: bool,
        intervalHours: Nullable<int>,
        policyError: string,
        running: bool,
        lastRun: AptRunSummary,
        nextRunAt: Nullable<DateTimeOffset>
    ) =
    member _.Enabled = enabled
    member _.IntervalHours = intervalHours

    /// Set when the schedule tag is present but invalid.
    member _.PolicyError = policyError
    member _.Running = running

    /// The last completed run in this process; null when none.
    member _.LastRun = lastRun
    member _.NextRunAt = nextRunAt

[<Sealed>]
type MaintenanceStatusOutcome private (status: AptUpdateStatus, denial: ApiDenial) =
    member _.IsSuccess = not (isNull status)
    member _.Status = status
    member _.Denial = denial
    static member Success(status: AptUpdateStatus) = MaintenanceStatusOutcome(status, null)
    static member Denied(denial: ApiDenial) = MaintenanceStatusOutcome(null, denial)

/// Runs `apt-get update` on every running Linux VM of the deployment when policy says it is due.
/// State lives in memory only: after a restart the first due check runs immediately, which is safe because
/// refreshing package indexes is idempotent.
[<Sealed>]
type AptMaintenanceService
    (deployment: Deployment, arm: IArmGateway, time: TimeProvider, delay: Func<TimeSpan, CancellationToken, Task>) =
    let sync = obj ()
    let mutable running = false
    let mutable lastStartedAt: DateTimeOffset option = None
    let mutable lastRun: AptRunSummary = null

    let result (vm: VirtualMachineInfo) outcome state (exitCode: int option) =
        { ResourceId = vm.Id
          Outcome = outcome
          State = state
          ExitCode = Option.toNullable exitCode }

    let failed vm state = result vm VmRunOutcome.Failed state None
    let skipped vm state = result vm VmRunOutcome.Skipped state None

    let poll (vm: VirtualMachineInfo) (vmPath: string) (runId: Guid) (cancellationToken: CancellationToken) =
        task {
            let deadline = time.GetUtcNow() + AptUpdate.PollLimit
            let mutable finished = None

            while finished.IsNone do
                if time.GetUtcNow() >= deadline then
                    finished <- Some(failed vm "timed-out")
                else
                    do! delay.Invoke(AptUpdate.PollInterval, cancellationToken)

                    let! response =
                        arm.GetAsync(ArmPaths.runCommandStatus vmPath AptUpdate.RunCommandName, cancellationToken)

                    if response.IsSuccess then
                        match AptUpdate.classify runId response.Body with
                        | InProgress -> ()
                        | Unreadable -> finished <- Some(failed vm "unreadable-status")
                        | Finished(state, exitCode, succeeded) ->
                            let outcome = if succeeded then VmRunOutcome.Succeeded else VmRunOutcome.Failed
                            finished <- Some(result vm outcome state exitCode)
                    elif not (AptUpdate.isTransient response.StatusCode) then
                        finished <- Some(failed vm "status-unavailable")

            return finished.Value
        }

    let runOn (runId: Guid) (group: ResourceGroupInfo, vm: VirtualMachineInfo) (cancellationToken: CancellationToken) =
        task {
            match ArmPaths.tryVirtualMachine deployment group.Name vm.Id, vm.Location with
            | None, _ -> return failed vm "invalid-resource-id"
            | _, None -> return failed vm "missing-location"
            | Some vmPath, Some location ->
                let! view = arm.GetAsync(ArmPaths.instanceView vmPath, cancellationToken)

                if view.StatusCode = 404 then
                    return skipped vm "not-found"
                elif not view.IsSuccess then
                    return failed vm "instance-view-unavailable"
                else
                    match AptUpdate.isRunning view.Body with
                    | None -> return failed vm "instance-view-invalid"
                    | Some false -> return skipped vm "not-running"
                    | Some true ->
                        let! put =
                            arm.PutAsync(
                                ArmPaths.runCommand vmPath AptUpdate.RunCommandName,
                                AptUpdate.runCommandBody deployment location runId,
                                cancellationToken
                            )

                        if put.IsSuccess then
                            return! poll vm vmPath runId cancellationToken
                        else
                            return failed vm "run-command-rejected"
        }

    /// One VM's fault never stops the others; only shutdown cancellation propagates.
    let runSafely runId target (cancellationToken: CancellationToken) =
        task {
            try
                return! runOn runId target cancellationToken
            with ex when not (ex :? OperationCanceledException && cancellationToken.IsCancellationRequested) ->
                return failed (snd target) "error"
        }

    let tick (status: MaintenanceTickStatus) (reason: string) =
        MaintenanceTick(status, reason, null, Array.empty)

    let execute (cancellationToken: CancellationToken) =
        task {
            let! targets =
                task {
                    match! ArmQueries.listTuxletGroups arm deployment cancellationToken with
                    | Error error -> return Error error
                    | Ok groups -> return! ArmQueries.listVirtualMachines arm deployment groups cancellationToken
                }

            match targets with
            | Error error -> return tick MaintenanceTickStatus.InventoryFailed (InventoryError.reason error)
            | Ok vms ->
                let targets = vms |> List.filter (snd >> Inventory.isLinux) |> List.toArray
                let startedAt = time.GetUtcNow()
                lock sync (fun () -> lastStartedAt <- Some startedAt)

                let runId = Guid.NewGuid()
                let results = Array.zeroCreate<VmRunResult> targets.Length

                let options =
                    ParallelOptions(
                        MaxDegreeOfParallelism = AptUpdate.MaxConcurrentVms,
                        CancellationToken = cancellationToken
                    )

                do!
                    Parallel.ForEachAsync(
                        Array.indexed targets,
                        options,
                        Func<int * (ResourceGroupInfo * VirtualMachineInfo), CancellationToken, ValueTask>(fun (index, target) token ->
                            ValueTask(
                                task {
                                    let! outcome = runSafely runId target token
                                    results[index] <- outcome
                                }
                            ))
                    )

                let count outcome =
                    results |> Array.filter (fun vm -> vm.Outcome = outcome) |> Array.length

                let summary =
                    AptRunSummary(
                        startedAt,
                        time.GetUtcNow(),
                        targets.Length,
                        count VmRunOutcome.Succeeded,
                        count VmRunOutcome.Failed,
                        count VmRunOutcome.Skipped
                    )

                lock sync (fun () -> lastRun <- summary)
                return MaintenanceTick(MaintenanceTickStatus.Completed, null, summary, results)
        }

    new(deployment: Deployment, arm: IArmGateway, time: TimeProvider) =
        AptMaintenanceService(
            deployment,
            arm,
            time,
            Func<TimeSpan, CancellationToken, Task>(fun span cancellationToken -> Task.Delay(span, time, cancellationToken))
        )

    /// Re-reads policy and runs maintenance when due. Never overlaps itself.
    member _.RunOnceAsync(cancellationToken: CancellationToken) : Task<MaintenanceTick> =
        task {
            match! ArmQueries.readPolicy arm deployment cancellationToken with
            | Error error -> return tick MaintenanceTickStatus.PolicyFailed (PolicyError.reason error)
            | Ok tags ->
                let policy = Policy.aptUpdate tags
                let now = time.GetUtcNow()

                let claim =
                    lock sync (fun () ->
                        match policy with
                        | AptUpdateDisabled -> Some(tick MaintenanceTickStatus.Disabled null)
                        | AptUpdateMisconfigured -> Some(tick MaintenanceTickStatus.Disabled "invalid-apt-update-hours")
                        | AptUpdateEvery _ when running -> Some(tick MaintenanceTickStatus.AlreadyRunning null)
                        | AptUpdateEvery _ when not (AptUpdate.isDue policy lastStartedAt now) ->
                            Some(tick MaintenanceTickStatus.NotDue null)
                        | AptUpdateEvery _ ->
                            running <- true
                            None)

                match claim with
                | Some skippedTick -> return skippedTick
                | None ->
                    try
                        return! execute cancellationToken
                    finally
                        lock sync (fun () -> running <- false)
        }

    /// Reports the schedule and the last run's aggregate counts. Fails closed when policy cannot be read.
    member _.GetStatusAsync(cancellationToken: CancellationToken) : Task<MaintenanceStatusOutcome> =
        task {
            match! ArmQueries.readPolicy arm deployment cancellationToken with
            | Error error ->
                return
                    MaintenanceStatusOutcome.Denied(
                        ApiDenial.Unavailable(PolicyError.message error, PolicyError.reason error)
                    )
            | Ok tags ->
                let policy = Policy.aptUpdate tags
                let now = time.GetUtcNow()
                let isRunning, startedAt, last = lock sync (fun () -> running, lastStartedAt, lastRun)

                let enabled, hours, policyError =
                    match policy with
                    | AptUpdateEvery hours -> true, Nullable hours, null
                    | AptUpdateDisabled -> false, Nullable(), null
                    | AptUpdateMisconfigured -> false, Nullable(), Policy.InvalidAptUpdateMessage

                return
                    MaintenanceStatusOutcome.Success(
                        AptUpdateStatus(
                            enabled,
                            hours,
                            policyError,
                            isRunning,
                            last,
                            Option.toNullable (AptUpdate.nextRunAt policy startedAt now)
                        )
                    )
        }
