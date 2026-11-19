using Microsoft.IdentityModel.JsonWebTokens;
using Microsoft.IdentityModel.Protocols;
using Microsoft.IdentityModel.Protocols.OpenIdConnect;
using Microsoft.IdentityModel.Tokens;

namespace Tuxlet.Admin;

/// <summary>
/// Verifies Microsoft Entra v2 access tokens for this service's API in a single tenant: RS256 only,
/// signing keys from the tenant's published metadata, the v2 issuer, the API's own audience, and
/// required exp/nbf.
/// </summary>
internal sealed class EntraTokenVerifier : ITokenVerifier
{
    private static readonly string[] SigningAlgorithms = [SecurityAlgorithms.RsaSha256];
    private static readonly TimeSpan ClockSkew = TimeSpan.FromSeconds(60);

    private readonly JsonWebTokenHandler handler = new();
    private readonly IConfigurationManager<OpenIdConnectConfiguration> configurationManager;
    private readonly string validIssuer;
    private readonly string validAudience;

    public EntraTokenVerifier(
        IConfigurationManager<OpenIdConnectConfiguration> configurationManager,
        string tenantId,
        string apiAudience)
    {
        ArgumentNullException.ThrowIfNull(configurationManager);
        ArgumentException.ThrowIfNullOrWhiteSpace(tenantId);
        ArgumentException.ThrowIfNullOrWhiteSpace(apiAudience);

        this.configurationManager = configurationManager;
        validIssuer = $"https://login.microsoftonline.com/{Guid.Parse(tenantId):D}/v2.0";
        // Entra v2 `aud` is the lowercase client ID and audience matching is case-sensitive.
        validAudience = Guid.TryParse(apiAudience, out var audience) ? audience.ToString("D") : apiAudience;
    }

    /// <summary>Builds the cached, rate-limited key source for a tenant.</summary>
    public static ConfigurationManager<OpenIdConnectConfiguration> CreateConfigurationManager(
        string tenantId,
        HttpClient httpClient)
    {
        var metadataAddress =
            $"https://login.microsoftonline.com/{tenantId}/v2.0/.well-known/openid-configuration";

        return new ConfigurationManager<OpenIdConnectConfiguration>(
            metadataAddress,
            new OpenIdConnectConfigurationRetriever(),
            new HttpDocumentRetriever(httpClient) { RequireHttps = true })
        {
            AutomaticRefreshInterval = TimeSpan.FromMinutes(15),
            RefreshInterval = TimeSpan.FromSeconds(60),
        };
    }

    public async Task<TokenVerificationResult> VerifyAsync(string token, CancellationToken cancellationToken)
    {
        if (!HasAcceptableHeader(token))
        {
            return TokenVerificationResult.Rejected;
        }

        var result = await ValidateAsync(token, cancellationToken);

        if (result?.Exception is SecurityTokenSignatureKeyNotFoundException)
        {
            // Entra rotates keys; one rate-limited refresh covers a freshly published key.
            configurationManager.RequestRefresh();
            result = await ValidateAsync(token, cancellationToken);
        }

        if (result is null)
        {
            return TokenVerificationResult.KeysUnavailable;
        }

        if (!result.IsValid || result.SecurityToken is not JsonWebToken jwt || jwt.ValidFrom == DateTime.MinValue)
        {
            return TokenVerificationResult.Rejected;
        }

        return TokenVerificationResult.Success(
            new VerifiedClaims(
                ReadString(jwt, "oid"),
                ReadString(jwt, "tid"),
                ReadString(jwt, "scp")));
    }

    private bool HasAcceptableHeader(string token)
    {
        try
        {
            var jwt = handler.ReadJsonWebToken(token);

            return string.Equals(jwt.Alg, SecurityAlgorithms.RsaSha256, StringComparison.Ordinal)
                && !string.IsNullOrEmpty(jwt.Kid);
        }
        catch (Exception ex) when (ex is ArgumentException or SecurityTokenException or FormatException)
        {
            return false;
        }
    }

    // Returns null when signing keys cannot be loaded, so callers can fail closed with a retryable status.
    private async Task<TokenValidationResult?> ValidateAsync(string token, CancellationToken cancellationToken)
    {
        var keys = await LoadSigningKeysAsync(cancellationToken);

        if (keys is null)
        {
            return null;
        }

        var parameters = new TokenValidationParameters
        {
            ValidAlgorithms = SigningAlgorithms,
            RequireSignedTokens = true,
            ValidateIssuerSigningKey = true,
            TryAllIssuerSigningKeys = false,
            IssuerSigningKeys = keys,
            ValidateIssuer = true,
            ValidIssuer = validIssuer,
            ValidateAudience = true,
            ValidAudience = validAudience,
            ValidateLifetime = true,
            RequireExpirationTime = true,
            ClockSkew = ClockSkew,
        };

        return await handler.ValidateTokenAsync(token, parameters);
    }

    private async Task<ICollection<SecurityKey>?> LoadSigningKeysAsync(CancellationToken cancellationToken)
    {
        try
        {
            var configuration = await configurationManager.GetConfigurationAsync(cancellationToken);

            return configuration.SigningKeys.Count > 0 ? configuration.SigningKeys : null;
        }
        catch (Exception ex) when (
            ex is InvalidOperationException or HttpRequestException or IOException
            || (ex is TaskCanceledException && !cancellationToken.IsCancellationRequested))
        {
            return null;
        }
    }

    private static string ReadString(JsonWebToken token, string claim) =>
        token.TryGetPayloadValue<string>(claim, out var value) ? value : string.Empty;
}