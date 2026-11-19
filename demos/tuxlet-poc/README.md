# Tuxlet central-subscription PoC

**Azure mode is the default and changes real resources.** This is a separate
experiment, not the original [offline Rust demo](../tuxlet-cli-rust/README.md).
There is no offline mock backend, TUI, or AI doctor.

The PoC includes a Rust CLI, a thin VS Code extension, a small optional administration
policy API written in C# and F#, public Ubuntu 24.04 VMs, Bastion/OpenSSH,
optional XFCE/xrdp, and Windows-to-Linux USB/IP YubiKey forwarding. Recipes are
local JSON. There is no private-image pipeline, BYO onboarding, or mandatory
telemetry/feed provider.

The administration API has two duties: per-user **VM limits** for Tuxlet creates
and scheduled **`apt-get update` maintenance**. It does not check Azure roles;
Azure authorizes every client operation directly.

For an API-free PoC, explicitly set `"standalone": true` and `"admin": null` in
your private runtime config. [Standalone setup](#standalone-setup-no-admin-app)
supports provisioning, onboarding, VM lifecycle, and connections without deploying
the admin app. Limits and scheduled maintenance are unavailable in that mode.
It still uses real Azure.

## Architecture and boundaries

- `crates/tux`: command parsing, output, and workflows.
- `crates/tuxlet-core`: Azure CLI adapter, validated configuration, ARM templates,
  atomic local state, connection workers, and optional enterprise providers.
- `admin/src/Tuxlet.Admin.Core`: F# library with the policy rules: tag parsing,
  per-user inventory, VM-limit admission and reservations, apt-maintenance
  targeting, and claim checks.
- `admin/src/Tuxlet.Admin`: thin C# ASP.NET Core host: strict JSON endpoints, Entra
  JWT validation, the managed-identity ARM gateway, the maintenance background
  worker, and configuration validation.
- `infra/bootstrap.bicep`: protected Container App deployment.
- `infra/registry.bicep`: private ACR and registry-scoped image-pull identity.
- `vscode-extension`: CLI-backed views, native SSH terminal, Remote-SSH, and RDP endpoint UI.

The API is a **policy service, not a permission gate or mutation proxy**. All
client Azure operations run as the CLI user, and Azure's grants, deny assignments,
conditions, and scopes decide them. Role names are not hard-coded. `options admin`
reads your effective subscription actions only to adjust UI; it never authorizes.
`bootstrap` preflights the same actions so a missing grant stops before anything
billable is created.

When administration is enabled, policy lives in tags on the protected bootstrap
group (`tuxlet-core`), so
**administrator = anyone Azure lets write tags there**. Onboarded developers get
no rights on that group, but subscription-wide Contributors do. The API reads these
tags with its own managed identity and has no write route:

| Tag | Meaning |
| --- | --- |
| `TuxletVmLimit` | Default VM limit (0–1000) for every onboarded user. |
| `TuxletVmLimit-<user object ID>` | Override for one user. |
| `TuxletAptUpdateHours` | Run `apt-get update` every N hours (1–720); absent = disabled. |

Developers receive VM Contributor on their own RG, Reader on the shared VNet and
Bastion, and built-in VM Contributor on the developer subnet, which at that scope
only allows joining it. Onboarding creates no custom role for developers because
Azure limits custom roles to 5000 per Entra tenant, and large tenants can be at that
limit (`RoleDefinitionLimitExceeded`). With
administration enabled, the API's
user-assigned identity (`tuxlet-admin-api`) gets Reader on the bootstrap group and,
per onboarded user RG, a custom role with only RG read, VM read, and Run Command
read/write. It has no subscription-wide role. Existing grants are not adopted as
PoC-owned grants. Tags identify ownership; they cannot override Azure authorization.
Administrators retain their normal Azure control-plane access, but guest enrollment
requires the VM's owning Tuxlet user.

This local implementation does not prove Azure deployment or hardware compatibility.
The [draft spec](../../docs/specs/central-subscription-poc.md) and
[plan](../../docs/internal/plans/central-subscription-poc.md) distinguish user-directed
scope from architecture still requiring review.

## Build on Windows, macOS, or Linux

Use Rust **1.88 or later** through [rustup](https://rustup.rs/) for the CLI and the
**.NET 10 SDK** only if building the optional administration API. Standalone mode
does not need .NET or a container engine. No Azure account is needed to compile or
run the local suites. Dependencies come from public registries.

- **Windows:** install Visual Studio 2022 Build Tools with **Desktop development with
  C++**, the MSVC toolset, and a Windows SDK. Install the MSVC Rust toolchain.
  Use a new PowerShell terminal after installation.
- **macOS:** install Xcode command-line tools with `xcode-select --install`, then
  rustup. Build natively for the Mac's architecture.
- **Ubuntu/Debian:** install `build-essential`, `pkg-config`, and `ca-certificates`,
  then rustup. Other Linux distributions need equivalent compiler/linker packages.
  HTTPS uses rustls; an OpenSSL development package is not required.

From `demos/tuxlet-poc`:

```text
rustup update stable
cargo +stable build --release --locked -p tux
```

Only for the optional administration API:

```text
dotnet publish admin/src/Tuxlet.Admin/Tuxlet.Admin.csproj -c Release -o admin/publish
```

The CLI executable is `target\release\tux.exe` on Windows and `target/release/tux`
on macOS/Linux. Add that directory to PATH for this terminal, or invoke the binary
by path:

```powershell
$env:Path = "$PWD\target\release;$env:Path"
```

```bash
export PATH="$PWD/target/release:$PATH"
```

The API publishes to `admin/publish`; run it with `dotnet admin/publish/Tuxlet.Admin.dll`.
It is portable across Windows, macOS, and Linux, and the .NET SDK is the only extra
toolchain it needs. `admin/global.json` pins SDK 10.0.100 with `latestFeature` roll-forward.

`tux version` must report `mode: azure`, `protocol: 2`. The old demo is not a
compatible Azure backend.

Runtime prerequisites, needed only for the cloud walkthrough: Azure CLI, its
`bastion` extension, OpenSSH (`ssh`, `ssh-keygen`), and a browser for Azure login.
Install them explicitly before use. VS Code plus Remote-SSH is needed only for
editor launching; an RDP client is needed only for desktop access.

## Local-only verification

From the PoC directory:

```text
cargo +stable fmt --all -- --check
cargo +stable clippy --workspace --all-targets --features tux/test-harness -- -D warnings
cargo +stable test --workspace --features tux/test-harness
cargo +stable build --release --locked -p tux
dotnet test admin/Tuxlet.Admin.slnx
```

The Azure contract tests use a strict test-only executable: an unexpected Azure
command fails rather than falling through to `az`; a loopback fake stands in for
the administration API. The F# tests cover tag policy, inventory counting,
admission concurrency, and maintenance targeting with fake ports. The C# tests
generate RSA keys in memory, verify signed-token rejection/acceptance, and host the
real service and maintenance worker in memory against a stubbed ARM endpoint. No Azure login, deployment, actual tunnel, or
USB device is part of these tests. First builds may download public dependencies.

Optional local IaC compilation, with an installed Bicep compiler:

```text
az bicep build --file infra/bootstrap.bicep --stdout
az bicep build --file infra/registry.bicep --stdout
```

For the editor, install Node.js 20+ and run from `vscode-extension`:

```text
npm ci --ignore-scripts --registry=https://registry.npmjs.org
npm test
```

The editor tests use stubbed CLI results and recording adapters, not Azure.
To exercise the guest installer without contacting Azure or modifying a VM, run
its command-double suite in a disposable Ubuntu 24.04 container (the SDK image
already used by the Dockerfile includes Bash):

```powershell
podman run --rm --network none -v "${PWD}\scripts:/scripts:ro" mcr.microsoft.com/dotnet/sdk:10.0-noble bash /scripts/tests/yubikey-setup-test.sh /scripts/yubikey-setup.sh
```

### Local HTTP smoke test

In a separate PowerShell terminal, from the PoC directory:

```powershell
$env:TUX_TENANT_ID = "00000000-0000-0000-0000-000000000001"
$env:TUX_SUBSCRIPTION_ID = "00000000-0000-0000-0000-000000000002"
$env:TUX_API_AUDIENCE = "00000000-0000-0000-0000-000000000003"
$env:TUX_DEPLOYMENT = "tuxlet"
$env:TUX_POLICY_RESOURCE_GROUP = "tuxlet-core"
$env:TUX_LISTEN = "127.0.0.1:8080"
dotnet admin\publish\Tuxlet.Admin.dll
```

On macOS/Linux set the same variables with `export` and run
`dotnet admin/publish/Tuxlet.Admin.dll`. A missing or non-GUID setting stops startup
with exit code 1 and a message naming the setting.
From another terminal, `GET http://127.0.0.1:8080/healthz` returns `{"status":"ok"}`.
`GET /v1/limits/me` or `/v1/maintenance` without an Authorization header returns
**401** without contacting Entra or ARM. Without `AZURE_CLIENT_ID` the maintenance
worker uses your Azure CLI credential; with no login it logs `policy-unavailable`
and does nothing.
Stop this local server with Ctrl+C. Do not send real tokens to an HTTP endpoint.

## Configure your isolated test deployment

**The remaining sections are operator-run cloud tests, not actions performed by the
local test suite.** They can incur charges. Use one controlled subscription/tenant,
check quotas, obtain required consent, and schedule cleanup.

Keep actual identifiers and settings under repository-root `.local/`, which is
gitignored. Do not edit the checked-in example with private deployment information.
From the repository root, in PowerShell 7:

```powershell
$RepoRoot = (Get-Location).Path
$PocRoot = Join-Path $RepoRoot "demos\tuxlet-poc"
New-Item -ItemType Directory -Force "$RepoRoot\.local" | Out-Null
$env:TUX_POC_CONFIG = "$RepoRoot\.local\poc-runtime.json"
$env:TUX_POC_DATA_DIR = "$RepoRoot\.local\poc-state"
if (!(Test-Path $env:TUX_POC_CONFIG)) {
    Copy-Item "$PocRoot\config.example.json" $env:TUX_POC_CONFIG
}
$Cfg = Get-Content $env:TUX_POC_CONFIG -Raw | ConvertFrom-Json
# If you already have the private testing settings from planning:
if (Test-Path "$RepoRoot\.local\poc-testing.json") {
    $Testing = Get-Content "$RepoRoot\.local\poc-testing.json" -Raw | ConvertFrom-Json
    $Cfg.tenantId = $Testing.tenantId
    $Cfg.subscriptionId = $Testing.subscriptionId
    $Cfg.region = $Testing.region
    $Cfg.bootstrapResourceGroup = $Testing.resourceGroups.subscriptionAdministration
}
$Cfg | ConvertTo-Json -Depth 20 | Set-Content $env:TUX_POC_CONFIG -Encoding utf8NoBOM
$env:Path = "$PocRoot\target\release;$env:Path"
```

Otherwise replace the synthetic tenant/subscription in that private file manually.
Use separate groups: `tuxlet-core` for protected bootstrap/API resources,
`tuxlet-shared` for removable Bastion/networking, and `tuxlet-ALIAS` per developer.
Do not point at existing production resource groups. The runtime refuses to adopt
groups without matching ownership metadata.

Every new terminal needs the environment block above. Then confirm that this terminal
runs the PoC binary, because another `tux` can shadow it; for example,
`npm run link-cli` in `demos/tuxlet-client-mock` installs a global mock `tux`:

```powershell
(Get-Command tux).Source   # expect ...\target\release\tux.exe (`command -v tux` elsewhere)
tux version                # expect Mode azure and Protocol 2
```

If a command reports `Context "poc" was not found in the static fixtures`, the client
mock ran instead of the PoC. Put `target\release` first on `PATH` or call the binary
by its full path.

macOS/Linux can copy the same example into `.local`, edit it, and export absolute
`TUX_POC_CONFIG` and `TUX_POC_DATA_DIR` paths. Use a user-private state directory.
Without an override, state is under the platform's local application-data directory
in `TuxletPoc`. SSH keys, operation records, worker logs, cached notices, and contexts
live there; tokens remain in Azure CLI's credential handling, not this state.

### Standalone setup (no admin app)

Use the same runtime config and environment as above, but explicitly opt out of
administration. These are the relevant fields, not a complete replacement config:

```json
{
  "standalone": true,
  "admin": null
}
```

For a fresh configuration in the PowerShell terminal above:

```powershell
if ($null -ne $Cfg.admin) {
    throw "Use a separate standalone config with admin=null; do not discard an existing API configuration."
}
$Cfg | Add-Member -NotePropertyName standalone -NotePropertyValue $true -Force
$Cfg | ConvertTo-Json -Depth 20 | Set-Content $env:TUX_POC_CONFIG -Encoding utf8NoBOM
az login --tenant $Cfg.tenantId
az account set --subscription $Cfg.subscriptionId
az extension add --name bastion
tux auth status
```

Skip `tux bootstrap` and continue with
[provisioning, onboarding, and VM creation](#provision-onboard-yourself-and-create-ubuntu).
No API app registration/consent, ACR, Container App, or service managed identities
are required or created. The reserved bootstrap RG name stays in the config, but
standalone setup does not create that group. `Microsoft.Compute` and
`Microsoft.Network` must be registered in the subscription; have an authorized
operator register them if needed. The API-only `Microsoft.App` and
`Microsoft.ContainerRegistry` providers are not needed.

Azure still enforces resource creation, quota, and access. The onboarding operator
needs permission to assign the user roles, in addition to creating resources; with
administration enabled it must also create the API's custom role, which fails in a
tenant already at the custom-role limit. Subscription Owner is sufficient; Contributor alone
cannot assign roles. Standalone mode does not bypass this requirement, tenant checks,
resource ownership checks, SSH owner checks, or destructive confirmations.

`create --dry-run` still resolves Azure inputs, but does not check or reserve a
VM-limit slot. Both preview and create return `"standalone": true` and
`"vmLimit": {"enabled": false}`, without inventing usage counts. `doctor` reports
the API as explicitly disabled, not unavailable. `bootstrap`, `limits`, and
`maintenance` commands fail clearly in this mode rather than reporting fake success.
Point VS Code's `tuxletPoc.configPath` at this same config; no extension-specific
mode switch is needed.

The default (including older configs with no `standalone` field) is `false`.
Merely leaving `admin` unset does not opt out, and a configured API failure never
falls back to standalone. Combining `standalone: true` with an `admin` object is
rejected before Azure operations.

To add administration later, set `standalone` to `false`, follow the bootstrap
section, and re-run `onboard-user` to grant the API identity access to existing user
groups. Conversely, selecting standalone does **not** revoke existing API grants,
stop a previously deployed scheduler, or delete its resources. Use the managed
configuration's `tux maintenance disable` to stop that scheduler.

### Bootstrap the administration API

This section is optional and requires `"standalone": false` (the default).

Subscription ownership does **not** imply permission to register Entra applications
or grant tenant consent. Obtain tenant-administrator assistance where policy requires it.

1. Register a **single-tenant** Entra application for the API. Record its client ID
   locally; no client secret is needed.
2. Set its manifest `api.requestedAccessTokenVersion` to **2**. Expose the application
   ID URI `api://CLIENT_ID` with the enabled delegated scope `user_impersonation`.
3. Under **Expose an API > Authorized client applications**, authorize the public
   Azure CLI client `04b07795-8ddb-461a-bbee-02f9e1bf7b46` for that scope and obtain the
   necessary consent. Do not weaken tenant policy if this is refused.
4. Install Azure CLI and its Bicep compiler (`az bicep install`) if not present.
   The signed-in administrator must be able to read the application metadata.
   Preview and explicitly confirm bootstrap from the operator terminal:

   ```powershell
   az login --tenant $Cfg.tenantId
   az account set --subscription $Cfg.subscriptionId
   $ApiClientId = Read-Host "API application's client ID"
   tux bootstrap --api-client-id $ApiClientId --source $PocRoot --dry-run
   tux bootstrap --api-client-id $ApiClientId --source $PocRoot --yes
   if ($LASTEXITCODE) { throw "Inspect bootstrap's operation record and Azure deployments before retrying" }
   $Cfg = Get-Content $env:TUX_POC_CONFIG -Raw | ConvertFrom-Json
   az extension add --name bastion
   tux auth status
   tux options admin
   ```

`bootstrap` preflights effective subscription permissions (including role-assignment
creation), not an "Owner" display-name match, so insufficient/unknown permissions
fail before anything billable is created; Azure still authorizes each write. It
registers providers and creates a tagged protected RG, a
deterministically named **private Basic ACR**, a managed identity with **AcrPull only
on that registry**, the API's own `tuxlet-admin-api` identity (Reader on the
bootstrap RG), and a single-replica Container App. ACR admin credentials
stay disabled. The registry endpoint is public-network reachable but requires
authentication; this PoC does not deploy private endpoints.

The CLI uploads an allowlisted build context (Dockerfile, .NET project/source files,
lockfiles and package/build configuration), not your `.local` settings, other checkout
contents, or build outputs. ACR builds Linux/amd64 and pushes a uniquely tagged image;
the API uses its pull identity, not a registry password. Successful deployment saves
`admin.url`, `admin.audience`, and `admin.principalId` (the API identity that
onboarding grants) into the selected CLI config. No local container engine
or registry login is needed for this path. ACR build availability/quota and package
egress still require pilot validation.

Login does not silently bootstrap. Rerunning the explicit command reconciles tagged
resources but performs a new image build; it never adopts an untagged existing RG.
Failed builds stop before API deployment and leave the previous CLI config unchanged.
Inspect `operations list/show`, the `tuxlet-registry`/`tuxlet-admin` Azure deployments,
and the state directory's `bootstrap/build.json` (registry/run ID/image) after an
interruption. `operations resume` does not replay bootstrap. Old images and bootstrap
resources are retained, including during `unprovision`; remove them deliberately.

For a local-only image check, use `podman build --platform linux/amd64 -t
localhost/tuxlet-admin:poc .` from the PoC directory (Docker works too). Restore uses
nuget.org by default; `--build-arg NUGET_SOURCE=MIRROR_INDEX_URL` is available for an
approved mirror, with lockfile hashes enforced. The automated ACR build uses the
public feed. The standalone Bicep template still supports a public image when registry
parameters are omitted; bootstrap always supplies its private registry and identity.

`admin.audience` is the resource URI requested by Azure CLI; `TUX_API_AUDIENCE` in
the Container App is the **client-ID GUID** expected in the v2 access token.
Wrong audience, wrong tenant, and application-only tokens fail closed. The CLI
sends only the API token, never an ARM token.

If consent/token acquisition fails, fix the app/tenant configuration. Cold start or
signing-key outages block only `create` (admission) and the `limits show` /
`maintenance show` status commands; retry rather than bypassing them.

### Provision, onboard yourself, and create Ubuntu

Continue in the same terminal with either standalone mode explicitly selected or
the administration API configured:

```powershell
tux provision --context poc --dry-run
$Provision = tux -o json provision --context poc | ConvertFrom-Json
tux operations show $Provision.operationId
```

Repeat `operations show` until Azure reports **succeeded**, before onboarding.
Provision creates Standard Bastion with native tunneling, a VNet, a developer subnet
and NSG, and an explicit NAT Gateway/outbound public IP. VMs themselves have no public
IP; the NSG allows SSH from the Bastion subnet and denies other inbound traffic.
**Bastion, NAT, public IPs, and disks can cost money even with VMs deallocated.**

```powershell
$ObjectId = az ad signed-in-user show --query id -o tsv
tux onboard-user tester --object-id $ObjectId --context poc --dry-run
tux onboard-user tester --object-id $ObjectId --context poc
tux configure --context poc --resource-group tuxlet-tester
tux context list
tux catalog list
tux options create
```

Allow time for Azure RBAC propagation. Onboarding is idempotent and uses explicit
object IDs; the alias determines the RG name, not the user's identity. In standalone
mode, it grants only the developer's VM, shared-network, and subnet roles; no API
identity is required or granted access. With administration enabled it also requires
`admin.principalId` from bootstrap and grants that identity its read/Run Command role
on the new RG. **Re-run `onboard-user` when enabling administration for existing
users**; until then the API cannot see their VMs, so it neither counts them toward
limits nor maintains them.

Check regional SKU availability and **Standard DASv5 Family vCPU quota** first.
The selected test size is `Standard_D32as_v5` (32 vCPUs); the public catalog defaults
to the smaller D8 size unless you supply `--size`.

The PoC deploys VMs without selecting an availability zone. SKU restrictions with
`type: Zone` therefore do not block creation; `type: Location` restrictions still
do. Missing or unrecognized restriction data is rejected. Passing the dry-run
does not guarantee capacity or quota: Azure makes the final decision at deployment.

```powershell
az vm list-usage --location $Cfg.region --subscription $Cfg.subscriptionId -o table
tux create --recipe ubuntu-dev --name tux-poc-vm --size Standard_D32as_v5 --dry-run
$Create = tux -o json create --recipe ubuntu-dev --name tux-poc-vm --size Standard_D32as_v5 | ConvertFrom-Json
tux operations show $Create.operationId
```

Wait for **succeeded**, then:

```text
tux list
tux show tux-poc-vm
tux connect tux-poc-vm --dry-run
tux ssh tux-poc-vm -- uname -a
tux connect tux-poc-vm --editor vscode
```

Use `--catalog PATH` / `TUX_POC_CATALOG` for a local copy of `recipes.json`. The PoC
accepts public Canonical Ubuntu 24.04 server images only, resolves `latest` to an
immutable image version, and records the deployment template. It does not impose
Azure Policy against callers using other ARM tools directly.

### VM limits and scheduled apt maintenance

These optional features require the administration API and `"standalone": false`.
Skip this section for a standalone PoC.

Administrators set policy as themselves; each command previews with `--dry-run`
and changes exactly one tag on the bootstrap RG after confirming that the group
belongs to this deployment:

```text
tux limits set --user default --max 2
tux limits set --user USER_OBJECT_ID --max 5
tux limits list
tux limits clear --user USER_OBJECT_ID
tux maintenance set --apt-update-hours 24
tux maintenance disable
```

Any onboarded user can check status through the API:

```text
tux limits show
tux maintenance show
```

- **Limits** count every VM in the user's onboarded Tuxlet RGs, **including stopped
  VMs**. No tag means unlimited; `0` blocks new creates. An invalid value that applies
  to a user (`limits list` flags them) blocks that user's creates rather than being
  ignored. Lowering a limit never stops or deletes VMs.
- `create --dry-run` reports `vmLimit` usage. A real `create` requests admission for
  the exact name before generating a key or deploying; refusal, an unreachable API,
  or unknown inventory stops it with no VM created. Admission is serialized in the
  single API replica and reserves the slot for 15 minutes; retrying the same name
  reuses it.
- **Maintenance** runs `apt-get update` (package indexes only, **no upgrades**,
  installs, or reboots) through Azure Run Command on running Linux VMs in onboarded
  RGs, at most four at a time. Stopped VMs are skipped and never started.
  `maintenance show` reports counts and times, not guest output.

Limitations: limits coordinate Tuxlet creates only. A user with VM Contributor can
still create VMs in their RG through the portal or `az`; a hard cap would need Azure
Policy or a different RBAC boundary. Reservations and run history are in memory, so
an API restart during a create's deployment window can over-admit until Azure lists
the VM. Run Command executes as root, so the API identity is root-equivalent on
onboarded VMs. Policy edits require only tag-write rights on the bootstrap RG.

### SSH keys, preparation, and cleanup

`connect --prepare` enrolls/reuses a per-VM local ed25519 key through owner-authorized
Azure Run Command, obtains the guest host public key through that channel, and pins it.
It then verifies SSH through Bastion. It is not a no-side-effects preview; use
`--dry-run` for that. A stopped/deallocated VM is rejected: explicitly run `tux start`.
On a second workstation, repeat preparation as the same owner to enroll a new key.

Preparation usually takes one to two minutes; Run Command and the Bastion tunnel
dominate. In a human terminal, `ssh`, `connect`, `rdp`, and `yubikey` show each
stage on stderr with elapsed time: ownership check, key enrollment, worker start,
tunnel open, and SSH verification. JSON or `--non-interactive` callers get no
progress output, so stdout and error text stay machine-readable. Tools that drive
`tux` (such as the VS Code extension) can add `--progress-events` to receive each
step as a `{"progress":"..."}` JSON line on stderr; stdout is unchanged. `tux version`
reports this as the `progressEvents` capability. Create, lifecycle, delete, and
unprovision report steps the same way.

```text
tux -o json connect tux-poc-vm --prepare
tux connections list
tux connections show SESSION_ID
tux connections close SESSION_ID
tux connections prune --dry-run
```

Workers survive the preparing CLI and run in the background; on Windows, their Bastion
and SSH processes open no console windows. Callers that capture `--prepare` output,
such as the VS Code extension, get it when the connection is ready, not when it closes.
Matching ready sessions may be shared; closing one disconnects **all** its consumers.
Close waits for cleanup, including USB/IP detach, or reports an error. Unreachable
records never trigger arbitrary PID-based killing. Inspect the matching
`sessions/SESSION_ID.log` if preparation or cleanup fails. Reboot/worker crashes can
require inspecting guest USB/IP state manually.

`connections list` hides closed connections; add `--all` to include them. Records
are kept until you run `connections prune`, which removes those whose worker is gone:
closed, failed, unreachable (for example after a reboot), or still `starting` after
10 minutes. It deletes each record's log, SSH config, pinned host key, and the exact
editor Include line tux added. It never stops a process or deletes per-VM keys, so
inspect a failed record's log before pruning it.

Editor preparation adds a specific Include to your SSH config while preserving other
entries. Do not delete private keys or state while sessions use them. Do not disable
host-key verification to work around an error: inspect the VM identity, close the
stale session, and explicitly prepare again.

### RDP desktop

This installs packages on the guest; it does not build an image:

```text
tux rdp tux-poc-vm --setup
tux ssh tux-poc-vm -- sudo passwd tuxlet
tux rdp tux-poc-vm
```

Replace `tuxlet` with your configured `sshUser` if changed. Enter the password
interactively over SSH; never put it in arguments or config. Password-based SSH
remains disabled. `rdp` starts Windows `mstsc`; on macOS/Linux, or for metadata only:

```text
tux -o json rdp tux-poc-vm --prepare
```

Open the returned `127.0.0.1:PORT` in your RDP client, select **Xorg**, and sign in
as the configured Linux user. xrdp listens only on guest loopback and is reached
through SSH/Bastion. A self-signed xrdp certificate prompt may appear inside this
SSH-protected path. Keep the connection worker alive until you finish.

To forward a Windows YubiKey before opening Remote Desktop:

```text
tux rdp tux-poc-vm --yubikey
tux rdp tux-poc-vm -y --bus-id BUS_ID
```

This reuses the [YubiKey setup and selection](#windows-yubikey-to-linux) below,
including automatic guest prerequisite installation. RDP is prepared/launched only
after forwarding is ready; forwarding failure stops the command. `-y` is shorthand
for `--yubikey`, not a confirmation bypass. It also works with `--prepare`; JSON
output includes the YubiKey session under `yubikey`. Close that session separately
with `tux connections close SESSION_ID` when finished. Desktop setup/password are
still required; `--yubikey` cannot be combined with `--setup`.

### Windows YubiKey to Linux

This forwards a physical FIDO2-capable YubiKey, not your SSH agent. It can temporarily
make the device unavailable to Windows applications. Hardware acceptance must be
performed with your own key and its normal touch/PIN prompts.

1. Install **usbipd-win 5+** explicitly. In elevated PowerShell, inspect `usbipd list`
   and share only the intended Yubico device: `usbipd bind --busid BUS_ID`.
2. Keep Windows Firewall enabled with default inbound blocking. Disable the bundled
   USB/IP inbound allow rule and inspect other effective rules so TCP 3240 cannot
   be reached from the LAN/VPN. The CLI refuses an enabled USB/IP allow rule; it does
   not silently change firewall policy, share a device, or elevate itself.
3. Keep the VM running. The CLI connects through owner-authenticated Bastion/SSH
   and uses non-interactive sudo to install USB/IP tools, FIDO2 tools, ACL utilities,
   matching running-kernel tools/modules, and **Microsoft Identity Broker 3.0.3**
   (`microsoft-identity-broker=3.0.3-noble`) from Microsoft's signed Ubuntu repository.
   No manual guest package commands are needed. Preview or install separately:

   ```text
   tux yubikey tux-poc-vm --setup --dry-run
   tux yubikey tux-poc-vm --setup
   ```

   Setup-only works from any supported SSH client host and does not require a USB
   bus ID. Ubuntu 24.04 amd64 is required. Missing pinned packages, sudo failure,
   or unavailable matching modules fail visibly; the CLI neither reboots nor
   substitutes another broker version and refuses to downgrade a newer broker.
   Package installation does not prove broker login; application authentication
   still needs the user's desktop/session and normal consent/PIN/touch prompts.
4. Back on Windows, forward the device (this also performs guest setup
   before attachment, so `--setup` is optional):

   ```text
   tux yubikey tux-poc-vm
   tux connections list
   ```

   The CLI automatically selects a single supported, explicitly shared, unattached
   YubiKey. If several are eligible, an interactive terminal shows a numbered bus-ID
   picker. Non-interactive, redirected, and JSON callers must specify
   `--bus-id BUS_ID` when several keys are eligible. You can always use that option
   to select a particular key. With no eligible key, the command stops before guest
   setup and explains how to inspect/share the device. Discovery never binds a
   device, elevates, or changes firewall policy. Dry-run does not inspect hardware.

   `tux options yubikeys --output json` returns eligible `busIds` after checking
   host prerequisites, without starting a session. The VS Code PoC uses this for
   its native multi-key picker and provides **Forward YubiKey**, **Open Remote
   Desktop with YubiKey**, and **Stop YubiKey Forwarding** actions.

The worker creates a loopback-only reverse SSH forward of TCP 3240, imports only
that bus ID, grants the guest owner access to its HID nodes, and requires a successful
FIDO2 device probe before reporting ready. Verify `fido2-token -L` in the guest and
exercise your intended Linux FIDO2 application (for example through the RDP desktop).

Close the returned YubiKey session with `tux connections close SESSION_ID`; then
unshare the host device explicitly with elevated `usbipd unbind --busid BUS_ID`.
If cleanup failed, inspect `sudo usbip port` in the guest and detach only the matching
import. Do not detach unrelated devices. Raw USB/IP must never be exposed publicly.

### Recovery, lifecycle, and safe teardown

```text
tux stop tux-poc-vm --dry-run
tux stop tux-poc-vm
tux show tux-poc-vm
tux start tux-poc-vm
tux restart tux-poc-vm
tux operations list
tux operations resume OPERATION_ID
```

Stop deallocates compute. Resume **reconciles**, never blindly resubmits mutations.
ARM deployments report their actual status. Start/stop/delete can prove the requested
final state; interrupted restart/onboarding/teardown remains unknown when completion
cannot be proven. Inspect recorded inputs and Azure before explicitly reissuing.
Do not start concurrent creates of the same name from different workstations.

On one workstation, concurrent `tux` commands lock per resource rather than globally.
Commands on different VMs or resource groups run side by side, and listing or
inspecting operations never waits. A second change to the **same** VM, group, or
setup fails fast with "Another Tuxlet command is already changing ..."; wait for the
first one (`tux operations list` shows work in flight). Concurrent connections to one
VM wait for the first preparation and then share its ready session. Short local-state
updates wait up to a minute instead of failing. `operations show` never reconciles
an operation that another running command still owns.

```text
tux delete tux-poc-vm --dry-run
tux delete tux-poc-vm --yes
tux -o json unprovision --context poc --dry-run
tux -o json unprovision --context poc --include-vms --dry-run
```

Review the exact resource IDs and VM disk/NIC delete policies. Without `--include-vms`,
dependent VMs block teardown. Unmanaged or other-context dependencies always block.
Only after reviewing the appropriate plan:

```text
tux unprovision --context poc --yes
```

Use `--include-vms --yes` only when intentionally deleting the listed managed VMs.
VM-created OS disks/NICs have Delete policies; attached data disks follow their actual
Azure policy. Teardown never sweeps arbitrary tagged disks/resources, avoids deleting
cascaded NICs twice, and rechecks ownership before deletion. Unknown/orphan dependencies
can require manual inspection rather than unsafe automatic deletion.

Bootstrap/API resources, RG containers, unowned resources, unrecorded/pre-existing
role assignments, and the administration API's subscription-level custom role definition are retained.
Review remaining resources and charges in Azure afterward. Remove the bootstrap
deployment and retained grants manually only when the pilot is finished and their
ownership has been checked.

## Optional enterprise integrations

Leave `"enterprise": {}` for no telemetry or notice traffic. These providers are
independent of standalone mode. The administration API (VM limits and maintenance)
is selected separately; when enabled, its failure still blocks creates.

In private runtime config, set `applicationInsightsKey` (a GUID) or preferably
`applicationInsightsConnectionString` with `InstrumentationKey` and `IngestionEndpoint`.
Key-only configuration uses `https://dc.services.visualstudio.com/v2/track`.
The bounded, best-effort event is `tuxlet.command`, with only `command` family and
`result` (`success`/`failure`) plus timestamp/routing key. No arguments, IDs, errors,
tokens, guest passwords, or key material are included. Network transport still
exposes the usual source IP to the configured endpoint. Review organizational
telemetry policy before enabling it.

Set `noticesUrl` only to an operator-trusted HTTPS JSON feed. Redirects are rejected,
refresh is bounded to three seconds/1 MiB, and invalid refreshes preserve a valid
cache. A minimal feed shape is:

```json
{
  "schemaVersion": 1,
  "publishedAt": "2026-01-01T00:00:00Z",
  "notices": [{
    "id": "pilot-news",
    "revision": 1,
    "kind": "announcement",
    "severity": "info",
    "status": "active",
    "title": "Pilot notice",
    "message": "Example only; replace dates before publishing.",
    "scope": {"context": "poc"},
    "affectedOperations": ["create"],
    "startsAt": "2026-01-01T00:00:00Z",
    "updatedAt": "2026-01-01T00:00:00Z",
    "expiresAt": "2026-01-02T00:00:00Z",
    "detailsUrl": "https://example.org/status"
  }]
}
```

Kinds: `outage`, `maintenance`, `announcement`; severities: `error`, `warning`, `info`;
status: `active` or `resolved`. Scope optionally includes subscription ID, context,
and region. Expired/future notices are hidden. The deliberately expired example does
not produce an always-on demo banner.

`tux notices list` refreshes explicitly. Normal human CLI commands read only the
cached feed and put notices on stderr; JSON/JSONL stdout stays clean. Dismiss an
announcement/resolved incident with `tux notices dismiss ID --revision N`, and restore
with `tux notices reset`. Active outages/maintenance cannot be dismissed. State is
shared with the extension by provider/ID/revision. Disabled, fresh, stale, and
unavailable remain distinct; provider failures do not change a successful VM result.

## Evidence and remaining pilot checks

Local Windows verification passed the Rust workspace suites (including Azure
contract tests), 36 editor tests, and 347 .NET tests (192 F# core, 155 C# host),
strict Clippy and formatting checks, and release builds of the CLI and API.
Coverage includes strict Azure process doubles, a fake administration API,
signed-token checks, VM-limit admission and apt-maintenance scheduling against a
stubbed ARM endpoint, template/teardown safeguards,
state/recovery, connection cleanup, and notice behavior. The published API's health,
anonymous/malformed-request rejection, and invalid-configuration startup failures,
Bicep compilation, and both guest scripts' Bash syntax were also checked locally.
The Linux/amd64 container image was built with Podman and run locally: it starts as
the non-root `app` user on port 8080, passes the same HTTP smoke checks, and exits 1
on missing configuration. These are not cloud or hardware acceptance results.
The bootstrap command's Azure process-double tests and compiled registry/API Bicep
cover the new private-registry path locally. The guest installer also passes an
isolated Ubuntu command-double suite for fresh/repeated setup and failure cases;
these checks do not install real packages or exercise a real kernel/USB device.

Standalone CLI contract coverage exercises fresh provisioning, onboarding,
configuration, VM submission/reconciliation, and connection preview without any
API calls or API role grants. It also covers mutation-free previews, explicit
disabled-policy errors, conflicting configuration, and preservation of Azure
identity/ownership checks and managed-mode admission failures. These use strict
Azure doubles and temporary local SSH keys, not live resources or tunnels.

**Not established by local tests:** actual Entra consent and Azure RBAC propagation,
regional SKU/quota, ARM/Bastion deployment, registry push/pull and Container Apps
execution, SSH/RDP desktop use, real YubiKey attachment, or native macOS/Linux
runtime behavior.
Run the cloud steps deliberately, include a second non-admin principal for negative
access tests, and record those outcomes before expanding the pilot.

Known PoC limits: Azure public cloud only; VM limits are not a hard Azure cap;
in-memory reservations/maintenance history; `apt-get update` only (no upgrades);
no automatic destructive replay or cross-workstation distributed locking; no bundled
installer/VSIX; no automatic Entra app registration/consent; no automatic API/cloud/hardware
validation. Resource deletion is conservative, not a subscription or RG wipe.
