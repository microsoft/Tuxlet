using Azure.Identity;

namespace Tuxlet.Admin.Test.Small;

public sealed class AdminSettingsTests
{
    private static IConfiguration Configure(params (string Key, string? Value)[] values) =>
        new ConfigurationBuilder()
            .AddInMemoryCollection(values.Select(pair => new KeyValuePair<string, string?>(pair.Key, pair.Value)))
            .Build();

    private static IConfiguration Valid(params (string Key, string? Value)[] overrides)
    {
        var values = new Dictionary<string, string?>
        {
            [AdminSettings.TenantIdKey] = TestIds.Tenant,
            [AdminSettings.SubscriptionIdKey] = TestIds.Subscription,
            [AdminSettings.ApiAudienceKey] = TestIds.ApiAudience,
            [AdminSettings.DeploymentKey] = TestIds.DeploymentName,
            [AdminSettings.PolicyResourceGroupKey] = TestIds.PolicyGroup,
        };

        foreach (var (key, value) in overrides)
        {
            values[key] = value;
        }

        return Configure([.. values.Select(pair => (pair.Key, pair.Value))]);
    }

    [Fact]
    public void Reads_the_deployment_from_configuration()
    {
        var settings = AdminSettings.From(Valid());
        var deployment = settings.Deployment;

        Assert.Equal(TestIds.Tenant, deployment.TenantId);
        Assert.Equal(TestIds.Subscription, deployment.SubscriptionId);
        Assert.Equal(TestIds.ApiAudience, deployment.ApiAudience);
        Assert.Equal(TestIds.DeploymentName, deployment.Name);
        Assert.Equal(TestIds.PolicyGroup, deployment.PolicyResourceGroup);
        Assert.Null(settings.ManagedIdentityClientId);
    }

    [Fact]
    public void Trims_surrounding_whitespace_but_keeps_the_configured_text()
    {
        var upper = TestIds.Subscription.ToUpperInvariant();

        var deployment = AdminSettings.From(
            Valid(
                (AdminSettings.SubscriptionIdKey, $"  {upper}  "),
                (AdminSettings.PolicyResourceGroupKey, "  Tuxlet-Core  "))).Deployment;

        Assert.Equal(upper, deployment.SubscriptionId);
        Assert.Equal("Tuxlet-Core", deployment.PolicyResourceGroup);
    }

    [Theory]
    [InlineData(AdminSettings.TenantIdKey)]
    [InlineData(AdminSettings.SubscriptionIdKey)]
    [InlineData(AdminSettings.ApiAudienceKey)]
    [InlineData(AdminSettings.DeploymentKey)]
    [InlineData(AdminSettings.PolicyResourceGroupKey)]
    public void Requires_every_setting(string key)
    {
        foreach (var value in new string?[] { null, "", "  " })
        {
            var error = Assert.Throws<InvalidOperationException>(() => AdminSettings.From(Valid((key, value))));

            Assert.Contains(key, error.Message, StringComparison.Ordinal);
        }
    }

    [Theory]
    [InlineData(AdminSettings.TenantIdKey, "contoso.onmicrosoft.com")]
    [InlineData(AdminSettings.SubscriptionIdKey, "not-a-subscription")]
    [InlineData(AdminSettings.ApiAudienceKey, "api://tuxlet")]
    [InlineData(AdminSettings.SubscriptionIdKey, "{22222222-2222-2222-2222-222222222222}")]
    [InlineData(AdminSettings.SubscriptionIdKey, "22222222222222222222222222222222")]
    [InlineData(AdminSettings.ManagedIdentityClientIdKey, "my-identity")]
    public void Rejects_identifiers_that_are_not_hyphenated_guids_without_echoing_them(string key, string bad)
    {
        var error = Assert.Throws<InvalidOperationException>(() => AdminSettings.From(Valid((key, bad))));

        Assert.Contains(key, error.Message, StringComparison.Ordinal);
        Assert.DoesNotContain(bad, error.Message, StringComparison.Ordinal);
    }

    [Theory]
    [InlineData(AdminSettings.DeploymentKey, "bad/name")]
    [InlineData(AdminSettings.DeploymentKey, "ends-with-dot.")]
    [InlineData(AdminSettings.PolicyResourceGroupKey, "has space")]
    [InlineData(AdminSettings.PolicyResourceGroupKey, "quote'name")]
    public void Rejects_invalid_resource_group_names_without_echoing_them(string key, string bad)
    {
        var error = Assert.Throws<InvalidOperationException>(() => AdminSettings.From(Valid((key, bad))));

        Assert.Contains(key, error.Message, StringComparison.Ordinal);
        Assert.DoesNotContain(bad, error.Message, StringComparison.Ordinal);
    }

    [Fact]
    public void Rejects_resource_group_names_longer_than_ninety_characters()
    {
        Assert.Throws<InvalidOperationException>(
            () => AdminSettings.From(Valid((AdminSettings.PolicyResourceGroupKey, new string('a', 91)))));
        Assert.Equal(
            new string('a', 90),
            AdminSettings.From(Valid((AdminSettings.PolicyResourceGroupKey, new string('a', 90))))
                .Deployment.PolicyResourceGroup);
    }

    [Fact]
    public void Accepts_resource_group_punctuation_azure_allows()
    {
        var deployment = AdminSettings.From(Valid((AdminSettings.PolicyResourceGroupKey, "rg_(core).v2"))).Deployment;

        Assert.Equal("rg_(core).v2", deployment.PolicyResourceGroup);
    }

    [Fact]
    public void Uses_the_azure_cli_credential_without_a_managed_identity()
    {
        Assert.IsType<AzureCliCredential>(AdminSettings.From(Valid()).CreateCredential());
    }

    [Fact]
    public void Uses_the_configured_user_assigned_managed_identity()
    {
        const string clientId = "66666666-6666-6666-6666-666666666666";

        var settings = AdminSettings.From(Valid((AdminSettings.ManagedIdentityClientIdKey, $" {clientId} ")));

        Assert.Equal(clientId, settings.ManagedIdentityClientId);
        Assert.IsType<ManagedIdentityCredential>(settings.CreateCredential());
    }

    [Fact]
    public void Treats_a_blank_managed_identity_as_unset()
    {
        Assert.Null(AdminSettings.From(Valid((AdminSettings.ManagedIdentityClientIdKey, "  "))).ManagedIdentityClientId);
    }

    [Fact]
    public void Rejects_missing_configuration_objects()
    {
        Assert.Throws<ArgumentNullException>(() => AdminSettings.From(null!));
    }
}