using System.Net;
using Azure;
using Azure.Identity;
using Microsoft.Extensions.Logging.Abstractions;
using Microsoft.Extensions.Time.Testing;

namespace Tuxlet.Admin.Test.Small;

public sealed class ArmGatewayTests : IDisposable
{
    private const string GroupsPath = "/subscriptions/22222222-2222-2222-2222-222222222222/resourcegroups?api-version=2021-04-01";

    private readonly FakeTimeProvider time = new(TestIds.Start);
    private readonly List<ArmGateway> gateways = [];

    private static CancellationToken Cancel => TestContext.Current.CancellationToken;

    private (ArmGateway Gateway, StubHandler Handler, FakeCredential Credential) Create(
        Func<HttpRequestMessage, CancellationToken, Task<HttpResponseMessage>> respond)
    {
        var handler = new StubHandler(respond);
        var credential = new FakeCredential(time);
        var gateway = new ArmGateway(new HttpClient(handler), credential, time, NullLogger<ArmGateway>.Instance);
        gateways.Add(gateway);
        return (gateway, handler, credential);
    }

    private (ArmGateway Gateway, StubHandler Handler, FakeCredential Credential) Create(
        Func<HttpRequestMessage, HttpResponseMessage> respond) =>
        Create((request, _) => Task.FromResult(respond(request)));

    [Theory]
    [InlineData("")]
    [InlineData("subscriptions/x")]
    [InlineData("//evil.example/subscriptions")]
    [InlineData("/\\evil.example/subscriptions")]
    [InlineData("https://evil.example/subscriptions")]
    [InlineData("http://management.azure.com/subscriptions")]
    public async Task Paths_that_could_leave_the_management_host_are_refused(string path)
    {
        var (gateway, handler, credential) = Create(_ => StubHandler.Json("{}"));

        await Assert.ThrowsAsync<ArgumentException>(() => gateway.GetAsync(path, Cancel));
        await Assert.ThrowsAsync<ArgumentException>(() => gateway.PutAsync(path, "{}", Cancel));

        Assert.Empty(handler.Requests);
        Assert.Equal(0, credential.Calls);
    }

    [Theory]
    [InlineData("/subscriptions/x?api-version=1", "https://management.azure.com/subscriptions/x?api-version=1")]
    [InlineData("/@evil.example/x", "https://management.azure.com/@evil.example/x")]
    [InlineData("/../../x", "https://management.azure.com/x")]
    public void Management_paths_resolve_on_the_management_host(string path, string expected)
    {
        Assert.Equal(new Uri(expected), ArmGateway.Resolve(path));
    }

    [Fact]
    public async Task Requests_carry_a_management_token_and_return_the_answer()
    {
        var (gateway, handler, credential) = Create(_ => StubHandler.Json("""{"value":[]}"""));

        var response = await gateway.GetAsync(GroupsPath, Cancel);

        var request = Assert.Single(handler.Requests);
        Assert.Equal(HttpMethod.Get, request.Method);
        Assert.Equal(new Uri("https://management.azure.com" + GroupsPath), request.Uri);
        Assert.Equal("Bearer arm-token-1", request.Authorization);
        Assert.Null(request.Body);
        Assert.Equal(["https://management.azure.com/.default"], Assert.Single(credential.Scopes));
        Assert.Equal(200, response.StatusCode);
        Assert.True(response.IsSuccess);
        Assert.Equal("""{"value":[]}""", response.Body);
    }

    [Fact]
    public async Task Puts_send_the_json_body()
    {
        var (gateway, handler, _) = Create(_ => StubHandler.Json("{}", HttpStatusCode.Created));

        var response = await gateway.PutAsync("/subscriptions/x/runCommands/y?api-version=1", """{"a":1}""", Cancel);

        var request = Assert.Single(handler.Requests);
        Assert.Equal(HttpMethod.Put, request.Method);
        Assert.Equal("""{"a":1}""", request.Body);
        Assert.Equal("application/json", request.MediaType);
        Assert.Equal(201, response.StatusCode);
    }

    [Fact]
    public async Task Tokens_are_reused_until_shortly_before_expiry()
    {
        var (gateway, handler, credential) = Create(_ => StubHandler.Json("{}"));

        await gateway.GetAsync(GroupsPath, Cancel);
        time.Advance(TimeSpan.FromMinutes(54));
        await gateway.GetAsync(GroupsPath, Cancel);
        Assert.Equal(1, credential.Calls);

        time.Advance(TimeSpan.FromMinutes(1));
        await gateway.GetAsync(GroupsPath, Cancel);

        Assert.Equal(2, credential.Calls);
        Assert.Equal(
            ["Bearer arm-token-1", "Bearer arm-token-1", "Bearer arm-token-2"],
            handler.Requests.Select(request => request.Authorization));
    }

