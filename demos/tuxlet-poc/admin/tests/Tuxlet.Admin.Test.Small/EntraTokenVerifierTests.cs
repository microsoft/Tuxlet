using System.Text.Json;
using Microsoft.IdentityModel.Tokens;

namespace Tuxlet.Admin.Test.Small;

public sealed class EntraTokenVerifierTests : IDisposable
{
    private readonly TestKey key = new();
    private readonly FakeConfigurationManager keys;
    private readonly EntraTokenVerifier verifier;

    public EntraTokenVerifierTests()
    {
        keys = new FakeConfigurationManager(key.Key);
        verifier = new EntraTokenVerifier(keys, TestIds.Tenant, TestIds.ApiAudience);
    }

    public void Dispose() => key.Dispose();

    private static CancellationToken Cancel => TestContext.Current.CancellationToken;

    private Task<TokenVerificationResult> VerifyAsync(string token) => verifier.VerifyAsync(token, Cancel);

    private static void AssertRejected(TokenVerificationResult result) =>
        Assert.Equal(TokenVerificationStatus.Invalid, result.Status);

    [Fact]
    public async Task Accepts_a_valid_token_and_extracts_claims()
    {
        var result = await VerifyAsync(TestTokens.Mint(key.Credentials));

        Assert.Equal(TokenVerificationStatus.Verified, result.Status);
        Assert.Equal(TestIds.User, result.Claims.ObjectId);
        Assert.Equal(TestIds.Tenant, result.Claims.TenantId);
        Assert.Equal("user_impersonation", result.Claims.Scope);
        Assert.Equal(0, keys.RefreshCount);
    }

    [Fact]
    public async Task Accepts_a_token_when_the_audience_is_configured_in_uppercase()
    {
        var upper = new EntraTokenVerifier(keys, TestIds.Tenant, TestIds.ApiAudience.ToUpperInvariant().Replace('3', 'A'));
        var token = TestTokens.Mint(key.Credentials, audience: TestIds.ApiAudience.Replace('3', 'a'));

        Assert.Equal(TokenVerificationStatus.Verified, (await upper.VerifyAsync(token, Cancel)).Status);
    }

    [Fact]
    public async Task Rejects_the_v1_sts_issuer()
    {
        var token = TestTokens.Mint(key.Credentials, change: p => p["iss"] = $"https://sts.windows.net/{TestIds.Tenant}/");

        AssertRejected(await VerifyAsync(token));
    }

    [Fact]
    public async Task Rejects_an_azure_management_token()
    {
        AssertRejected(await VerifyAsync(TestTokens.Mint(key.Credentials, audience: "https://management.azure.com/")));
    }

    [Fact]
    public async Task Rejects_another_audience()
    {
        AssertRejected(await VerifyAsync(TestTokens.Mint(key.Credentials, audience: "api://someone-else")));
    }

    [Fact]
    public async Task Rejects_an_issuer_from_another_tenant()
    {
        var token = TestTokens.Mint(
            key.Credentials,
            change: p => p["iss"] = $"https://login.microsoftonline.com/{TestIds.OtherUser}/v2.0");

        AssertRejected(await VerifyAsync(token));
    }

    [Fact]
    public async Task Rejects_an_expired_token()
    {
        var token = TestTokens.Mint(key.Credentials, change: p => p["exp"] = TestTokens.Seconds(TimeSpan.FromMinutes(-5)));

        AssertRejected(await VerifyAsync(token));
    }

    [Fact]
    public async Task Tolerates_small_clock_skew_on_expiry()
    {
        var token = TestTokens.Mint(key.Credentials, change: p => p["exp"] = TestTokens.Seconds(TimeSpan.FromSeconds(-30)));

        Assert.Equal(TokenVerificationStatus.Verified, (await VerifyAsync(token)).Status);
    }

    [Fact]
    public async Task Rejects_a_token_that_is_not_yet_valid()
    {
        var token = TestTokens.Mint(key.Credentials, change: p => p["nbf"] = TestTokens.Seconds(TimeSpan.FromMinutes(10)));

        AssertRejected(await VerifyAsync(token));
    }

    [Fact]
    public async Task Rejects_a_token_without_not_before()
    {
        AssertRejected(await VerifyAsync(TestTokens.Mint(key.Credentials, change: p => p.Remove("nbf"))));
    }

    [Fact]
    public async Task Rejects_a_token_without_expiry()
    {
        AssertRejected(await VerifyAsync(TestTokens.Mint(key.Credentials, change: p => p.Remove("exp"))));
    }

    [Fact]
    public async Task Rejects_a_token_signed_by_a_different_key_with_the_same_id()
    {
        using var attacker = new TestKey();

        AssertRejected(await VerifyAsync(TestTokens.Mint(attacker.Credentials)));
        Assert.Equal(0, keys.RefreshCount);
    }

    [Fact]
    public async Task Rejects_a_token_whose_payload_was_altered()
    {
        var parts = TestTokens.Mint(key.Credentials).Split('.');
        var forged = JsonSerializer.Serialize(new Dictionary<string, object>
        {
            ["iss"] = TestTokens.DefaultIssuer,
            ["aud"] = TestIds.ApiAudience,
            ["exp"] = TestTokens.Seconds(TimeSpan.FromHours(1)),
            ["nbf"] = TestTokens.Seconds(TimeSpan.FromMinutes(-1)),
            ["oid"] = TestIds.OtherUser,
            ["tid"] = TestIds.Tenant,
            ["scp"] = "user_impersonation",
        });

        AssertRejected(await VerifyAsync($"{parts[0]}.{Base64UrlEncoder.Encode(forged)}.{parts[2]}"));
    }

