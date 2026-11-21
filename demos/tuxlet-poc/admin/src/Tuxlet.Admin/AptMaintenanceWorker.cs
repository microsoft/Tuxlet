namespace Tuxlet.Admin;

/// <summary>
/// Checks every five minutes whether scheduled package index refreshes are due and runs them.
/// The schedule is re-read from policy on every tick, so administrators can change it without a restart.
/// </summary>
internal sealed class AptMaintenanceWorker(
    AptMaintenanceService service,
    TimeProvider time,
    ILogger<AptMaintenanceWorker> logger) : BackgroundService
{
    /// <summary>Runs one tick. Never throws, except to propagate shutdown cancellation.</summary>
    public async Task<MaintenanceTick?> RunOnceAsync(CancellationToken cancellationToken)
    {
        try
        {
            var tick = await service.RunOnceAsync(cancellationToken);
            Report(tick);
            return tick;
        }
        catch (Exception ex) when (ex is not OperationCanceledException || !cancellationToken.IsCancellationRequested)
        {
            logger.LogError("Apt maintenance tick failed: {Error}.", ex.GetType().Name);
            return null;
        }
    }

    protected override async Task ExecuteAsync(CancellationToken stoppingToken)
    {
        using var timer = new PeriodicTimer(AptUpdate.TickInterval, time);

        try
        {
            do
            {
                await RunOnceAsync(stoppingToken);
            }
            while (await timer.WaitForNextTickAsync(stoppingToken));
        }
        catch (OperationCanceledException) when (stoppingToken.IsCancellationRequested)
        {
        }
    }

    private void Report(MaintenanceTick tick)
    {
        switch (tick.Status)
        {
            case MaintenanceTickStatus.Completed:
                foreach (var vm in tick.Vms)
                {
                    logger.LogInformation(
                        "Apt maintenance {ResourceId}: {Outcome} (state {State}, exit code {ExitCode}).",
                        vm.ResourceId,
                        vm.Outcome,
                        vm.State,
                        vm.ExitCode);
                }

                var summary = tick.Summary;
                logger.LogInformation(
                    "Apt maintenance run finished: {Targeted} targeted, {Succeeded} succeeded, {Failed} failed, {Skipped} skipped.",
                    summary.Targeted,
                    summary.Succeeded,
                    summary.Failed,
                    summary.Skipped);
                break;
            case MaintenanceTickStatus.PolicyFailed:
            case MaintenanceTickStatus.InventoryFailed:
                logger.LogWarning("Apt maintenance did not run: {Reason}.", tick.Reason);
                break;
            case MaintenanceTickStatus.Disabled when tick.Reason is not null:
                logger.LogWarning("Apt maintenance is disabled: {Reason}.", tick.Reason);
                break;
            default:
                logger.LogDebug("Apt maintenance tick: {Status}.", tick.Status);
                break;
        }
    }
}