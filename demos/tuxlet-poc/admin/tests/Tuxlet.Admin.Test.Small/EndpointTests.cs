using System.Net;
using System.Net.Http.Headers;
using System.Text;
using System.Text.Json;

namespace Tuxlet.Admin.Test.Small;

public sealed class EndpointTests
{
    private const string NotOwnedBody =
        """{"error":"Resource group is not visible to the administration API as yours; an administrator must re-run onboarding.","admitted":false}""";

    private static CancellationToken Cancel => TestContext.Current.CancellationToken;

    private static StringContent Json(string body) => new(body, Encoding.UTF8, "application/json");

    private static StringContent Admission(string vmName, string resourceGroup = TestIds.UserGroup) =>
        Json(JsonSerializer.Serialize(new { vmName, resourceGroup }));

    private static async Task<JsonElement> ReadAsync(HttpResponseMessage response)
    {
        var text = await response.Content.ReadAsStringAsync(Cancel);
        using var document = JsonDocument.Parse(text);
        return document.RootElement.Clone();
    }

    private static string[] Names(JsonElement element) => [.. element.EnumerateObject().Select(property => property.Name)];

    private static void AddVms(AdminFactory factory, string group, params string[] names)
    {
        foreach (var name in names)
        {
            factory.Arm.AddVm(group, ArmJson.Vm(group, name));
        }
    }

    [Fact]
    public async Task Health_is_public_and_not_cached()
    {
        using var factory = new AdminFactory();
        using var client = factory.CreateClient();

        using var response = await client.GetAsync("/healthz", Cancel);

        Assert.Equal(HttpStatusCode.OK, response.StatusCode);
        Assert.Equal("""{"status":"ok"}""", await response.Content.ReadAsStringAsync(Cancel));
        Assert.True(response.Headers.CacheControl?.NoStore);
        Assert.Empty(factory.Arm.Gets);
    }

    [Theory]
    [InlineData("GET", "/v1/limits/me")]
    [InlineData("POST", "/v1/vm-admissions")]
    [InlineData("GET", "/v1/maintenance")]
    public async Task Every_v1_route_requires_a_bearer_token(string method, string path)
    {
        using var factory = new AdminFactory();
        using var client = factory.CreateClient();
        using var request = new HttpRequestMessage(new HttpMethod(method), path);

        if (method == "POST")
        {
            request.Content = Admission("vm-a");
        }

        using var response = await client.SendAsync(request, Cancel);
        var body = await ReadAsync(response);

        Assert.Equal(HttpStatusCode.Unauthorized, response.StatusCode);
        Assert.Equal("Bearer", Assert.Single(response.Headers.WwwAuthenticate).Scheme);
        Assert.Equal(["error"], Names(body));
        Assert.Equal("A delegated API token is required.", body.GetProperty("error").GetString());
        Assert.True(response.Headers.CacheControl?.NoStore);
        Assert.Empty(factory.Arm.Gets);
    }

    [Theory]
    [InlineData("Basic dXNlcjpwYXNz")]
    [InlineData("Bearer")]
    [InlineData("Bearer not-a-token")]
    public async Task Malformed_or_foreign_credentials_are_unauthorized(string authorization)
    {
        using var factory = new AdminFactory();
        using var client = factory.CreateClient();
        using var request = new HttpRequestMessage(HttpMethod.Get, "/v1/limits/me");
        request.Headers.TryAddWithoutValidation("Authorization", authorization);

        using var response = await client.SendAsync(request, Cancel);

        Assert.Equal(HttpStatusCode.Unauthorized, response.StatusCode);
        Assert.Equal("Bearer", Assert.Single(response.Headers.WwwAuthenticate).Scheme);
        Assert.Empty(factory.Arm.Gets);
    }

    [Fact]
    public async Task Tokens_for_another_audience_are_unauthorized()
    {
        using var factory = new AdminFactory();
        using var client = factory.CreateClient();
        client.DefaultRequestHeaders.Authorization =
            new("Bearer", TestTokens.Mint(factory.Key.Credentials, audience: "https://management.azure.com/"));

        using var response = await client.GetAsync("/v1/limits/me", Cancel);

        Assert.Equal(HttpStatusCode.Unauthorized, response.StatusCode);
        Assert.Equal("Invalid API token.", (await ReadAsync(response)).GetProperty("error").GetString());
    }