    [Fact]
    public async Task Concurrent_requests_share_one_token_request()
    {
        var (gateway, _, credential) = Create(_ => StubHandler.Json("{}"));

        await Task.WhenAll(Enumerable.Range(0, 10).Select(_ => gateway.GetAsync(GroupsPath, Cancel)));

        Assert.Equal(1, credential.Calls);
    }

    [Theory]
    [InlineData("authentication")]
    [InlineData("request-failed")]
    public async Task Credential_failures_are_reported_as_unreachable_without_calling_azure(string failure)
    {
        var (gateway, handler, credential) = Create(_ => StubHandler.Json("{}"));
        credential.Failure = failure == "authentication"
            ? new AuthenticationFailedException("no identity")
            : new RequestFailedException("identity endpoint down");

        var response = await gateway.GetAsync(GroupsPath, Cancel);

        Assert.Equal(0, response.StatusCode);
        Assert.False(response.IsSuccess);
        Assert.Empty(response.Body);
        Assert.Empty(handler.Requests);
    }

    [Fact]
    public async Task A_failed_token_request_is_retried_next_time()
    {
        var (gateway, _, credential) = Create(_ => StubHandler.Json("{}"));
        credential.Failure = new AuthenticationFailedException("no identity");

        var failed = await gateway.GetAsync(GroupsPath, Cancel);
        credential.Failure = null;
        var recovered = await gateway.GetAsync(GroupsPath, Cancel);

        Assert.Equal(0, failed.StatusCode);
        Assert.Equal(200, recovered.StatusCode);
        Assert.Equal(2, credential.Calls);
    }

    [Theory]
    [InlineData("http")]
    [InlineData("io")]
    [InlineData("timeout")]
    public async Task Transport_failures_are_reported_as_unreachable(string failure)
    {
        var (gateway, _, _) = Create((_, _) => failure switch
        {
            "http" => Task.FromException<HttpResponseMessage>(new HttpRequestException("connection refused")),
            "io" => Task.FromException<HttpResponseMessage>(new IOException("reset")),
            _ => Task.FromException<HttpResponseMessage>(new TaskCanceledException("timed out")),
        });

        var response = await gateway.GetAsync(GroupsPath, Cancel);

        Assert.Equal(0, response.StatusCode);
    }

    [Theory]
    [InlineData(HttpStatusCode.Forbidden)]
    [InlineData(HttpStatusCode.NotFound)]
    [InlineData(HttpStatusCode.TooManyRequests)]
    [InlineData(HttpStatusCode.InternalServerError)]
    public async Task Error_statuses_pass_through(HttpStatusCode status)
    {
        var (gateway, _, _) = Create(_ => StubHandler.Json("""{"error":{"code":"x"}}""", status));

        var response = await gateway.GetAsync(GroupsPath, Cancel);

        Assert.Equal((int)status, response.StatusCode);
        Assert.False(response.IsSuccess);
        Assert.Equal("""{"error":{"code":"x"}}""", response.Body);
    }

    [Fact]
    public async Task Redirects_are_returned_not_followed()
    {
        var (gateway, handler, _) = Create(_ =>
        {
            var redirect = new HttpResponseMessage(HttpStatusCode.Found);
            redirect.Headers.Location = new Uri("https://evil.example/steal");
            return redirect;
        });

        var response = await gateway.GetAsync(GroupsPath, Cancel);

        Assert.Equal(302, response.StatusCode);
        Assert.False(response.IsSuccess);
        Assert.Single(handler.Requests);
    }

    [Fact]
    public async Task Caller_cancellation_propagates()
    {
        var (gateway, handler, _) = Create(_ => StubHandler.Json("{}"));
        using var cancelled = new CancellationTokenSource();
        await cancelled.CancelAsync();

        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => gateway.GetAsync(GroupsPath, cancelled.Token));

        Assert.Empty(handler.Requests);
    }

    [Fact]
    public async Task Cancellation_during_the_request_propagates()
    {
        using var cancelled = new CancellationTokenSource();
        var (gateway, _, _) = Create(async (_, token) =>
        {
            await cancelled.CancelAsync();
            token.ThrowIfCancellationRequested();
            return StubHandler.Json("{}");
        });

        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => gateway.GetAsync(GroupsPath, cancelled.Token));
    }

    public void Dispose()
    {
        foreach (var gateway in gateways)
        {
            gateway.Dispose();
        }
    }

    [Fact]
    public void The_production_client_bounds_time_and_response_size()
    {
        using var client = ArmGateway.CreateHttpClient();

        Assert.Equal(TimeSpan.FromSeconds(30), client.Timeout);
        Assert.Equal(8 * 1024 * 1024, client.MaxResponseContentBufferSize);
    }
}
