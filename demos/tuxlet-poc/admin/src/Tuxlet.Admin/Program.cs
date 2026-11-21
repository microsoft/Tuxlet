using Microsoft.Extensions.DependencyInjection.Extensions;
using Microsoft.IdentityModel.Protocols;
using Microsoft.IdentityModel.Protocols.OpenIdConnect;
using Tuxlet.Admin;

var builder = WebApplication.CreateBuilder(args);

builder.WebHost.UseUrls($"http://{builder.Configuration[AdminSettings.ListenKey] ?? AdminSettings.DefaultListen}");
builder.WebHost.ConfigureKestrel(options =>
{
    options.AddServerHeader = false;
    options.Limits.MaxRequestBodySize = AdminEndpoints.MaxRequestBodyBytes;
});

// Settings resolve lazily from the final configuration, then are forced once after Build to fail fast.
builder.Services.AddSingleton(provider => AdminSettings.From(provider.GetRequiredService<IConfiguration>()));
builder.Services.AddSingleton(provider => provider.GetRequiredService<AdminSettings>().Deployment);
builder.Services.TryAddSingleton(TimeProvider.System);
builder.Services.AddKeyedSingleton(
    "entra-metadata",
    (_, _) => new HttpClient(
        new SocketsHttpHandler { AllowAutoRedirect = false, PooledConnectionLifetime = TimeSpan.FromMinutes(5) })
    {
        Timeout = TimeSpan.FromSeconds(15),
    });
builder.Services.AddSingleton<IConfigurationManager<OpenIdConnectConfiguration>>(provider =>
    EntraTokenVerifier.CreateConfigurationManager(
        provider.GetRequiredService<Deployment>().TenantId,
        provider.GetRequiredKeyedService<HttpClient>("entra-metadata")));
builder.Services.AddSingleton<ITokenVerifier>(provider =>
    new EntraTokenVerifier(
        provider.GetRequiredService<IConfigurationManager<OpenIdConnectConfiguration>>(),
        provider.GetRequiredService<Deployment>().TenantId,
        provider.GetRequiredService<Deployment>().ApiAudience));
builder.Services.AddSingleton(provider =>
    new ApiAuthenticator(provider.GetRequiredService<Deployment>(), provider.GetRequiredService<ITokenVerifier>()));
builder.Services.AddSingleton<IArmGateway>(provider =>
    new ArmGateway(
        ArmGateway.CreateHttpClient(),
        provider.GetRequiredService<AdminSettings>().CreateCredential(),
        provider.GetRequiredService<TimeProvider>(),
        provider.GetRequiredService<ILogger<ArmGateway>>()));
builder.Services.AddSingleton(provider =>
    new VmLimitService(
        provider.GetRequiredService<Deployment>(),
        provider.GetRequiredService<IArmGateway>(),
        provider.GetRequiredService<TimeProvider>()));
builder.Services.AddSingleton(provider =>
    new AptMaintenanceService(
        provider.GetRequiredService<Deployment>(),
        provider.GetRequiredService<IArmGateway>(),
        provider.GetRequiredService<TimeProvider>()));
builder.Services.AddHostedService<AptMaintenanceWorker>();

var app = builder.Build();

try
{
    _ = app.Services.GetRequiredService<AdminSettings>();
}
catch (InvalidOperationException ex)
{
    app.Logger.LogCritical("Invalid configuration: {Message}", ex.Message);
    return 1;
}

app.UseExceptionHandler(errors => errors.Run(async context =>
{
    context.Response.StatusCode = StatusCodes.Status500InternalServerError;
    await context.Response.WriteAsJsonAsync(new ErrorResponse("Internal error."), AdminJson.Options);
}));

app.Use(async (context, next) =>
{
    context.Response.Headers.CacheControl = "no-store";
    await next();
});

AdminEndpoints.Map(app);

await app.RunAsync();
return 0;

/// <summary>Entry point marker so tests can host the service in memory.</summary>
public partial class Program;