# Build context: demos/tuxlet-poc
FROM mcr.microsoft.com/dotnet/sdk:10.0-noble AS build
WORKDIR /src/admin
COPY admin/global.json admin/nuget.config admin/Directory.Build.props admin/Directory.Packages.props ./
COPY admin/src ./src
# Optional replacement package feed for networks that cannot reach nuget.org.
# Lockfile hashes are still enforced, so a mirror cannot substitute packages.
ARG NUGET_SOURCE=
RUN dotnet restore src/Tuxlet.Admin/Tuxlet.Admin.csproj --locked-mode ${NUGET_SOURCE:+--source "$NUGET_SOURCE"}
RUN dotnet publish src/Tuxlet.Admin/Tuxlet.Admin.csproj -c Release --no-restore -o /app

FROM mcr.microsoft.com/dotnet/aspnet:10.0-noble-chiseled
WORKDIR /app
COPY --from=build /app ./
USER $APP_UID
EXPOSE 8080
ENTRYPOINT ["dotnet", "Tuxlet.Admin.dll"]
