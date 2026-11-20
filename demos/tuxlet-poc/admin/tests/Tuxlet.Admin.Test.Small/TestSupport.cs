using System.Collections.Concurrent;
using System.Net;
using System.Security.Cryptography;
using System.Text.Json;
using Azure.Core;
using Microsoft.AspNetCore.Mvc.Testing;
using Microsoft.AspNetCore.TestHost;
using Microsoft.Extensions.Time.Testing;
using Microsoft.IdentityModel.JsonWebTokens;
using Microsoft.IdentityModel.Protocols;
using Microsoft.IdentityModel.Protocols.OpenIdConnect;
using Microsoft.IdentityModel.Tokens;

namespace Tuxlet.Admin.Test.Small;

/// <summary>Fixed, obviously fake identities shared by every test.</summary>
public static class TestIds
{
    public const string Tenant = "11111111-1111-1111-1111-111111111111";
    public const string Subscription = "22222222-2222-2222-2222-222222222222";
    public const string ApiAudience = "33333333-3333-3333-3333-333333333333";
    public const string User = "44444444-4444-4444-4444-444444444444";
    public const string OtherUser = "55555555-5555-5555-5555-555555555555";
    public const string KeyId = "test-key";
    public const string DeploymentName = "tuxlet-shared";
    public const string PolicyGroup = "tuxlet-core";
    public const string UserGroup = "tuxlet-alice";
    public const string OtherGroup = "tuxlet-bob";

    public static readonly DateTimeOffset Start = new(2026, 1, 1, 8, 0, 0, TimeSpan.Zero);
}

/// <summary>An in-memory RSA signing key standing in for an Entra signing key.</summary>
public sealed class TestKey : IDisposable
{
    private readonly RSA rsa = RSA.Create(2048);

    public TestKey(string? keyId = TestIds.KeyId, string algorithm = SecurityAlgorithms.RsaSha256)
    {
        Key = new RsaSecurityKey(rsa) { KeyId = keyId };
        Credentials = new SigningCredentials(Key, algorithm);
    }

    public RsaSecurityKey Key { get; }

    public SigningCredentials Credentials { get; }

    public void Dispose() => rsa.Dispose();
}

public static class TestTokens
{
    public static string DefaultIssuer { get; } = $"https://login.microsoftonline.com/{TestIds.Tenant}/v2.0";

    /// <summary>Mints a valid delegated token and lets a test break exactly one thing.</summary>
    public static string Mint(
        SigningCredentials credentials,
        string audience = TestIds.ApiAudience,
        Action<Dictionary<string, object>>? change = null)
    {
        var now = DateTimeOffset.UtcNow;
        var payload = new Dictionary<string, object>
        {
            ["iss"] = DefaultIssuer,
            ["aud"] = audience,
            ["exp"] = now.AddHours(1).ToUnixTimeSeconds(),
            ["nbf"] = now.AddMinutes(-1).ToUnixTimeSeconds(),
            ["oid"] = TestIds.User,
            ["tid"] = TestIds.Tenant,
            ["scp"] = "user_impersonation",
        };

        change?.Invoke(payload);

        return new JsonWebTokenHandler().CreateToken(JsonSerializer.Serialize(payload), credentials);
    }

    public static long Seconds(TimeSpan fromNow) => DateTimeOffset.UtcNow.Add(fromNow).ToUnixTimeSeconds();
}

/// <summary>Signing-key source with controllable rollover and outages.</summary>
public sealed class FakeConfigurationManager : IConfigurationManager<OpenIdConnectConfiguration>
{
    private readonly OpenIdConnectConfiguration configuration = new();

    public FakeConfigurationManager(params SecurityKey[] keys)
    {
        foreach (var key in keys)
        {
            configuration.SigningKeys.Add(key);
        }
    }

    public int RefreshCount { get; private set; }

    /// <summary>Thrown from every key fetch when set.</summary>
    public Exception? Failure { get; set; }

    /// <summary>Runs when a refresh is requested, e.g. to publish a rotated key.</summary>
    public Action<OpenIdConnectConfiguration>? OnRefresh { get; set; }

    public Task<OpenIdConnectConfiguration> GetConfigurationAsync(CancellationToken cancel) =>
        Failure is null ? Task.FromResult(configuration) : Task.FromException<OpenIdConnectConfiguration>(Failure);

    public void RequestRefresh()
    {
        RefreshCount++;
        OnRefresh?.Invoke(configuration);
    }
}