    [Fact]
    public async Task Tokens_from_another_tenant_are_unauthorized()
    {
        using var factory = new AdminFactory();
        using var client = factory.CreateAuthorizedClient(payload => payload["tid"] = TestIds.OtherUser);

        using var response = await client.GetAsync("/v1/limits/me", Cancel);

        Assert.Equal(HttpStatusCode.Unauthorized, response.StatusCode);
    }

    [Fact]
    public async Task Tokens_without_the_delegated_scope_are_forbidden()
    {
        using var factory = new AdminFactory();
        using var client = factory.CreateAuthorizedClient(payload => payload["scp"] = "Files.Read");

        using var response = await client.GetAsync("/v1/limits/me", Cancel);

        Assert.Equal(HttpStatusCode.Forbidden, response.StatusCode);
        Assert.Empty(response.Headers.WwwAuthenticate);
        Assert.Equal(
            "The delegated user_impersonation scope is required.",
            (await ReadAsync(response)).GetProperty("error").GetString());
        Assert.Empty(factory.Arm.Gets);
    }

    [Fact]
    public async Task Unavailable_signing_keys_fail_closed()
    {
        using var factory = new AdminFactory();
        factory.Keys.Failure = new InvalidOperationException("metadata endpoint down");
        using var client = factory.CreateAuthorizedClient();

        using var response = await client.GetAsync("/v1/limits/me", Cancel);

        Assert.Equal(HttpStatusCode.ServiceUnavailable, response.StatusCode);
        Assert.Equal("Token signing keys are unavailable.", (await ReadAsync(response)).GetProperty("error").GetString());
    }

    [Theory]
    [InlineData("POST", "/v1/admin/authorize")]
    [InlineData("GET", "/v1/admin/authorize")]
    [InlineData("GET", "/v1/limits")]
    public async Task Removed_and_unknown_routes_are_not_found(string method, string path)
    {
        using var factory = new AdminFactory();
        using var client = factory.CreateAuthorizedClient();
        using var request = new HttpRequestMessage(new HttpMethod(method), path) { Content = Json("{}") };

        using var response = await client.SendAsync(request, Cancel);

        Assert.Equal(HttpStatusCode.NotFound, response.StatusCode);
        Assert.Empty(factory.Arm.Gets);
    }

    [Fact]
    public async Task Limits_report_unlimited_usage_for_the_caller()
    {
        using var factory = new AdminFactory();
        AddVms(factory, TestIds.UserGroup, "vm-a", "vm-b");
        AddVms(factory, TestIds.OtherGroup, "vm-c");
        using var client = factory.CreateAuthorizedClient();

        using var response = await client.GetAsync("/v1/limits/me", Cancel);
        var body = await ReadAsync(response);

        Assert.Equal(HttpStatusCode.OK, response.StatusCode);
        Assert.True(response.Headers.CacheControl?.NoStore);
        Assert.Equal(["principalId", "subscriptionId", "limit", "used", "remaining", "resourceGroups"], Names(body));
        Assert.Equal(TestIds.User, body.GetProperty("principalId").GetString());
        Assert.Equal(TestIds.Subscription, body.GetProperty("subscriptionId").GetString());
        Assert.Equal(JsonValueKind.Null, body.GetProperty("limit").ValueKind);
        Assert.Equal(2, body.GetProperty("used").GetInt32());
        Assert.Equal(JsonValueKind.Null, body.GetProperty("remaining").ValueKind);
        Assert.Equal(1, body.GetProperty("resourceGroups").GetInt32());
    }

    [Fact]
    public async Task Limits_apply_the_per_user_override_and_count_owned_groups()
    {
        using var factory = new AdminFactory();
        factory.Arm.PolicyTags.Add(("TuxletVmLimit", "1"));
        factory.Arm.PolicyTags.Add(($"TuxletVmLimit-{TestIds.User}", "5"));
        factory.Arm.Groups.Add(ArmJson.Group("tuxlet-alice-2", TestIds.User.ToUpperInvariant()));
        AddVms(factory, TestIds.UserGroup, "vm-a");
        AddVms(factory, "tuxlet-alice-2", "vm-b");
        using var client = factory.CreateAuthorizedClient();

        var body = await ReadAsync(await client.GetAsync("/v1/limits/me", Cancel));

        Assert.Equal(5, body.GetProperty("limit").GetInt32());
        Assert.Equal(2, body.GetProperty("used").GetInt32());
        Assert.Equal(3, body.GetProperty("remaining").GetInt32());
        Assert.Equal(2, body.GetProperty("resourceGroups").GetInt32());
    }

