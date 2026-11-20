using System.Net.Http.Headers;
using System.Text.Json;
using Microsoft.AspNetCore.Http.Features;
using Microsoft.AspNetCore.Mvc;

namespace Tuxlet.Admin;

/// <summary>
/// HTTP surface. Every <c>/v1</c> route requires a delegated API token for this service; the token's
/// object ID identifies the caller. Azure RBAC, not this API, decides what users may do in Azure.
/// </summary>
internal static class AdminEndpoints
{
    public const long MaxRequestBodyBytes = 4 * 1024;

    private const string CallerKey = "Tuxlet.Admin.Caller";
    private const string LoggerName = "Tuxlet.Admin.Endpoints";

    public static void Map(IEndpointRouteBuilder app)
    {
        app.MapGet("/healthz", () => Results.Json(new HealthResponse("ok"), AdminJson.Options));

        var v1 = app.MapGroup("/v1");
        v1.AddEndpointFilter(AuthenticateAsync);
        v1.MapGet("/limits/me", GetLimitsAsync);
        v1.MapPost("/vm-admissions", AdmitAsync);
        v1.MapGet("/maintenance", GetMaintenanceAsync);
    }

    // Runs before any handler reads the body, so unauthenticated requests are refused without parsing input.
    private static async ValueTask<object?> AuthenticateAsync(
        EndpointFilterInvocationContext invocation,
        EndpointFilterDelegate next)
    {
        var context = invocation.HttpContext;
        var authenticator = context.RequestServices.GetRequiredService<ApiAuthenticator>();
        var outcome = await authenticator.AuthenticateAsync(ReadBearerToken(context.Request), context.RequestAborted);

        if (!outcome.IsAuthenticated)
        {
            if (outcome.Denial.StatusCode == StatusCodes.Status401Unauthorized)
            {
                context.Response.Headers.WWWAuthenticate = "Bearer";
            }

            return Denied(context, outcome.Denial);
        }

        context.Items[CallerKey] = outcome.Caller;
        return await next(invocation);
    }

    private static async Task<IResult> GetLimitsAsync(HttpContext context, [FromServices] VmLimitService limits)
    {
        var outcome = await limits.GetLimitsAsync(CallerOf(context), context.RequestAborted);

        if (!outcome.IsSuccess)
        {
            return Denied(context, outcome.Denial);
        }

        var value = outcome.Limits;

        return Results.Json(
            new LimitsResponse(
                value.PrincipalId,
                value.SubscriptionId,
                value.Limit,
                value.Used,
                value.Remaining,
                value.ResourceGroups),
            AdminJson.Options);
    }

    private static async Task<IResult> AdmitAsync(HttpContext context, [FromServices] VmLimitService limits)
    {
        if (!IsJson(context.Request.ContentType))
        {
            return Error(StatusCodes.Status415UnsupportedMediaType, "Content-Type must be application/json.");
        }

        var bytes = await ReadBoundedBodyAsync(context);

        if (bytes is null)
        {
            return Error(StatusCodes.Status413PayloadTooLarge, "Request body is too large.");
        }

        if (TryParse(bytes) is not { } body)
        {
            return Error(StatusCodes.Status400BadRequest, "Invalid request body.");
        }

        var caller = CallerOf(context);
        var outcome = await limits.AdmitAsync(caller, body.VmName, body.ResourceGroup, context.RequestAborted);

        Logger(context).LogInformation(
            "VM admission for {PrincipalId}: {Status}.",
            caller.PrincipalId,
            outcome.Status);

        return outcome.Status switch
        {
            AdmissionStatus.Admitted => Results.Json(
                new AdmissionResponse(
                    true,
                    outcome.PrincipalId,
                    outcome.VmName,
                    outcome.ResourceGroup,
                    outcome.Limit,
                    outcome.Used,
                    outcome.Remaining,
                    outcome.ReservationExpiresAt.GetValueOrDefault()),
                AdminJson.Options),
            AdmissionStatus.InvalidVmName or AdmissionStatus.InvalidResourceGroup =>
                Error(StatusCodes.Status400BadRequest, outcome.Message),
            AdmissionStatus.ResourceGroupNotOwned => Results.Json(
                new AdmissionRefusal(outcome.Message, false),
                AdminJson.Options,
                statusCode: StatusCodes.Status409Conflict),
            AdmissionStatus.VmExists or AdmissionStatus.LimitReached => Results.Json(
                new AdmissionConflict(outcome.Message, false, outcome.Limit, outcome.Used),
                AdminJson.Options,
                statusCode: StatusCodes.Status409Conflict),
            _ => Denied(context, outcome.Denial),
        };
    }

