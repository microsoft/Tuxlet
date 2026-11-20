using Azure.Core;
using Azure.Identity;

namespace Tuxlet.Admin;

/// <summary>
/// Deployment identity read from configuration. Values are validated once at startup so a
/// misconfigured service fails fast instead of answering requests.
/// </summary>
internal sealed class AdminSettings
{
    public const string TenantIdKey = "TUX_TENANT_ID";
    public const string SubscriptionIdKey = "TUX_SUBSCRIPTION_ID";
    public const string ApiAudienceKey = "TUX_API_AUDIENCE";
    public const string DeploymentKey = "TUX_DEPLOYMENT";
    public const string PolicyResourceGroupKey = "TUX_POLICY_RESOURCE_GROUP";
    public const string ManagedIdentityClientIdKey = "AZURE_CLIENT_ID";
    public const string ListenKey = "TUX_LISTEN";
    public const string DefaultListen = "0.0.0.0:8080";

    private AdminSettings(Deployment deployment, string? managedIdentityClientId)
    {
        Deployment = deployment;
        ManagedIdentityClientId = managedIdentityClientId;
    }

    public Deployment Deployment { get; }

    /// <summary>Client ID of the user-assigned managed identity; null for local development.</summary>
    public string? ManagedIdentityClientId { get; }

    public static AdminSettings From(IConfiguration configuration)
    {
        ArgumentNullException.ThrowIfNull(configuration);

        var clientId = Optional(configuration, ManagedIdentityClientIdKey);

        if (clientId is not null && !IsGuid(clientId))
        {
            throw Invalid($"{ManagedIdentityClientIdKey} must be a GUID.");
        }

        return new AdminSettings(
            new Deployment(
                RequireGuid(configuration, TenantIdKey),
                RequireGuid(configuration, SubscriptionIdKey),
                RequireGuid(configuration, ApiAudienceKey),
                RequireResourceGroup(configuration, DeploymentKey),
                RequireResourceGroup(configuration, PolicyResourceGroupKey)),
            clientId);
    }

    /// <summary>
    /// The service's own Azure identity: the user-assigned managed identity when configured,
    /// otherwise the developer's Azure CLI sign-in.
    /// </summary>
    public TokenCredential CreateCredential() =>
        ManagedIdentityClientId is { } clientId
            ? new ManagedIdentityCredential(ManagedIdentityId.FromUserAssignedClientId(clientId))
            : new AzureCliCredential();

    // Echoes the configured text (not a normalized form) because clients compare it verbatim.
    private static string RequireGuid(IConfiguration configuration, string key)
    {
        var value = Require(configuration, key);

        return IsGuid(value) ? value : throw Invalid($"{key} must be a GUID.");
    }

    private static string RequireResourceGroup(IConfiguration configuration, string key)
    {
        var value = Require(configuration, key);

        return ResourceNames.isValidResourceGroup(value)
            ? value
            : throw Invalid($"{key} must be a valid Azure resource group name.");
    }

    private static string Require(IConfiguration configuration, string key) =>
        Optional(configuration, key) ?? throw Invalid($"{key} is required.");

    private static string? Optional(IConfiguration configuration, string key)
    {
        var value = configuration[key]?.Trim();

        return string.IsNullOrEmpty(value) ? null : value;
    }

    // Hyphenated form only, so IDs compare as text against Azure resource IDs and token claims.
    private static bool IsGuid(string value) => Guid.TryParseExact(value, "D", out _);

    private static InvalidOperationException Invalid(string message) => new(message);
}