    [Fact]
    public async Task Limits_report_zero_owned_groups_when_none_are_visible()
    {
        using var factory = new AdminFactory();
        factory.Arm.Groups.Clear();
        using var client = factory.CreateAuthorizedClient();

        var body = await ReadAsync(await client.GetAsync("/v1/limits/me", Cancel));

        Assert.Equal(0, body.GetProperty("resourceGroups").GetInt32());
        Assert.Equal(0, body.GetProperty("used").GetInt32());
    }

    [Theory]
    [InlineData("policy", 500)]
    [InlineData("policy", 0)]
    [InlineData("groups", 403)]
    [InlineData("vms", 0)]
    public async Task Limits_fail_closed_when_azure_cannot_be_read(string failing, int status)
    {
        using var factory = new AdminFactory();
        factory.Arm.Intercept = (url, _) => Fails(url, failing) ? ArmResponse.Of(status, "{}") : null;
        using var client = factory.CreateAuthorizedClient();

        using var response = await client.GetAsync("/v1/limits/me", Cancel);
        var body = await ReadAsync(response);

        Assert.Equal(HttpStatusCode.ServiceUnavailable, response.StatusCode);
        Assert.Equal(["error"], Names(body));
    }

    [Fact]
    public async Task Limits_fail_closed_when_the_policy_group_belongs_to_another_deployment()
    {
        using var factory = new AdminFactory();
        factory.Arm.PolicyTags.Clear();
        factory.Arm.PolicyTags.Add(("TuxletDeployment", "someone-else"));
        using var client = factory.CreateAuthorizedClient();

        using var response = await client.GetAsync("/v1/limits/me", Cancel);

        Assert.Equal(HttpStatusCode.ServiceUnavailable, response.StatusCode);
    }

    [Fact]
    public async Task Admission_reserves_a_slot_and_reports_every_field()
    {
        using var factory = new AdminFactory();
        factory.Arm.PolicyTags.Add(("TuxletVmLimit", "2"));
        AddVms(factory, TestIds.UserGroup, "vm-a");
        using var client = factory.CreateAuthorizedClient();

        using var response = await client.PostAsync("/v1/vm-admissions", Admission("vm-b", "TUXLET-ALICE"), Cancel);
        var body = await ReadAsync(response);

        Assert.Equal(HttpStatusCode.OK, response.StatusCode);
        Assert.True(response.Headers.CacheControl?.NoStore);
        Assert.Equal(
            ["admitted", "principalId", "vmName", "resourceGroup", "limit", "used", "remaining", "reservationExpiresAt"],
            Names(body));
        Assert.True(body.GetProperty("admitted").GetBoolean());
        Assert.Equal(TestIds.User, body.GetProperty("principalId").GetString());
        Assert.Equal("vm-b", body.GetProperty("vmName").GetString());
        Assert.Equal(TestIds.UserGroup, body.GetProperty("resourceGroup").GetString(), ignoreCase: true);
        Assert.Equal(2, body.GetProperty("limit").GetInt32());
        Assert.Equal(2, body.GetProperty("used").GetInt32());
        Assert.Equal(0, body.GetProperty("remaining").GetInt32());
        Assert.Equal(TestIds.Start.AddMinutes(15), body.GetProperty("reservationExpiresAt").GetDateTimeOffset());

        var limits = await ReadAsync(await client.GetAsync("/v1/limits/me", Cancel));
        Assert.Equal(2, limits.GetProperty("used").GetInt32());
    }

