using System.Text.Json;

namespace Tuxlet.Admin;

/// <summary>Strict JSON settings shared by request parsing and responses.</summary>
internal static class AdminJson
{
    public static JsonSerializerOptions Options { get; } = new(JsonSerializerDefaults.Web)
    {
        // The CLI contract is exact camelCase; surprises in a request are rejected, not ignored.
        PropertyNameCaseInsensitive = false,
        UnmappedMemberHandling = System.Text.Json.Serialization.JsonUnmappedMemberHandling.Disallow,
        RespectNullableAnnotations = true,
        AllowDuplicateProperties = false,
    };
}

internal sealed class AdmissionBody
{
    public required string VmName { get; init; }

    public required string ResourceGroup { get; init; }
}

internal sealed record LimitsResponse(
    string PrincipalId,
    string SubscriptionId,
    int? Limit,
    int Used,
    int? Remaining,
    int ResourceGroups);

internal sealed record AdmissionResponse(
    bool Admitted,
    string PrincipalId,
    string VmName,
    string ResourceGroup,
    int? Limit,
    int Used,
    int? Remaining,
    DateTimeOffset ReservationExpiresAt);

internal sealed record AdmissionConflict(string Error, bool Admitted, int? Limit, int Used);

internal sealed record AdmissionRefusal(string Error, bool Admitted);

internal sealed record MaintenanceResponse(AptUpdateResponse AptUpdate);

internal sealed record AptUpdateResponse(
    bool Enabled,
    int? IntervalHours,
    string? PolicyError,
    bool Running,
    AptRunResponse? LastRun,
    DateTimeOffset? NextRunAt);

/// <summary>Aggregate counts only: any signed-in user may read maintenance status, so VMs are never named.</summary>
internal sealed record AptRunResponse(
    DateTimeOffset StartedAt,
    DateTimeOffset CompletedAt,
    int Targeted,
    int Succeeded,
    int Failed,
    int Skipped);

internal sealed record ErrorResponse(string Error);

internal sealed record HealthResponse(string Status);