    private static async Task<IResult> GetMaintenanceAsync(
        HttpContext context,
        [FromServices] AptMaintenanceService maintenance)
    {
        var outcome = await maintenance.GetStatusAsync(context.RequestAborted);

        if (!outcome.IsSuccess)
        {
            return Denied(context, outcome.Denial);
        }

        var status = outcome.Status;
        var last = status.LastRun;

        return Results.Json(
            new MaintenanceResponse(
                new AptUpdateResponse(
                    status.Enabled,
                    status.IntervalHours,
                    status.PolicyError,
                    status.Running,
                    last is null
                        ? null
                        : new AptRunResponse(
                            last.StartedAt,
                            last.CompletedAt,
                            last.Targeted,
                            last.Succeeded,
                            last.Failed,
                            last.Skipped),
                    status.NextRunAt)),
            AdminJson.Options);
    }

    private static Caller CallerOf(HttpContext context) =>
        context.Items[CallerKey] as Caller
        ?? throw new InvalidOperationException("The request was not authenticated.");

    private static IResult Denied(HttpContext context, ApiDenial denial)
    {
        Logger(context).LogInformation("Request refused with {Status}: {Reason}.", denial.StatusCode, denial.Reason);

        return Error(denial.StatusCode, denial.Message);
    }

    private static IResult Error(int statusCode, string message) =>
        Results.Json(new ErrorResponse(message), AdminJson.Options, statusCode: statusCode);

    private static ILogger Logger(HttpContext context) =>
        context.RequestServices.GetRequiredService<ILoggerFactory>().CreateLogger(LoggerName);

    private static string? ReadBearerToken(HttpRequest request)
    {
        var values = request.Headers.Authorization;

        if (values.Count != 1
            || !AuthenticationHeaderValue.TryParse(values[0], out var header)
            || !string.Equals(header.Scheme, "Bearer", StringComparison.OrdinalIgnoreCase)
            || string.IsNullOrWhiteSpace(header.Parameter))
        {
            return null;
        }

        return header.Parameter;
    }

    private static bool IsJson(string? contentType)
    {
        if (!MediaTypeHeaderValue.TryParse(contentType, out var mediaType) || mediaType.MediaType is not { } type)
        {
            return false;
        }

        return string.Equals(type, "application/json", StringComparison.OrdinalIgnoreCase)
            || (type.StartsWith("application/", StringComparison.OrdinalIgnoreCase)
                && type.EndsWith("+json", StringComparison.OrdinalIgnoreCase));
    }

    // Returns null when the body exceeds the limit, whether or not Content-Length announced it.
    private static async Task<byte[]?> ReadBoundedBodyAsync(HttpContext context)
    {
        if (context.Request.ContentLength > MaxRequestBodyBytes)
        {
            return null;
        }

        if (context.Features.Get<IHttpMaxRequestBodySizeFeature>() is { IsReadOnly: false } sizeLimit)
        {
            sizeLimit.MaxRequestBodySize = MaxRequestBodyBytes;
        }

        using var buffer = new MemoryStream();
        var chunk = new byte[1024];

        try
        {
            while (true)
            {
                var read = await context.Request.Body.ReadAsync(chunk, context.RequestAborted);

                if (read == 0)
                {
                    return buffer.ToArray();
                }

                if (buffer.Length + read > MaxRequestBodyBytes)
                {
                    return null;
                }

                buffer.Write(chunk, 0, read);
            }
        }
        catch (BadHttpRequestException ex) when (ex.StatusCode == StatusCodes.Status413PayloadTooLarge)
        {
            return null;
        }
    }

    private static AdmissionBody? TryParse(byte[] bytes)
    {
        try
        {
            return JsonSerializer.Deserialize<AdmissionBody>(bytes, AdminJson.Options);
        }
        catch (JsonException)
        {
            return null;
        }
    }
}