    [Fact]
    public async Task Admission_is_refused_when_the_limit_is_reached()
    {
        using var factory = new AdminFactory();
        factory.Arm.PolicyTags.Add(("TuxletVmLimit", "1"));
        AddVms(factory, TestIds.UserGroup, "vm-a");
        using var client = factory.CreateAuthorizedClient();

        using var response = await client.PostAsync("/v1/vm-admissions", Admission("vm-b"), Cancel);

        Assert.Equal(HttpStatusCode.Conflict, response.StatusCode);
        Assert.Equal(
            """{"error":"VM limit reached.","admitted":false,"limit":1,"used":1}""",
            await response.Content.ReadAsStringAsync(Cancel));
    }

    [Fact]
    public async Task A_zero_limit_blocks_every_new_vm()
    {
        using var factory = new AdminFactory();
        factory.Arm.PolicyTags.Add(("tuxletvmlimit", "0"));
        using var client = factory.CreateAuthorizedClient();

        using var response = await client.PostAsync("/v1/vm-admissions", Admission("vm-a"), Cancel);

        Assert.Equal(HttpStatusCode.Conflict, response.StatusCode);
        Assert.Equal(
            """{"error":"VM limit reached.","admitted":false,"limit":0,"used":0}""",
            await response.Content.ReadAsStringAsync(Cancel));
    }

    [Fact]
    public async Task Admission_is_refused_for_an_existing_vm_name()
    {
        using var factory = new AdminFactory();
        AddVms(factory, TestIds.UserGroup, "vm-a");
        using var client = factory.CreateAuthorizedClient();

        using var response = await client.PostAsync("/v1/vm-admissions", Admission("VM-A"), Cancel);
        var body = await ReadAsync(response);

        Assert.Equal(HttpStatusCode.Conflict, response.StatusCode);
        Assert.Equal(["error", "admitted", "limit", "used"], Names(body));
        Assert.Equal("VM already exists.", body.GetProperty("error").GetString());
        Assert.False(body.GetProperty("admitted").GetBoolean());
    }

    [Theory]
    [InlineData(TestIds.OtherGroup)]
    [InlineData("tuxlet-unknown")]
    [InlineData(TestIds.PolicyGroup)]
    [InlineData(TestIds.DeploymentName)]
    public async Task Admission_is_refused_for_a_group_the_caller_does_not_visibly_own(string resourceGroup)
    {
        using var factory = new AdminFactory();
        factory.Arm.Groups.Add(ArmJson.Group(TestIds.PolicyGroup, TestIds.User));
        factory.Arm.Groups.Add(ArmJson.Group(TestIds.DeploymentName, TestIds.User));
        using var client = factory.CreateAuthorizedClient();

        using var response = await client.PostAsync("/v1/vm-admissions", Admission("vm-a", resourceGroup), Cancel);

        Assert.Equal(HttpStatusCode.Conflict, response.StatusCode);
        Assert.Equal(NotOwnedBody, await response.Content.ReadAsStringAsync(Cancel));
    }

    [Fact]
    public async Task Readmitting_the_same_vm_is_idempotent()
    {
        using var factory = new AdminFactory();
        factory.Arm.PolicyTags.Add(("TuxletVmLimit", "1"));
        using var client = factory.CreateAuthorizedClient();

        using var first = await client.PostAsync("/v1/vm-admissions", Admission("vm-a"), Cancel);
        factory.Time.Advance(TimeSpan.FromMinutes(10));
        using var second = await client.PostAsync("/v1/vm-admissions", Admission("VM-A"), Cancel);
        var body = await ReadAsync(second);

        Assert.Equal(HttpStatusCode.OK, first.StatusCode);
        Assert.Equal(HttpStatusCode.OK, second.StatusCode);
        Assert.Equal(1, body.GetProperty("used").GetInt32());
        Assert.Equal(TestIds.Start.AddMinutes(25), body.GetProperty("reservationExpiresAt").GetDateTimeOffset());
    }

    [Fact]
    public async Task Reservations_expire_after_fifteen_minutes()
    {
        using var factory = new AdminFactory();
        factory.Arm.PolicyTags.Add(("TuxletVmLimit", "1"));
        using var client = factory.CreateAuthorizedClient();

        using var first = await client.PostAsync("/v1/vm-admissions", Admission("vm-a"), Cancel);
        using var blocked = await client.PostAsync("/v1/vm-admissions", Admission("vm-b"), Cancel);
        factory.Time.Advance(TimeSpan.FromMinutes(15));
        using var later = await client.PostAsync("/v1/vm-admissions", Admission("vm-b"), Cancel);

        Assert.Equal(HttpStatusCode.OK, first.StatusCode);
        Assert.Equal(HttpStatusCode.Conflict, blocked.StatusCode);
        Assert.Equal(HttpStatusCode.OK, later.StatusCode);
    }