/// <summary>Answers HTTP calls from a delegate and records what was asked, including bodies.</summary>
public sealed class StubHandler(Func<HttpRequestMessage, CancellationToken, Task<HttpResponseMessage>> respond)
    : HttpMessageHandler
{
    public StubHandler(Func<HttpRequestMessage, HttpResponseMessage> respond)
        : this((request, _) => Task.FromResult(respond(request)))
    {
    }

    public ConcurrentQueue<RecordedRequest> Requests { get; } = new();

    protected override async Task<HttpResponseMessage> SendAsync(
        HttpRequestMessage request,
        CancellationToken cancellationToken)
    {
        cancellationToken.ThrowIfCancellationRequested();

        var body = request.Content is null ? null : await request.Content.ReadAsStringAsync(cancellationToken);

        Requests.Enqueue(new RecordedRequest(
            request.Method,
            request.RequestUri,
            request.Headers.Authorization?.ToString(),
            body,
            request.Content?.Headers.ContentType?.MediaType));

        return await respond(request, cancellationToken);
    }

    public static HttpResponseMessage Json(string body, HttpStatusCode status = HttpStatusCode.OK) =>
        new(status) { Content = new StringContent(body, System.Text.Encoding.UTF8, "application/json") };
}

public sealed record RecordedRequest(HttpMethod Method, Uri? Uri, string? Authorization, string? Body, string? MediaType);

/// <summary>Issues fake management tokens and records each request.</summary>
public sealed class FakeCredential(TimeProvider time) : TokenCredential
{
    private int calls;

    public int Calls => calls;

    public List<string[]> Scopes { get; } = [];

    public TimeSpan Lifetime { get; set; } = TimeSpan.FromHours(1);

    /// <summary>Thrown from every token request when set.</summary>
    public Exception? Failure { get; set; }

    public override AccessToken GetToken(TokenRequestContext requestContext, CancellationToken cancellationToken) =>
        throw new NotSupportedException("The gateway must request tokens asynchronously.");

    public override ValueTask<AccessToken> GetTokenAsync(
        TokenRequestContext requestContext,
        CancellationToken cancellationToken)
    {
        var call = Interlocked.Increment(ref calls);
        lock (Scopes)
        {
            Scopes.Add(requestContext.Scopes);
        }

        if (Failure is { } failure)
        {
            return ValueTask.FromException<AccessToken>(failure);
        }

        return ValueTask.FromResult(new AccessToken($"arm-token-{call}", time.GetUtcNow() + Lifetime));
    }
}

/// <summary>Azure-shaped JSON for fakes.</summary>
public static class ArmJson
{
    public static string Resource(string name, params (string Name, string Value)[] tags) =>
        JsonSerializer.Serialize(new { name, tags = tags.ToDictionary(tag => tag.Name, tag => tag.Value) });

    public static string Group(string name, string owner) =>
        Resource(name, ("TuxletDeployment", TestIds.DeploymentName), ("TuxletOwner", owner));

    public static string VmId(string group, string name) =>
        $"/subscriptions/{TestIds.Subscription}/resourceGroups/{group}/providers/Microsoft.Compute/virtualMachines/{name}";

    public static string Vm(string group, string name, string osType = "Linux", params (string Name, string Value)[] tags) =>
        JsonSerializer.Serialize(new
        {
            id = VmId(group, name),
            name,
            location = "westeurope",
            tags = tags.ToDictionary(tag => tag.Name, tag => tag.Value),
            properties = new { storageProfile = new { osDisk = new { osType } } },
        });

    public static string Page(IEnumerable<string> items, string? nextLink = null) =>
        "{\"value\":[" + string.Join(",", items) + "]"
        + (nextLink is null ? string.Empty : ",\"nextLink\":" + JsonSerializer.Serialize(nextLink))
        + "}";

    public static string InstanceView(string powerState) =>
        JsonSerializer.Serialize(new
        {
            properties = new { instanceView = new { statuses = new[] { new { code = $"PowerState/{powerState}" } } } },
        });

    public static string RunCommand(string runId, string provisioning, string execution, int? exitCode) =>
        JsonSerializer.Serialize(new
        {
            properties = new
            {
                provisioningState = provisioning,
                parameters = new[] { new { name = AptUpdate.RunParameter, value = runId } },
                instanceView = new { executionState = execution, exitCode },
            },
        });
}

/// <summary>Answers ARM requests from an in-memory deployment and records every call.</summary>
public sealed class FakeArm : IArmGateway
{
    private static readonly Deployment Deployment = new(
        TestIds.Tenant,
        TestIds.Subscription,
        TestIds.ApiAudience,
        TestIds.DeploymentName,
        TestIds.PolicyGroup);

    private readonly ConcurrentDictionary<string, List<string>> vms = new(StringComparer.OrdinalIgnoreCase);

    public ConcurrentQueue<string> Gets { get; } = new();

    public ConcurrentQueue<(string Url, string Body)> Puts { get; } = new();

    public List<(string Name, string Value)> PolicyTags { get; } = [("TuxletDeployment", TestIds.DeploymentName)];