    [Fact]
    public async Task Rejects_a_symmetric_algorithm()
    {
        var secret = new SymmetricSecurityKey(new byte[32]) { KeyId = TestIds.KeyId };
        var credentials = new SigningCredentials(secret, SecurityAlgorithms.HmacSha256);

        AssertRejected(await VerifyAsync(TestTokens.Mint(credentials)));
    }

    [Fact]
    public async Task Rejects_an_rsa_algorithm_other_than_rs256()
    {
        using var other = new TestKey(algorithm: SecurityAlgorithms.RsaSha384);

        AssertRejected(await VerifyAsync(TestTokens.Mint(other.Credentials)));
    }

    [Fact]
    public async Task Rejects_an_unsigned_token()
    {
        var header = Base64UrlEncoder.Encode("""{"alg":"none","typ":"JWT","kid":"test-key"}""");
        var payload = Base64UrlEncoder.Encode(
            JsonSerializer.Serialize(new Dictionary<string, object>
            {
                ["iss"] = TestTokens.DefaultIssuer,
                ["aud"] = TestIds.ApiAudience,
                ["exp"] = TestTokens.Seconds(TimeSpan.FromHours(1)),
                ["nbf"] = TestTokens.Seconds(TimeSpan.FromMinutes(-1)),
                ["oid"] = TestIds.User,
                ["tid"] = TestIds.Tenant,
            }));

        AssertRejected(await VerifyAsync($"{header}.{payload}."));
    }

    [Fact]
    public async Task Rejects_a_token_without_a_key_id()
    {
        using var anonymous = new TestKey(keyId: null);

        AssertRejected(await VerifyAsync(TestTokens.Mint(anonymous.Credentials)));
    }

    [Theory]
    [InlineData("")]
    [InlineData("   ")]
    [InlineData("not-a-token")]
    [InlineData("a.b.c")]
    [InlineData("....")]
    public async Task Rejects_text_that_is_not_a_jwt(string token)
    {
        AssertRejected(await VerifyAsync(token));
    }

    [Fact]
    public async Task Refreshes_keys_once_for_an_unknown_key_id_and_accepts_the_rotated_key()
    {
        using var rotated = new TestKey("rotated-key");
        keys.OnRefresh = configuration => configuration.SigningKeys.Add(rotated.Key);

        var result = await VerifyAsync(TestTokens.Mint(rotated.Credentials));

        Assert.Equal(TokenVerificationStatus.Verified, result.Status);
        Assert.Equal(1, keys.RefreshCount);
    }

    [Fact]
    public async Task Rejects_an_unknown_key_id_after_a_single_refresh()
    {
        using var stranger = new TestKey("unknown-key");

        AssertRejected(await VerifyAsync(TestTokens.Mint(stranger.Credentials)));
        Assert.Equal(1, keys.RefreshCount);
    }

    [Theory]
    [MemberData(nameof(OutageExceptions))]
    public async Task Reports_unavailable_keys_when_the_key_source_fails(Exception failure)
    {
        keys.Failure = failure;

        var result = await VerifyAsync(TestTokens.Mint(key.Credentials));

        Assert.Equal(TokenVerificationStatus.SigningKeysUnavailable, result.Status);
    }

    public static TheoryData<Exception> OutageExceptions() =>
        [
            new InvalidOperationException("metadata unavailable"),
            new HttpRequestException("network down"),
            new IOException("connection reset"),
            new TaskCanceledException("timeout"),
        ];

    [Fact]
    public async Task Reports_unavailable_keys_when_the_key_source_has_none()
    {
        var empty = new EntraTokenVerifier(new FakeConfigurationManager(), TestIds.Tenant, TestIds.ApiAudience);

        var result = await empty.VerifyAsync(TestTokens.Mint(key.Credentials), Cancel);

        Assert.Equal(TokenVerificationStatus.SigningKeysUnavailable, result.Status);
    }

    [Fact]
    public async Task Reports_unavailable_keys_for_malformed_tokens_only_after_rejecting_them()
    {
        keys.Failure = new HttpRequestException("network down");

        AssertRejected(await VerifyAsync("not-a-token"));
    }

    [Fact]
    public async Task Returns_empty_claims_when_the_token_has_none()
    {
        var token = TestTokens.Mint(key.Credentials, change: p =>
        {
            p.Remove("oid");
            p.Remove("tid");
            p.Remove("scp");
        });

        var result = await VerifyAsync(token);

        Assert.Equal(TokenVerificationStatus.Verified, result.Status);
        Assert.Empty(result.Claims.ObjectId);
        Assert.Empty(result.Claims.TenantId);
        Assert.Empty(result.Claims.Scope);
    }

    [Fact]
    public void Builds_a_tenant_scoped_https_key_source_with_bounded_refresh()
    {
        using var client = new HttpClient();

        var manager = EntraTokenVerifier.CreateConfigurationManager(TestIds.Tenant, client);

        Assert.Equal(
            $"https://login.microsoftonline.com/{TestIds.Tenant}/v2.0/.well-known/openid-configuration",
            manager.MetadataAddress);
        Assert.Equal(TimeSpan.FromMinutes(15), manager.AutomaticRefreshInterval);
        Assert.Equal(TimeSpan.FromSeconds(60), manager.RefreshInterval);
    }
}