    [Fact]
    public async Task A_created_vm_replaces_its_reservation_without_double_counting()
    {
        using var factory = new AdminFactory();
        factory.Arm.PolicyTags.Add(("TuxletVmLimit", "2"));
        using var client = factory.CreateAuthorizedClient();

        using var admitted = await client.PostAsync("/v1/vm-admissions", Admission("vm-a"), Cancel);
        AddVms(factory, TestIds.UserGroup, "vm-a");
        var limits = await ReadAsync(await client.GetAsync("/v1/limits/me", Cancel));
        using var again = await client.PostAsync("/v1/vm-admissions", Admission("vm-a"), Cancel);

        Assert.Equal(HttpStatusCode.OK, admitted.StatusCode);
        Assert.Equal(1, limits.GetProperty("used").GetInt32());
        Assert.Equal(HttpStatusCode.Conflict, again.StatusCode);
        Assert.Equal("VM already exists.", (await ReadAsync(again)).GetProperty("error").GetString());
    }

    [Fact]
    public async Task Concurrent_admissions_never_exceed_the_limit()
    {
        using var factory = new AdminFactory();
        factory.Arm.PolicyTags.Add(("TuxletVmLimit", "2"));
        using var client = factory.CreateAuthorizedClient();

        var responses = await Task.WhenAll(
            Enumerable.Range(0, 8).Select(index => client.PostAsync("/v1/vm-admissions", Admission($"vm-{index}"), Cancel)));

        try
        {
            Assert.Equal(2, responses.Count(response => response.StatusCode == HttpStatusCode.OK));
            Assert.Equal(6, responses.Count(response => response.StatusCode == HttpStatusCode.Conflict));
        }
        finally
        {
            foreach (var response in responses)
            {
                response.Dispose();
            }
        }
    }

    [Fact]
    public async Task Reservations_are_per_user()
    {
        using var factory = new AdminFactory();
        factory.Arm.PolicyTags.Add(("TuxletVmLimit", "1"));
        using var alice = factory.CreateAuthorizedClient();
        using var bob = factory.CreateAuthorizedClient(payload => payload["oid"] = TestIds.OtherUser);

        using var first = await alice.PostAsync("/v1/vm-admissions", Admission("vm-a"), Cancel);
        using var second = await bob.PostAsync("/v1/vm-admissions", Admission("vm-a", TestIds.OtherGroup), Cancel);
        var body = await ReadAsync(second);

        Assert.Equal(HttpStatusCode.OK, first.StatusCode);
        Assert.Equal(HttpStatusCode.OK, second.StatusCode);
        Assert.Equal(TestIds.OtherUser, body.GetProperty("principalId").GetString());
        Assert.Equal(1, body.GetProperty("used").GetInt32());
    }

    [Theory]
    [InlineData("policy", 500)]
    [InlineData("groups", 0)]
    [InlineData("vms", 429)]
    public async Task Admission_fails_closed_when_azure_cannot_be_read(string failing, int status)
    {
        using var factory = new AdminFactory();
        factory.Arm.Intercept = (url, _) => Fails(url, failing) ? ArmResponse.Of(status, "{}") : null;
        using var client = factory.CreateAuthorizedClient();

        using var response = await client.PostAsync("/v1/vm-admissions", Admission("vm-a"), Cancel);

        Assert.Equal(HttpStatusCode.ServiceUnavailable, response.StatusCode);
        Assert.Equal(["error"], Names(await ReadAsync(response)));
    }

    [Fact]
    public async Task Admission_fails_closed_on_an_invalid_applicable_limit()
    {
        using var factory = new AdminFactory();
        factory.Arm.PolicyTags.Add(("TuxletVmLimit", "ten"));
        using var client = factory.CreateAuthorizedClient();

        using var response = await client.PostAsync("/v1/vm-admissions", Admission("vm-a"), Cancel);

        Assert.Equal(HttpStatusCode.ServiceUnavailable, response.StatusCode);
    }