    public List<string> Groups { get; } =
    [
        ArmJson.Group(TestIds.UserGroup, TestIds.User),
        ArmJson.Group(TestIds.OtherGroup, TestIds.OtherUser),
    ];

    /// <summary>Consulted first; null falls through to the in-memory deployment. Body is set for PUTs.</summary>
    public Func<string, string?, ArmResponse?> Intercept { get; set; } = (_, _) => null;

    public void AddVm(string group, string json) =>
        vms.AddOrUpdate(group, _ => [json], (_, list) => [.. list, json]);

    public Task<ArmResponse> GetAsync(string relativeUrl, CancellationToken cancellationToken)
    {
        Gets.Enqueue(relativeUrl);
        return Task.FromResult(Answer(relativeUrl, null));
    }

    public Task<ArmResponse> PutAsync(string relativeUrl, string jsonBody, CancellationToken cancellationToken)
    {
        Puts.Enqueue((relativeUrl, jsonBody));
        return Task.FromResult(Answer(relativeUrl, jsonBody));
    }

    private ArmResponse Answer(string url, string? body)
    {
        if (Intercept(url, body) is { } intercepted)
        {
            return intercepted;
        }

        if (body is not null)
        {
            return ArmResponse.Of(404, "{}");
        }

        if (url == ArmPaths.policyGroup(Deployment))
        {
            return ArmResponse.Of(200, ArmJson.Resource(TestIds.PolicyGroup, [.. PolicyTags]));
        }

        if (url == ArmPaths.tuxletGroups(Deployment))
        {
            return ArmResponse.Of(200, ArmJson.Page(Groups));
        }

        foreach (var (group, list) in vms)
        {
            if (url == ArmPaths.virtualMachines(Deployment, group))
            {
                return ArmResponse.Of(200, ArmJson.Page(list));
            }
        }

        return url.Contains("/providers/Microsoft.Compute/virtualMachines?", StringComparison.Ordinal)
            ? ArmResponse.Of(200, ArmJson.Page([]))
            : ArmResponse.Of(404, "{}");
    }
}

/// <summary>Hosts the service in memory with a fake Azure, fake clock, and a local signing key.</summary>
public sealed class AdminFactory : WebApplicationFactory<Program>
{
    public AdminFactory()
    {
        Keys = new FakeConfigurationManager(Key.Key);
    }

    public TestKey Key { get; } = new();

    /// <summary>The signing-key source the service verifies API tokens against.</summary>
    public FakeConfigurationManager Keys { get; }

    public FakeArm Arm { get; } = new();

    public FakeTimeProvider Time { get; } = new(TestIds.Start);

    /// <summary>How many maintenance workers the service registered; tests drive maintenance directly instead.</summary>
    public int RemovedWorkers { get; private set; }

    public Dictionary<string, string?> Settings { get; } = new()
    {
        [AdminSettings.TenantIdKey] = TestIds.Tenant,
        [AdminSettings.SubscriptionIdKey] = TestIds.Subscription,
        [AdminSettings.ApiAudienceKey] = TestIds.ApiAudience,
        [AdminSettings.DeploymentKey] = TestIds.DeploymentName,
        [AdminSettings.PolicyResourceGroupKey] = TestIds.PolicyGroup,
    };

    public string Token(Action<Dictionary<string, object>>? change = null) =>
        TestTokens.Mint(Key.Credentials, change: change);

    public HttpClient CreateAuthorizedClient(Action<Dictionary<string, object>>? change = null)
    {
        var client = CreateClient();
        client.DefaultRequestHeaders.Authorization = new("Bearer", Token(change));
        return client;
    }

    protected override void ConfigureWebHost(IWebHostBuilder builder)
    {
        foreach (var (key, value) in Settings)
        {
            builder.UseSetting(key, value);
        }

        builder.ConfigureTestServices(services =>
        {
            var worker = services.Where(service => service.ImplementationType == typeof(AptMaintenanceWorker)).ToList();

            foreach (var descriptor in worker)
            {
                services.Remove(descriptor);
            }

            RemovedWorkers = worker.Count;

            services.AddSingleton<IArmGateway>(Arm);
            services.AddSingleton<TimeProvider>(Time);
            services.AddSingleton<IConfigurationManager<OpenIdConnectConfiguration>>(Keys);

            // Run-command polling would otherwise wait on the fake clock.
            services.AddSingleton(provider => new AptMaintenanceService(
                provider.GetRequiredService<Deployment>(),
                Arm,
                Time,
                (_, _) => Task.CompletedTask));
        });
    }

    protected override void Dispose(bool disposing)
    {
        base.Dispose(disposing);

        if (disposing)
        {
            Key.Dispose();
        }
    }
}
