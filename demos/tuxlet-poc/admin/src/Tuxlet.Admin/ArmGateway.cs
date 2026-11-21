using System.Net.Http.Headers;
using System.Text;
using Azure;
using Azure.Core;
using Azure.Identity;

namespace Tuxlet.Admin;

/// <summary>
/// Calls Azure Resource Manager as this service's own identity. Requests may only target the
/// management host over https; redirects are never followed, so the service's token cannot be
/// sent anywhere else. Every failure to get an answer becomes <see cref="ArmResponse.Unreachable"/>.
/// </summary>
internal sealed class ArmGateway : IArmGateway, IDisposable
{
    public static readonly Uri BaseAddress = new($"https://{ArmPaths.Host}/");

    private const string Scope = "https://management.azure.com/.default";
    private const int MaxResponseBytes = 8 * 1024 * 1024;
    private static readonly TimeSpan RefreshMargin = TimeSpan.FromMinutes(5);

    private readonly HttpClient httpClient;
    private readonly TokenCredential credential;
    private readonly TimeProvider time;
    private readonly ILogger<ArmGateway> logger;
    private readonly SemaphoreSlim tokenGate = new(1, 1);
    private AccessToken? cachedToken;

    public ArmGateway(HttpClient httpClient, TokenCredential credential, TimeProvider time, ILogger<ArmGateway> logger)
    {
        ArgumentNullException.ThrowIfNull(httpClient);
        ArgumentNullException.ThrowIfNull(credential);
        ArgumentNullException.ThrowIfNull(time);
        ArgumentNullException.ThrowIfNull(logger);

        this.httpClient = httpClient;
        this.credential = credential;
        this.time = time;
        this.logger = logger;
    }

    /// <summary>A client that never follows redirects and bounds time and response size.</summary>
    public static HttpClient CreateHttpClient() =>
        new(new SocketsHttpHandler
        {
            AllowAutoRedirect = false,
            ConnectTimeout = TimeSpan.FromSeconds(10),
            PooledConnectionLifetime = TimeSpan.FromMinutes(5),
        })
        {
            Timeout = TimeSpan.FromSeconds(30),
            MaxResponseContentBufferSize = MaxResponseBytes,
        };

    public Task<ArmResponse> GetAsync(string relativeUrl, CancellationToken cancellationToken) =>
        SendAsync(HttpMethod.Get, relativeUrl, null, cancellationToken);

    public Task<ArmResponse> PutAsync(string relativeUrl, string jsonBody, CancellationToken cancellationToken)
    {
        ArgumentNullException.ThrowIfNull(jsonBody);

        return SendAsync(HttpMethod.Put, relativeUrl, jsonBody, cancellationToken);
    }

    public void Dispose()
    {
        tokenGate.Dispose();
        httpClient.Dispose();
    }

    /// <summary>Resolves a management path, refusing anything that would leave the management host.</summary>
    internal static Uri Resolve(string relativeUrl)
    {
        if (string.IsNullOrEmpty(relativeUrl)
            || relativeUrl[0] != '/'
            || relativeUrl.StartsWith("//", StringComparison.Ordinal)
            || relativeUrl.Contains('\\', StringComparison.Ordinal))
        {
            throw new ArgumentException("A management path is required.", nameof(relativeUrl));
        }

        var uri = new Uri(BaseAddress, relativeUrl);

        if (uri.Scheme != Uri.UriSchemeHttps
            || !string.Equals(uri.Host, BaseAddress.Host, StringComparison.OrdinalIgnoreCase)
            || !uri.IsDefaultPort
            || uri.UserInfo.Length > 0)
        {
            throw new ArgumentException("A management path is required.", nameof(relativeUrl));
        }

        return uri;
    }

    private async Task<ArmResponse> SendAsync(
        HttpMethod method,
        string relativeUrl,
        string? jsonBody,
        CancellationToken cancellationToken)
    {
        var uri = Resolve(relativeUrl);

        try
        {
            var token = await GetTokenAsync(cancellationToken);

            using var request = new HttpRequestMessage(method, uri);
            request.Headers.Authorization = new AuthenticationHeaderValue("Bearer", token);
            request.Headers.Accept.Add(new MediaTypeWithQualityHeaderValue("application/json"));

            if (jsonBody is not null)
            {
                request.Content = new StringContent(jsonBody, Encoding.UTF8, "application/json");
            }

            using var response = await httpClient.SendAsync(request, cancellationToken);
            var body = await response.Content.ReadAsStringAsync(cancellationToken);
            var status = (int)response.StatusCode;

            if (!response.IsSuccessStatusCode)
            {
                logger.LogWarning("ARM {Method} {Path} returned {Status}.", method.Method, uri.AbsolutePath, status);
            }

            return ArmResponse.Of(status, body);
        }
        catch (Exception ex) when (IsUnreachable(ex, cancellationToken))
        {
            // The exception type is enough to diagnose; messages may carry token-acquisition details.
            logger.LogWarning("ARM {Method} {Path} failed: {Error}.", method.Method, uri.AbsolutePath, ex.GetType().Name);
            return ArmResponse.Unreachable;
        }
    }

    private static bool IsUnreachable(Exception ex, CancellationToken cancellationToken) =>
        ex is AuthenticationFailedException or RequestFailedException or HttpRequestException or IOException
        || (ex is OperationCanceledException && !cancellationToken.IsCancellationRequested);

    // Azure CLI credentials spawn a process per token, so tokens are reused until shortly before expiry.
    private async Task<string> GetTokenAsync(CancellationToken cancellationToken)
    {
        await tokenGate.WaitAsync(cancellationToken);

        try
        {
            if (cachedToken is { } cached && time.GetUtcNow() < cached.ExpiresOn - RefreshMargin)
            {
                return cached.Token;
            }

            var fresh = await credential.GetTokenAsync(new TokenRequestContext([Scope]), cancellationToken);
            cachedToken = fresh;
            return fresh.Token;
        }
        finally
        {
            tokenGate.Release();
        }
    }
}