    [Theory]
    [InlineData("""{"vmName":"-vm","resourceGroup":"tuxlet-alice"}""")]
    [InlineData("""{"vmName":"vm.a","resourceGroup":"tuxlet-alice"}""")]
    [InlineData("""{"vmName":"","resourceGroup":"tuxlet-alice"}""")]
    [InlineData("""{"vmName":"vm-a","resourceGroup":"tuxlet-alice."}""")]
    [InlineData("""{"vmName":"vm-a","resourceGroup":"tuxlet/alice"}""")]
    [InlineData("""{"vmName":"vm-a","resourceGroup":""}""")]
    [InlineData("""{"vmName":"vm-a"}""")]
    [InlineData("""{"resourceGroup":"tuxlet-alice"}""")]
    [InlineData("""{"vmName":null,"resourceGroup":"tuxlet-alice"}""")]
    [InlineData("""{"vmName":"vm-a","resourceGroup":"tuxlet-alice","extra":1}""")]
    [InlineData("""{"VmName":"vm-a","resourceGroup":"tuxlet-alice"}""")]
    [InlineData("""{"vmName":"vm-a","vmName":"vm-b","resourceGroup":"tuxlet-alice"}""")]
    [InlineData("""{"vmName":7,"resourceGroup":"tuxlet-alice"}""")]
    [InlineData("""[]""")]
    [InlineData("""not json""")]
    [InlineData("")]
    public async Task Malformed_admission_requests_are_rejected(string json)
    {
        using var factory = new AdminFactory();
        using var client = factory.CreateAuthorizedClient();

        using var response = await client.PostAsync("/v1/vm-admissions", Json(json), Cancel);

        Assert.Equal(HttpStatusCode.BadRequest, response.StatusCode);
        Assert.Equal(["error"], Names(await ReadAsync(response)));
    }

    [Fact]
    public async Task A_64_character_vm_name_is_rejected()
    {
        using var factory = new AdminFactory();
        using var client = factory.CreateAuthorizedClient();

        using var accepted = await client.PostAsync("/v1/vm-admissions", Admission(new string('a', 63)), Cancel);
        using var rejected = await client.PostAsync("/v1/vm-admissions", Admission(new string('a', 64)), Cancel);

        Assert.Equal(HttpStatusCode.OK, accepted.StatusCode);
        Assert.Equal(HttpStatusCode.BadRequest, rejected.StatusCode);
    }

    [Fact]
    public async Task Admission_requires_a_json_body()
    {
        using var factory = new AdminFactory();
        using var client = factory.CreateAuthorizedClient();
        using var content = new StringContent("""{"vmName":"vm-a","resourceGroup":"tuxlet-alice"}""", Encoding.UTF8, "text/plain");

        using var response = await client.PostAsync("/v1/vm-admissions", content, Cancel);

        Assert.Equal(HttpStatusCode.UnsupportedMediaType, response.StatusCode);
        Assert.Empty(factory.Arm.Gets);
    }

    [Fact]
    public async Task Oversized_admission_bodies_are_rejected()
    {
        using var factory = new AdminFactory();
        using var client = factory.CreateAuthorizedClient();
        var padding = new string(' ', (int)AdminEndpoints.MaxRequestBodyBytes);

        using var response = await client.PostAsync(
            "/v1/vm-admissions",
            Json("""{"vmName":"vm-a","resourceGroup":"tuxlet-alice"}""" + padding),
            Cancel);

        Assert.Equal(HttpStatusCode.RequestEntityTooLarge, response.StatusCode);
        Assert.Empty(factory.Arm.Gets);
    }

    [Fact]
    public async Task Oversized_chunked_admission_bodies_are_rejected()
    {
        using var factory = new AdminFactory();
        using var client = factory.CreateAuthorizedClient();
        var bytes = Encoding.UTF8.GetBytes(new string(' ', (int)AdminEndpoints.MaxRequestBodyBytes + 1));
        using var content = new UnknownLengthContent(bytes);
        content.Headers.ContentType = new MediaTypeHeaderValue("application/json");
        using var request = new HttpRequestMessage(HttpMethod.Post, "/v1/vm-admissions") { Content = content };
        request.Headers.TransferEncodingChunked = true;
        Assert.Null(content.Headers.ContentLength);

        using var response = await client.SendAsync(request, Cancel);

        Assert.Equal(HttpStatusCode.RequestEntityTooLarge, response.StatusCode);
    }

