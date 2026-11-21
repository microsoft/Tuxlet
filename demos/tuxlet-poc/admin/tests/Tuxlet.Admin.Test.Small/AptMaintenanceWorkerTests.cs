using Microsoft.Extensions.Logging.Abstractions;
using Microsoft.Extensions.Time.Testing;

namespace Tuxlet.Admin.Test.Small;

public sealed class AptMaintenanceWorkerTests
{
    private static readonly Deployment Deployment = new(
        TestIds.Tenant,
        TestIds.Subscription,
        TestIds.ApiAudience,
        TestIds.DeploymentName,
        TestIds.PolicyGroup);

    private static readonly string PolicyPath = ArmPaths.policyGroup(Deployment);

    private readonly FakeTimeProvider time = new(TestIds.Start);

    private static CancellationToken Cancel => TestContext.Current.CancellationToken;

    private AptMaintenanceWorker Create(IArmGateway arm) =>
        new(
            new AptMaintenanceService(Deployment, arm, time, (_, _) => Task.CompletedTask),
            time,
            NullLogger<AptMaintenanceWorker>.Instance);

    private static int PolicyReads(FakeArm arm) => arm.Gets.Count(url => url == PolicyPath);

    private static async Task WaitForAsync(Func<bool> condition)
    {
        var deadline = DateTime.UtcNow.AddSeconds(10);

        while (!condition())
        {
            Assert.True(DateTime.UtcNow < deadline, "Timed out waiting for the worker.");
            await Task.Delay(10, Cancel);
        }
    }

    [Fact]
    public async Task One_tick_reports_what_happened()
    {
        var arm = new FakeArm();
        using var worker = Create(arm);

        var tick = await worker.RunOnceAsync(Cancel);

        Assert.NotNull(tick);
        Assert.Equal(MaintenanceTickStatus.Disabled, tick.Status);
        Assert.Equal(1, PolicyReads(arm));
    }

    [Fact]
    public async Task One_tick_runs_due_maintenance()
    {
        var arm = new FakeArm();
        arm.PolicyTags.Add(("TuxletAptUpdateHours", "12"));
        arm.AddVm(TestIds.UserGroup, ArmJson.Vm(TestIds.UserGroup, "web-1"));
        arm.Intercept = (url, _) => url == ArmPaths.instanceView(ArmJson.VmId(TestIds.UserGroup, "web-1"))
            ? ArmResponse.Of(200, ArmJson.InstanceView("stopped"))
            : null;
        using var worker = Create(arm);

        var first = await worker.RunOnceAsync(Cancel);
        var second = await worker.RunOnceAsync(Cancel);

        Assert.Equal(MaintenanceTickStatus.Completed, first?.Status);
        Assert.Equal(1, first?.Summary.Targeted);
        Assert.Equal(1, first?.Summary.Skipped);
        Assert.Equal(MaintenanceTickStatus.NotDue, second?.Status);
        Assert.Empty(arm.Puts);
    }

    [Theory]
    [InlineData("invalid-operation")]
    [InlineData("timeout")]
    public async Task A_failing_tick_never_throws(string failure)
    {
        using var worker = Create(new ThrowingArm(failure == "timeout"
            ? new TaskCanceledException("timed out")
            : new InvalidOperationException("boom")));

        var tick = await worker.RunOnceAsync(Cancel);

        Assert.Null(tick);
    }

    [Fact]
    public async Task Shutdown_cancellation_propagates()
    {
        using var cancelled = new CancellationTokenSource();
        await cancelled.CancelAsync();
        using var worker = Create(new ThrowingArm(new OperationCanceledException(cancelled.Token)));

        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => worker.RunOnceAsync(cancelled.Token));
    }

    [Fact]
    public async Task The_worker_ticks_at_start_and_every_five_minutes()
    {
        var arm = new FakeArm();
        using var worker = Create(arm);

        await worker.StartAsync(Cancel);

        try
        {
            await WaitForAsync(() => PolicyReads(arm) == 1);

            time.Advance(AptUpdate.TickInterval - TimeSpan.FromSeconds(1));
            await Task.Delay(100, Cancel);
            Assert.Equal(1, PolicyReads(arm));

            time.Advance(TimeSpan.FromSeconds(1));
            await WaitForAsync(() => PolicyReads(arm) == 2);

            time.Advance(AptUpdate.TickInterval);
            await WaitForAsync(() => PolicyReads(arm) == 3);
        }
        finally
        {
            await worker.StopAsync(Cancel);
        }

        Assert.Equal(TimeSpan.FromMinutes(5), AptUpdate.TickInterval);
    }

    [Fact]
    public async Task The_worker_keeps_ticking_after_a_failure()
    {
        var arm = new FakeArm();
        var calls = 0;
        arm.Intercept = (url, _) =>
            url == PolicyPath && Interlocked.Increment(ref calls) == 1
                ? throw new InvalidOperationException("boom")
                : null;
        using var worker = Create(arm);

        await worker.StartAsync(Cancel);

        try
        {
            await WaitForAsync(() => PolicyReads(arm) == 1);
            time.Advance(AptUpdate.TickInterval);
            await WaitForAsync(() => PolicyReads(arm) == 2);
        }
        finally
        {
            await worker.StopAsync(Cancel);
        }

        Assert.Equal(2, calls);
    }

    private sealed class ThrowingArm(Exception failure) : IArmGateway
    {
        public Task<ArmResponse> GetAsync(string relativeUrl, CancellationToken cancellationToken) =>
            Task.FromException<ArmResponse>(failure);

        public Task<ArmResponse> PutAsync(string relativeUrl, string jsonBody, CancellationToken cancellationToken) =>
            Task.FromException<ArmResponse>(failure);
    }
}