    [Fact]
    public async Task Unauthenticated_admissions_are_refused_before_the_body_is_read()
    {
        using var factory = new AdminFactory();
        using var client = factory.CreateClient();
        var padding = new string(' ', (int)AdminEndpoints.MaxRequestBodyBytes * 2);

        using var oversized = await client.PostAsync("/v1/vm-admissions", Json("{" + padding), Cancel);
        using var wrongType = await client.PostAsync(
            "/v1/vm-admissions",
            new StringContent("x", Encoding.UTF8, "text/plain"),
            Cancel);

        Assert.Equal(HttpStatusCode.Unauthorized, oversized.StatusCode);
        Assert.Equal(HttpStatusCode.Unauthorized, wrongType.StatusCode);
    }

    [Fact]
    public async Task Maintenance_is_disabled_without_policy()
    {
        using var factory = new AdminFactory();
        using var client = factory.CreateAuthorizedClient();

        using var response = await client.GetAsync("/v1/maintenance", Cancel);

        Assert.Equal(HttpStatusCode.OK, response.StatusCode);
        Assert.True(response.Headers.CacheControl?.NoStore);
        Assert.Equal(
            """{"aptUpdate":{"enabled":false,"intervalHours":null,"policyError":null,"running":false,"lastRun":null,"nextRunAt":null}}""",
            await response.Content.ReadAsStringAsync(Cancel));
    }

    [Theory]
    [InlineData("0")]
    [InlineData("721")]
    [InlineData("weekly")]
    public async Task Maintenance_reports_an_invalid_interval_as_disabled(string hours)
    {
        using var factory = new AdminFactory();
        factory.Arm.PolicyTags.Add(("TuxletAptUpdateHours", hours));
        using var client = factory.CreateAuthorizedClient();

        var update = (await ReadAsync(await client.GetAsync("/v1/maintenance", Cancel))).GetProperty("aptUpdate");

        Assert.False(update.GetProperty("enabled").GetBoolean());
        Assert.Equal(JsonValueKind.Null, update.GetProperty("intervalHours").ValueKind);
        Assert.False(string.IsNullOrEmpty(update.GetProperty("policyError").GetString()));
        Assert.Equal(JsonValueKind.Null, update.GetProperty("nextRunAt").ValueKind);
    }

    [Fact]
    public async Task Maintenance_reports_aggregate_counts_without_naming_vms()
    {
        using var factory = new AdminFactory();
        factory.Arm.PolicyTags.Add(("TuxletAptUpdateHours", "24"));
        factory.Arm.AddVm(TestIds.UserGroup, ArmJson.Vm(TestIds.UserGroup, "web-running"));
        factory.Arm.AddVm(TestIds.UserGroup, ArmJson.Vm(TestIds.UserGroup, "web-stopped"));
        factory.Arm.AddVm(TestIds.OtherGroup, ArmJson.Vm(TestIds.OtherGroup, "win-box", "Windows"));
        var running = ArmJson.VmId(TestIds.UserGroup, "web-running");
        var stopped = ArmJson.VmId(TestIds.UserGroup, "web-stopped");
        string? runId = null;
        factory.Arm.Intercept = (url, body) =>
        {
            if (url == ArmPaths.instanceView(running))
            {
                return ArmResponse.Of(200, ArmJson.InstanceView("running"));
            }

            if (url == ArmPaths.instanceView(stopped))
            {
                return ArmResponse.Of(200, ArmJson.InstanceView("deallocated"));
            }

            if (body is not null && url == ArmPaths.runCommand(running, AptUpdate.RunCommandName))
            {
                using var document = JsonDocument.Parse(body);
                runId = document.RootElement.GetProperty("properties").GetProperty("parameters")[0]
                    .GetProperty("value").GetString();
                return ArmResponse.Of(201, "{}");
            }

            return url == ArmPaths.runCommandStatus(running, AptUpdate.RunCommandName)
                ? ArmResponse.Of(200, ArmJson.RunCommand(runId!, "Succeeded", "Succeeded", 0))
                : null;
        };
        using var client = factory.CreateAuthorizedClient();
        var service = factory.Services.GetRequiredService<AptMaintenanceService>();

        var before = (await ReadAsync(await client.GetAsync("/v1/maintenance", Cancel))).GetProperty("aptUpdate");
        factory.Time.Advance(TimeSpan.FromMinutes(3));
        var tick = await service.RunOnceAsync(Cancel);
        factory.Time.Advance(TimeSpan.FromMinutes(1));
        using var response = await client.GetAsync("/v1/maintenance", Cancel);
        var text = await response.Content.ReadAsStringAsync(Cancel);
        var update = (await ReadAsync(response)).GetProperty("aptUpdate");
        var last = update.GetProperty("lastRun");

        Assert.Equal(TestIds.Start, before.GetProperty("nextRunAt").GetDateTimeOffset());
        Assert.Equal(MaintenanceTickStatus.Completed, tick.Status);
        Assert.Equal(["enabled", "intervalHours", "policyError", "running", "lastRun", "nextRunAt"], Names(update));
        Assert.True(update.GetProperty("enabled").GetBoolean());
        Assert.Equal(24, update.GetProperty("intervalHours").GetInt32());
        Assert.Equal(JsonValueKind.Null, update.GetProperty("policyError").ValueKind);
        Assert.False(update.GetProperty("running").GetBoolean());
        Assert.Equal(["startedAt", "completedAt", "targeted", "succeeded", "failed", "skipped"], Names(last));
        Assert.Equal(TestIds.Start.AddMinutes(3), last.GetProperty("startedAt").GetDateTimeOffset());
        Assert.Equal(2, last.GetProperty("targeted").GetInt32());
        Assert.Equal(1, last.GetProperty("succeeded").GetInt32());
        Assert.Equal(0, last.GetProperty("failed").GetInt32());
        Assert.Equal(1, last.GetProperty("skipped").GetInt32());
        Assert.Equal(TestIds.Start.AddMinutes(3).AddHours(24), update.GetProperty("nextRunAt").GetDateTimeOffset());
        Assert.DoesNotContain("web-", text, StringComparison.OrdinalIgnoreCase);
        Assert.DoesNotContain("win-box", text, StringComparison.OrdinalIgnoreCase);
        Assert.DoesNotContain("virtualMachines", text, StringComparison.OrdinalIgnoreCase);
        Assert.DoesNotContain(TestIds.UserGroup, text, StringComparison.OrdinalIgnoreCase);
        Assert.DoesNotContain(TestIds.Subscription, text, StringComparison.OrdinalIgnoreCase);
    }

    [Fact]
    public async Task Maintenance_status_fails_closed_when_policy_cannot_be_read()
    {
        using var factory = new AdminFactory();
        factory.Arm.Intercept = (url, _) => Fails(url, "policy") ? ArmResponse.Unreachable : null;
        using var client = factory.CreateAuthorizedClient();

        using var response = await client.GetAsync("/v1/maintenance", Cancel);

        Assert.Equal(HttpStatusCode.ServiceUnavailable, response.StatusCode);
        Assert.Equal(["error"], Names(await ReadAsync(response)));
    }

    [Fact]
    public void The_maintenance_worker_is_hosted_by_the_service()
    {
        using var factory = new AdminFactory();

        _ = factory.Services;

        Assert.Equal(1, factory.RemovedWorkers);
    }

    private static bool Fails(string url, string failing) => failing switch
    {
        "policy" => url.Contains($"/resourcegroups/{TestIds.PolicyGroup}?", StringComparison.Ordinal),
        "groups" => url.Contains("/resourcegroups?", StringComparison.Ordinal),
        "vms" => url.Contains("/virtualMachines?", StringComparison.Ordinal),
        _ => false,
    };
}

/// <summary>Request content that announces no length, as a chunked upload would.</summary>
internal sealed class UnknownLengthContent(byte[] bytes) : HttpContent
{
    protected override Task SerializeToStreamAsync(Stream stream, System.Net.TransportContext? context) =>
        stream.WriteAsync(bytes, 0, bytes.Length);

    protected override bool TryComputeLength(out long length)
    {
        length = 0;
        return false;
    }
}
