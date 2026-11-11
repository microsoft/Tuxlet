---
status: draft
owner: Pending
---

# Central-subscription proof of concept

## Sources and decisions

- User direction in the 2026-11-03 planning conversation: use the operator's central
  subscription, a lightweight Container App for administration and central APIs,
  the CLI ADR's operations, Bastion, and a basic Ubuntu 24.04 image. Base the clients
  on the Rust demo. Initially exclude an image pipeline, AI doctor, and RDP. Make Application
  Insights telemetry and the banner system optional enterprise integrations.
  Follow-up direction confirms the CLI language pivot to Rust, every core operation
  working without VS Code, and BYO subscriptions/private images as later capabilities.
  The central-subscription implementation must be reusable in those later contexts.
  Authority: explicit scope direction, not approval of this draft's detailed contracts.
- Subsequent user direction in the same conversation: implement an autopilot PoC
  in a **new demo folder**, restore RDP, use owner-only SSH keys over Bastion as in
  the inspected reference, and finish with local-only tests and operator instructions.
  Centralize only needs such as administration permission checking; use existing
  Azure permissions (subscription Owner is an example), not a new Entra admin group.
  Preserve the bootstrap/deletion boundary; use a local JSON recipe catalog.
- Further user direction: write the Container App administration service in **C# and
  F#** rather than Rust, modeled on the F# patterns in the user's Stargate
  repository. That change preserved the then-current authorization contract;
  the later direction below supersedes that contract. The CLI stays Rust.
  Windows-to-Linux USB/IP is the requested YubiKey reference behavior.
  Authority: explicit implementation/scope authorization, not blanket spec approval,
  cloud execution authorization, or permission to publish private test configuration.
- User direction on 2026-11-04: remove the API's duplicate Azure-role validation
  because Azure will reject unauthorized operations made by the client. Give the
  API a central policy duty: allow administrators to limit the number of VMs per
  user. This supersedes the earlier permission-only API requirement, not Azure's
  own authorization or the requirement to protect policy changes.
  Authority: explicit responsibility change. The enforcement boundary, counting
  rules, and policy-administration contract below were then proposed clarifications;
  the user was unavailable to answer the enforcement-boundary question.
- Further user direction on 2026-11-04: the administration app also periodically
  runs `apt update` on VMs as a maintenance feature. The user asked the agent to
  work autonomously and make good decisions while unavailable.
  Authority: explicit feature and implementation authorization. The detailed
  policy-storage, admission, and maintenance choices below are agent-made PoC
  implementation choices recorded for review, not human approval of them.
- Further user direction on 2026-11-04: implement a standalone PoC mode without
  deploying the admin app; maintenance and VM limits are not essential.
  Authority: explicit implementation and optionality direction. The config
  field and disabled-capability details below are implementation choices, not
  approval of the entire draft or authorization to deploy.
- [CLI Commands](../adr/2026-11-03-cli-commands.md#considered-options),
  revision `9bbd90e`. Authority: proposed ADR; its Decision Outcome is still empty.
- [Architecture rollout phases](../internal/tuxlet-architecture.md#11-rollout-phases)
  and [multi-user model](../internal/tuxlet-architecture.md#9-multi-user-access-model-proposed),
  revision `e5c2021` plus an uncommitted wording correction inspected as a working-tree
  draft. Authority: design proposal. Its initial central-subscription phase supports
  this scope, but its overall BYO-subscription architecture is not the PoC deployment model.
- [Client commands](../internal/tuxlet-client-architecture-proposal.md#commands),
  [administrator teardown](../internal/tuxlet-client-architecture-proposal.md#administrator-infrastructure-teardown),
  and [notices](../internal/tuxlet-client-architecture-proposal.md#outage-and-announcement-banner),
  revision `e5c2021`. Authority: design proposal, not accepted architecture.
- [Rust CLI](../../demos/tuxlet-cli-rust/crates/tux/src/cli.rs),
  [mock service](../../demos/tuxlet-cli-rust/crates/tuxlet-core/src/service.rs), and
  [VS Code CLI adapter](../../demos/tuxlet-cli-rust/vscode-extension/src/tux.ts),
  inspected at revision `d2a6e59`. Authority: implementation evidence for the
  client baseline; simulated behavior is not a production contract. The separate
  [PoC implementation](../../demos/tuxlet-poc/README.md) is a working-tree experiment,
  not an accepted replacement for the architecture proposals.
- [Public-ready contribution policy](../../CONTRIBUTING.md#what-belongs-in-this-repo).
  Authority: existing repository policy. The separately inspected prototype is
  reference material, not an approved source of redistributable code or private
  deployment configuration.
- Public implementation references, reviewed for this draft:
  [Bastion native clients](https://learn.microsoft.com/en-us/azure/bastion/connect-vm-native-client-linux)
  and [Application Insights connection strings](https://learn.microsoft.com/en-us/azure/azure-monitor/app/connection-strings).
  These describe platform behavior, not acceptance evidence for this PoC.

The user-directed Rust baseline and central subscription differ from the
TypeScript/BYO proposals. This spec scopes a PoC; it does not rewrite those human-owned
designs, accept the CLI ADR, or settle the eventual BYO architecture.

## Outcome and scope

An onboarded developer can use the Rust `tux` CLI or its thin VS Code client to
create a real Ubuntu 24.04 VM, inspect and manage it, and connect over SSH through
Azure Bastion. An authorized administrator can prepare shared infrastructure,
onboard users, inspect subscription inventory, and safely tear down owned resources.

The optional Container App provides central VM-limit admission and scheduled
package-index maintenance rather than preauthorizing ordinary Azure resource
operations. Explicit standalone mode supports the core Azure workflow without
that app or its two capabilities. The working-tree PoC is verified only by local
tests so far.
Optional enterprise integrations are separate capabilities: neither telemetry nor
banners is required for VM operations.

Explicit PoC exclusions: BYO subscription onboarding, private images, an image build
pipeline and AI-assisted diagnosis. RDP was restored by subsequent user direction.
BYO and private images are deferred, not
rejected product directions. The removed TUI is not reintroduced. Ordinary
deterministic `doctor` checks remain in scope.

Proposed additional boundaries for review: one configured deployment/tenant and
an initial region, no warm pools, legacy VM migration, package upgrades or other
maintenance beyond the requested `apt update`, image customization pipeline,
administrative website, or general-purpose plugin marketplace. These are scope
recommendations, not new accepted decisions.

## Requirements

### Build on the Rust clients

Build `demos/tuxlet-poc` from the existing Rust CLI/core and its CLI-backed VS Code
extension, preserving the original demo as requested. Do not start a new TypeScript
Azure client. Keep shared contracts and intended UI
behavior, while replacing simulated service calls, progress, and SSH terminals.
Live mode must never return fixture data or fall back to mock success after an error.
Keep any remaining mock backend explicitly identified and isolated for demos/tests.

Every core operation, including administration, authentication, connection management,
and optional integration access, must be usable through the Rust CLI alone.
Only explicitly requested editor launching requires an editor installation.
VS Code must not own essential credentials, configuration, or session state.

Origin: user-confirmed Rust pivot and standalone CLI requirement; Rust demo evidence;
client proposal goals.

### Run without the administration service

The operator can deliberately select an API-free mode for the PoC, shared by the
Rust CLI and VS Code through the same runtime config. This is still the real Azure
backend, not the offline mock. Core provisioning, onboarding, creation, lifecycle,
connections, and teardown must not require an admin app deployment in this mode.

The implementation uses `"standalone": true` with `"admin": null`. Missing or
false `standalone` preserves the API-enabled behavior, including failure when a
required API is missing or unavailable; there is no automatic fallback. Reject a
standalone config containing an admin object before external operations, rather
than silently ignoring a configured policy service.

In standalone mode, onboarding grants only the existing developer roles and does
not create or grant an API role. Creation skips only central VM-limit lookup and
admission; it still validates tenant, subscription, user ownership, region, image,
and SKU, and Azure authorizes the actual deployment and enforces quota. Preserve
operation journals, dry-run safety, destructive confirmations, and owner-only
Bastion/SSH setup. No API app registration, service image registry, Container App,
or service managed identities are needed for a fresh standalone deployment.

Report limits and scheduled maintenance as unavailable, not unlimited usage or
successful maintenance. `create` and its preview expose `standalone: true` and
`vmLimit: {enabled: false}` with no fabricated counts; `doctor` explains the API is
explicitly disabled. `bootstrap`, `limits`, and `maintenance` commands reject
execution and preview before external calls. Optional telemetry/notices remain
independently configurable.

Selecting a local standalone config does not revoke existing service grants or
stop a previously deployed scheduler. To enable administration later, explicitly
leave standalone mode, bootstrap/configure the app, and re-run onboarding to grant
its identity access to existing user groups.

Origin: explicit 2026-11-04 standalone-mode request and confirmation that limits
and maintenance are nonessential; concrete configuration/output choices are
agent-made PoC implementation details.

### Keep deployment and image boundaries reusable

Represent deployment identity and resource scope as validated context data: tenant,
subscription, region, resource ownership, administration endpoint, and enabled
capabilities. Do not scatter operator-specific subscriptions, tenant checks, endpoint
constants, or image references through CLI/core behavior.

Parameterize the shared infrastructure and administration-service deployment artifacts
so the same implementation can later be deployed into a different subscription.
Keep the administration/authentication interface separate from a particular hosted
endpoint. This does not implement a second BYO mode or decide whether future BYO uses
the same hosted API or another administration adapter.

Resolve a recipe into an image reference through a narrow interface. Implement only
the public Ubuntu image source now; allow a later gallery/private-image source without
rewriting VM lifecycle or the editor. Do not build that source, its authorization,
or an image pipeline in this PoC.

Origin: explicit user direction to make the central approach reusable for later BYO
and to defer private images; proposed minimal interface/parameterization details.

### Constrain operations to the central subscription

The operator configures the PoC tenant and subscription in deployment/context data.
For this release, contexts select approved resources within that deployment, not
arbitrary BYO subscriptions. Validate supplied subscription selectors and full
resource IDs against the selected trusted deployment before acting; reject
out-of-deployment targets even when the caller can access them elsewhere.
This is a configured PoC boundary, not a hard-coded global subscription restriction.

Name resolution must be unambiguous. Administrative full-resource-ID operations
retain their exact target. Ownership tags are metadata, not authorization.

Origin: user-directed central subscription; CLI ADR; proposed scope-validation clarification.

### Enforce administration at the service boundary

**Revised user-directed split:** remove `/v1/admin/authorize` and its prerequisite
calls for provisioning, onboarding, teardown, inventory, and VM lifecycle actions.
Do not replace them with another role-name or effective-action precheck. All ARM
mutations continue in the CLI as the signed-in user; Azure authorizes each actual
request and any denial is surfaced to the user. An unavailable policy API must not
block unrelated reads, start/stop/restart/delete, or connections.

Removing duplicate Azure authorization does not remove deployment/tenant validation,
ownership checks, destructive confirmation, or API authentication. The API still
authenticates callers for central policy operations. A caller must not be able to
change another user's limit, choose an arbitrary owner identity to avoid a limit,
or grant themselves policy-administration authority.

Administrator policy changes need a protected write path; do not infer that every
authenticated user may edit limits. The existing Azure-grant model remains the
source of authority for direct Azure operations, not a hard-coded role display
name or new application-managed administrator list. The existing per-user VM,
shared-network, and subnet grants are not widened by this change.
No privileged VM-provisioning proxy is introduced by this draft.

**Implemented PoC policy-write path, pending review:** policy values are tags on
the protected bootstrap resource group. Administrators change them directly with
their own Azure identity through `tux limits` and `tux maintenance`; Azure authorizes
each tag write, and the API has no write route. Before writing, the CLI confirms the
group carries this deployment's ownership tag. Policy authority therefore equals
Azure tag-write authority on that group. Onboarded developers receive no rights
there, but subscription-wide Contributors or Tag Contributors also qualify.
`options admin` reports a permission hint for UI only, never an authorization decision.

Origin: 2026-11-04 user-directed responsibility change, preserving the earlier
direct-user-Azure boundary; the tag-based write path is an agent-made PoC choice.

### Let administrators limit VM counts per user

When administration is enabled, administrators can configure a maximum number of
VMs for a user. The central API
owns the policy contract; the Rust CLI and its thin VS Code client use the same
policy rather than independently configured local limits. Reading a limit and
changing it are distinct capabilities. Keep policy durable across API restarts and
identify the subject using a stable tenant/user identity, not a display name.

**Implemented PoC contract, pending review:**

- A `TuxletVmLimit` tag sets the default and `TuxletVmLimit-<user object ID>`
  overrides it for one user; values are 0–1000. With neither tag the user is
  unlimited, the explicit choice for an unset policy. Tag names are matched
  case-insensitively. An invalid applicable value fails closed rather than being
  ignored.
- Count every VM, including stopped/deallocated VMs, in the caller's onboarded
  Tuxlet resource groups. These are the groups this deployment tagged with
  `TuxletOwner` equal to the caller's token object ID at onboarding. Onboarded
  developers cannot rewrite those tags. The API counts only from its own Azure
  reads; it ignores any client-supplied count or owner.
- `create` requests admission for the exact VM name and the caller's resource group
  before generating a key or deploying. Admission is serialized in one API replica.
  An admitted name holds a reservation for 15 minutes, and repeating the request for
  that name reuses it rather than consuming another slot. After that, the live Azure
  count includes the VM if it exists. Any refusal, API failure, or uncertain policy
  stops creation; `create --dry-run` reports usage without reserving.
- A zero limit prevents new creates. Lowering a limit below current usage does
  not stop or delete existing VMs, and does not prevent deletion to recover capacity.

Deviations from the earlier proposal, for review: reservations are in memory, so
an API restart during the deployment window can over-admit until Azure lists the
new VM. VMs in resource groups onboarded before this change are invisible to the
API until `onboard-user` is repeated, which grants its read role. No reconciliation
beyond live Azure inventory is implemented.

The existing direct-Azure model permits callers with Azure write grants to bypass
Tuxlet. These limits coordinate Tuxlet creates; they are not a subscription-wide
hard cap against `az`, the portal, or older clients. A hard cap would require a
reviewed Azure-enforced design or a different provisioning/RBAC boundary. No
decision to restrict direct Azure access has been supplied.

Origin: explicit user request for admin-configurable VM limits. Counting, admission,
failure, default, and storage details are agent-made PoC choices, not approval.

### Refresh package indexes on a schedule

When administration is enabled, administrators can enable a periodic `apt update`
on Tuxlet VMs with `tux maintenance set --apt-update-hours N` (1–720), stored as the
`TuxletAptUpdateHours` policy tag, and disable it by removing that tag. The API
reads the tag on each scheduler tick; an absent tag disables runs, and an invalid
value is reported and prevents runs.

**Implemented PoC behavior, pending review:**

- Target only running Linux VMs in onboarded Tuxlet resource groups that the API
  can read. Stopped VMs are skipped and never started.
- Run `apt-get update` with a bounded dpkg lock wait through an Azure Managed Run
  Command, with at most four concurrent runs. This refreshes package indexes only;
  it does not upgrade, install, remove, or reboot anything.
- `tux maintenance show` reports enablement, interval, policy errors, and the
  last run's counts and timing. It returns no guest output. Run history is in
  memory and resets when the API restarts.

Run Command executes as root, so the API identity is root-equivalent on every
onboarded VM. It is granted only VM read and run-command rights on each user's
resource group and has no subscription-wide access. Package upgrades remain an
open question.

Origin: 2026-11-04 user request for periodic `apt update` maintenance; mechanism,
targeting, and status details are agent-made PoC choices.

### Persist identity and context outside the editor

`auth login/status`, `configure`, and `context list/use` work without VS Code and
reflect real identity and deployment configuration. CLI and extension invocations
share the same supported per-user configuration and workflow state.

Keep tokens out of ordinary configuration, command output, and operation journals.
Use appropriate credential handling and request separate token audiences for ARM
and the administration API. Bastion tooling must use the intended tenant and identity,
not an unrelated Azure CLI login.

`doctor` reports actual prerequisites, authentication, deployment accessibility, and
connection capabilities. It does not invoke an LLM or report fixture-based success.

Origin: CLI ADR; client proposal goals; proposed credential/state clarification.

### Provision shared infrastructure and isolate users

For API-enabled deployments, the Rust CLI bootstraps subscription-level resources
for administrators, including an ACR for service images. `bootstrap --dry-run` previews
the work; execution requires confirmation or `--yes`. Login and ordinary VM commands
do not create billable resources. This explicit trigger is a conservative implementation
choice pending review, not a new accepted ADR.

Bootstrap executes as the caller and Azure authorizes its actual requests. As an
implemented PoC choice pending review, bootstrap preflights the caller's effective
subscription actions so a missing grant stops before any billable resource is
created. That preflight is fail-fast UX, not an authorization decision, and no
API precheck is used. Preview must not claim that future writes are authorized
merely because resource reads succeeded.
Create a protected bootstrap RG, private ACR with admin credentials disabled, a
pull-only managed identity, and Container Apps hosting. Build the service image in
ACR and deploy it using that identity. Preserve unrelated/pre-existing resources and
record interrupted operations without replaying them automatically.

An existing single-tenant Entra application and delegated consent remain explicit
inputs for the optional API: subscription ownership does not confer tenant
application-management rights. Standalone mode needs neither.
The existing image-pull identity receives only registry-scoped AcrPull. The API runs
as a separate user-assigned identity with Reader on the bootstrap group (policy
tags). Onboarding grants that identity a custom role on each user resource group
limited to group read, VM read, and run-command read/write. It never receives
VM-provisioning authority or subscription-wide access.

`provision` idempotently prepares context-owned shared networking and Bastion in the
central subscription. Use a Bastion SKU supporting native tunneling, with tunneling
enabled, a suitable Bastion subnet, and explicit network rules. Developer VMs have
no public IP and no direct Internet SSH ingress.

`onboard-user` resolves the intended principal, creates or reconciles a per-user
resource group, and grants only the agreed VM, subnet, and Bastion permissions.
Standalone onboarding omits the API identity role; API-enabled onboarding includes it.
Repetition must not duplicate role assignments or expand permissions. Users must
not gain rights over other users' resources merely by sharing a subscription.

Origin: user direction; proposed architecture multi-user model; public Bastion requirements.

### Deliver the scoped CLI command set

Use the ADR's command families with these explicit PoC qualifications:

- Installation/context: `version`, deterministic `doctor`, `auth status/login`,
  `configure`, and `context list/use`.
- Administration: `bootstrap`, `provision`, `onboard-user`, `unprovision`,
  `list --subscription ID`, administrative full-resource-ID VM actions,
  `limits list/set/clear`, and `maintenance set/disable`.
- Policy status for any onboarded user: `limits show` and `maintenance show`.
  Bootstrap and all limit/maintenance commands require administration to be enabled;
  provisioning and developer onboarding work in either mode.
- Discovery: `list`/`ls`, `show`, `catalog list/show`, and `options create`.
- Lifecycle: `create`, `start`, `stop`, `restart`, and `delete`.
- Connectivity: `connect`, `connect --prepare`, `connect --editor vscode`,
  `ssh`, `rdp --setup`, `rdp [--prepare]`, and `connections list/show/close`.
- Recovery: `operations list/show/resume`.
- `yubikey --bus-id` forwards a selected Windows YubiKey over the managed SSH path;
  it is not treated as hardware-validated merely because SSH or local tests work.
- `notices list` is available through the optional notice capability, with an
  explicit disabled result when no provider is configured.

Preserve useful existing shell completions. Exclude AI-doctor actions from the live
client surface. Machine-facing additions include `options admin` and per-revision
`notices dismiss/reset`; live actions must not return simulated success.

Origin: CLI ADR plus explicit user exclusions and optional-banner direction.

### Create and manage plain Ubuntu environments

The initial recipe defaults to a public Canonical Ubuntu 24.04 LTS Marketplace image.
Resolve and record the actual image version, region, VM size, and resource IDs.
Do not depend on a private gallery or create an image build/replication pipeline.
The recipe catalog is local JSON, not remotely updated. Desktop packages are
installed only by the explicit RDP setup command, not baked into a custom image.

`catalog` and `options create` describe this supported recipe and valid configuration,
not the demo's multiple fictional recipes. Real inventory reflects Azure state,
including intermediate or failed states. `stop` deallocates compute; `restart`
does not recreate storage.

An administrator's subscription inventory includes authorized unmanaged VMs as
described by the CLI proposal. Seeing one does not make it owned by Tuxlet or eligible
for context-wide teardown.

Origin: user-directed default Ubuntu image and later private-image support; CLI ADR;
client administrator-inventory proposal.

### Make previews and destructive actions trustworthy

`--dry-run` resolves the proposed action, scope, blockers, and resource consequences
without mutating cloud resources, writing SSH/configuration changes, or starting
tunnels. Missing access or unknown ownership is an error, not an empty successful plan.
Execution revalidates the target rather than trusting a stale preview.

Deletion reports removed and retained resources. Shared-infrastructure teardown is
blocked by dependent VMs unless `--include-vms` is explicitly selected. Full teardown
includes only resources proven to belong to that context; it is not a subscription
wipe. Preserve unrelated VMs, resources, resource groups, and role assignments.

Preserve the operator subscription, the API/bootstrap resources, and optional central
telemetry/feed resources during context teardown. Destructive execution needs the
documented confirmation or `--yes`; `--non-interactive` never prompts or implies consent.

Origin: CLI ADR; administrator-teardown proposal; proposed bootstrap preservation clarification.

### Recover real long-running operations

Long-running commands return or expose durable operation references. Record enough
local workflow and Azure operation/deployment information for `operations list/show/resume`
to reconcile after a CLI exit, extension restart, or network failure.

Retries and resume inspect actual Azure state and must not blindly recreate VMs,
role assignments, or networking. Report partial failure and indeterminate outcomes.
Only report completion after observing it; simulated percentages are not real progress.
The policy API does not execute ARM deployment jobs. Its restart must not lose
capacity policy or reservations, or cause an existing deployment to be replayed.
Start/stop/delete reconcile the desired final state. A running VM does not prove a
restart completed; interrupted restart/onboarding/teardown remains indeterminate
with recorded intent for manual inspection rather than destructive replay.

Origin: CLI ADR recovery commands; client delay/idempotency goals; proposed durability clarification.

### Provide Bastion-backed SSH and editor sessions

Use real Bastion tunnels and OpenSSH, usable from the CLI without VS Code. Return
structured connection metadata for the extension, which can launch Remote-SSH
without implementing Azure operations itself.

Own connection processes independently of a short-lived CLI invocation. Track and
reconcile resource identity, readiness, local ports, and consumers; share supported
sessions safely and close only the requested, verified owned processes. An extension
refresh must not kill another terminal's connection.

Keep private keys local, protect them with platform-appropriate permissions, preserve
unrelated SSH configuration, and do not disable SSH host-key verification. Handle
port conflicts, authentication failures, and interrupted workers explicitly.

**PoC behavior:** prepare means no terminal/editor launch, not no side effects.
Reuse or create a local per-VM SSH key, enroll its public half using owner-authorized
Azure Run Command, and pin the guest host key obtained through that authenticated
channel. Another workstation enrolls its own key through the same owner check.
Require an already-running VM; do not start compute implicitly.

Origin: CLI ADR; client Bastion goals; proposed session-lifetime and credential clarifications.

### Provide an explicit RDP desktop setup

`rdp --setup` explicitly installs XFCE/xrdp on Ubuntu 24.04. RDP listens only on
guest loopback and is carried over SSH through Bastion; no public RDP ingress is
added. The owner sets a guest password interactively over SSH using `sudo passwd`
for the configured guest user. Never pass or persist that password in CLI arguments,
configuration, journals, or telemetry. Preparation returns a verified local listener;
Windows can launch its native RDP client, other hosts use their chosen client.

Origin: explicit user direction to restore RDP; narrow PoC transport/setup choice.

### Forward Windows YubiKeys to Linux guests

Forward a selected FIDO-capable Yubico USB device from Windows using usbipd-win 5+
and a loopback-only reverse SSH forward over Bastion. Linux imports it with USB/IP
and verifies access with FIDO2 tooling. This is not SSH-agent or PIV/GPG forwarding.
Host sharing/elevation/firewall preparation is explicit; never expose raw USB/IP
to the LAN. Scope guest device ACLs and detach to that imported device.

User-directed adjustment: before forwarding, connect as the owning user over the
managed SSH path and install the Ubuntu 24.04 USB/IP, FIDO2, ACL and matching-kernel
dependencies, plus Microsoft's `microsoft-identity-broker` version `3.0.3-noble`
(upstream 3.0.3), from authenticated package repositories. `yubikey --setup` performs
only guest setup and needs no attached host device. Dry-run installs nothing.
Unsupported OS/architecture, missing pinned packages, sudo failure, or unavailable
kernel modules must stop setup with an actionable error. Repeated setup must not
silently upgrade/downgrade the broker, reboot the VM, or claim application sign-in
or hardware forwarding was validated.

The command must report unsupported or unavailable hardware/agents clearly,
attach to the managed connection lifecycle, and stop forwarding on explicit close.
No simulated success is acceptable.

Origin: user-directed Windows-to-Linux reference behavior. The separately inspected
reference supplied behavioral evidence only; no proprietary implementation was copied.

### Keep enterprise integrations optional and separate

Provide small explicit interfaces for optional telemetry, notices, and future
enterprise API capabilities. Start with normal modules/adapters and configuration,
not a dynamic-code loader or internal-only package dependency.

Telemetry and banners can be enabled independently. With neither configured, the
base clients make no calls to those integration endpoints and show no fixture notices.
A configured provider's failure is surfaced as degraded integration status, but does
not change the result of an otherwise successful VM command.

Central VM-limit policy is selected separately from telemetry/notice providers.
Standalone mode deliberately omits it. With administration enabled, a failed or
missing API blocks new creates rather than falling back to unlimited capacity;
it does not block unrelated Azure operations.

Origin: user-directed modular enterprise integrations and optional banner system.

### Send telemetry only when configured

Allow an optional supplied Application Insights instrumentation key and prefer a
connection string when endpoint information is available. The integration owns
normalization/export behavior; there is no baked-in organizational key or endpoint.
An instrumentation key is a routing identifier, not API authorization.

The PoC uses the HTTPS ingestion API with a three-second bound; key-only
configuration uses the public `dc.services.visualstudio.com` endpoint, while a
connection string selects an explicit ingestion endpoint. The only event properties
are command family and success/failure, alongside the envelope timestamp/key.
This conservative implementation schema is not approval for wider production telemetry.
Do not include tokens, SSH material, arbitrary command contents, or identifying
resource/user data without an explicitly reviewed event schema.

Origin: user's optional telemetry-key requirement; public Application Insights guidance;
proposed privacy/export constraints.

### Show notices only when configured

Reuse the existing notice concepts and presentation through an optional provider:
trusted HTTPS JSON, scope filtering, expiry, severity ordering, per-revision dismissal,
cache/freshness reporting, and stable action placement. Keep feed hosting independent
of the API it may need to report as unavailable; no new publishing console is required.

The PoC refreshes explicitly through `notices list` and extension refresh, with a
bounded request. Normal CLI commands display cached notices only and never refresh
the feed in the VM operation path. Dismissals persist by provider, ID, and revision.
Invalid or failed refreshes do not replace a good cache or assert an all-clear.
When disabled, distinguish that state from an unavailable configured feed and hide
the notice UI. Normal commands retain clean machine-readable stdout, and feed
failures never block VM operations.

Origin: user's optional banner requirement; client notice proposal. The explicit
disabled capability is a proposed extension to the mock's feed contract.

### Keep the VS Code client thin and live

Evolve the Rust demo's extension instead of the prototype's direct Azure client.
Use CLI contracts for inventory, mutations, admin capabilities, notices, and
connection preparation. Replace the mock terminal and Remote-SSH preview with
actual connections; remove bundled AI-doctor actions from the live package.

Long-running operations must not depend on the demo adapter's fixed buffered
30-second process timeout. Use explicit operation handoff/polling or supported
streaming. Refresh views from actual results and preserve target selection.
Require a compatible locally built CLI and detect protocol/version mismatch before
invoking work. Bundled installers/Marketplace publication are outside this local PoC.

Origin: user-directed client baseline; client thin-wrapper proposal; Rust demo evidence.

### Keep delivery public-ready and cross-platform

The supported client target is Windows, macOS, and Linux. Platform-specific Azure CLI,
OpenSSH, credential, process-lifetime, and packaging behavior needs direct evidence;
successful Rust compilation alone does not prove connectivity.

Use public packages, images, APIs, and deployment artifacts. Real tenant IDs,
subscription IDs, role principals, endpoints, and telemetry configuration are supplied
at deployment/runtime rather than committed. Do not transplant prototype code with
unreviewed internal provenance.

Origin: existing public-ready policy; client cross-platform goals; user-directed Rust baseline.

## Contracts and constraints

- CLI contracts retain `--output json`, `--output jsonl`, `--dry-run`, `--yes`,
  `--non-interactive`, and explicit selectors. Preserve the existing success,
  domain/operation-error, and usage-error exit-code distinction.
- Version and capability output must distinguish real/mock execution, supported
  commands, and disabled integrations. Review changes to result schemas together
  with the extension; do not assume the mock's narrow state enums cover Azure.
- Runtime config adds a boolean `standalone` defaulting to `false`; `true` is valid
  only with `admin: null`. Create results include `standalone` and `vmLimit.enabled`.
  When enabled, `vmLimit` retains its existing `limit`, `used`, and `remaining`
  fields; when disabled it reports no usage counts.
- Central policy API contracts are versioned and authenticate the caller and
  deployment from the API token. Implemented routes: `/healthz`;
  `GET /v1/limits/me`; `POST /v1/vm-admissions` with `{vmName, resourceGroup}`,
  returning 409 for a refusal and 503 when policy or inventory is unknown; and
  `GET /v1/maintenance`. `/v1/admin/authorize` is removed, not repurposed.
  ARM operation journals remain CLI-owned. Policy is durable in Azure tags; the
  admission reservation and maintenance run state are in memory in one replica.
- ARM/RBAC remain authoritative for direct Azure access. With direct user writes,
  CLI checks alone cannot enforce quotas or image restrictions against callers using
  other Azure tools; hard policy needs Azure-side enforcement or a different API boundary.
- Proposed state split: Azure resources/RBAC/deployment operations for cloud truth;
  per-user durable context, journals, and connection records for local workflows.
  A local file or a VM tag is not an administrator-role database.
- The runtime requirement for Azure CLI/Bastion/OpenSSH is separate from the ability
  to compile the Rust binary. Installation or elevation must be explicit, not an
  unsolicited side effect of a VM action.

## Acceptance scenarios

These scenarios define pilot acceptance, not a claim that deployment acceptance
has run. The PoC README separates local evidence from remaining cloud/platform/hardware tests.

- [Rust baseline](#build-on-the-rust-clients): given live mode, when Azure fails,
  then both clients show an error rather than a fixture result.
  Given a machine without VS Code, the supported core operations still work via CLI.
  Evidence: adapter failure tests, standalone CLI checks, and extension/CLI contract tests.
- [Standalone mode](#run-without-the-administration-service): given explicit
  standalone configuration, provisioning, onboarding, creation, reconciliation,
  and connection preparation use Azure directly without API tokens or API role
  grants. Creation previews consume no capacity and create no keys or resources.
  Policy/bootstrap commands report unavailable before any external call.
  A wrong owner or failed Azure identity still prevents creation. An admin object
  conflicts with standalone configuration; absent opt-in or API outages never
  bypass managed admission.
  Evidence: configuration tests and strict Azure CLI process doubles cover the
  setup flow through connection preview locally; actual Bastion connections
  and cloud RBAC remain operator-driven pilot checks.
- [Reusable deployment/image boundaries](#keep-deployment-and-image-boundaries-reusable):
  given alternate deployment parameters and a test image-source adapter, when core
  workflows are exercised, then they use those supplied values without an operator-
  specific branch or editor change. The live PoC still rejects unconfigured deployments.
  Evidence: alternate-context contract tests, IaC parameter review, and image-resolution
  tests; not a claim that BYO or private-image onboarding has shipped.
- [Central scope](#constrain-operations-to-the-central-subscription): given a
  different subscription or an ambiguous VM name, when an action is requested,
  then it is rejected before mutation.
  Evidence: selector and API target-validation tests.
- [Administration](#enforce-administration-at-the-service-boundary): given no
  Azure-action precheck, when a direct operation is attempted, Azure determines
  access and its denial is reported without a fallback. With the policy API down,
  unrelated Azure operations still work subject to Azure access and local safety
  checks. Invalid/wrong-tenant API credentials cannot access policy operations,
  and a non-administrator cannot change limits.
  Evidence: Azure command/API call-spy tests and policy-authentication tests exist
  locally; an authorized negative-access cloud exercise of tag-write denial remains.
- [VM limits](#let-administrators-limit-vm-counts-per-user): given administration
  enabled and a configured per-user limit, creates through Tuxlet obey it in CLI and VS Code. Cases include
  zero/unset/invalid limits, stopped VMs, a lowered limit with existing VMs,
  concurrent and repeated admissions, another user's resource group, API/inventory
  outages, and an answer for a different user. Dry-run consumes no slot, and a
  refused admission creates no key or deployment. Out-of-band creates are not
  claimed to be prevented.
  Evidence: CLI contract tests against a loopback API double and API unit tests
  exist locally; an explicitly authorized two-client cloud pilot remains.
- [Package maintenance](#refresh-package-indexes-on-a-schedule): given an enabled
  interval, running onboarded VMs receive `apt-get update` and stopped VMs are not
  started; with the tag removed or invalid, nothing runs. Status shows counts
  without guest output.
  Evidence: scheduler and run-command request tests exist locally; an authorized
  cloud run against a test VM remains.
- [Identity and state](#persist-identity-and-context-outside-the-editor): given a
  standalone CLI login and configuration, when a new CLI process or extension starts,
  then it uses the intended identity/context without plaintext token persistence.
  Evidence: restart tests and platform credential checks.
- [Provisioning/onboarding](#provision-shared-infrastructure-and-isolate-users):
  given two users, when onboarding is repeated, then grants remain bounded and
  each user is denied control of the other's resources.
  Evidence: deployment idempotency and two-principal RBAC checks, including propagation handling.
- [Command coverage](#deliver-the-scoped-cli-command-set): given the approved
  capabilities, when command help and VS Code actions are exercised, then supported
  commands work and excluded features do not masquerade as available.
  Evidence: command/capability coverage and extension tests.
- [Ubuntu lifecycle](#create-and-manage-plain-ubuntu-environments): given the base
  recipe, when a VM is created, stopped, and restarted, then Azure reports the expected
  image, private networking, deallocation, and retained storage.
  Evidence: adapter tests and an explicitly authorized isolated pilot-context
  exercise in the configured central subscription.
- [Destructive safety](#make-previews-and-destructive-actions-trustworthy): given
  dependent VMs and unrelated resources, when previewing or cancelling teardown,
  then nothing changes; confirmed full teardown touches only the resolved owned set.
  Evidence: dry-run/cancellation tests, ownership-race tests, and scoped teardown evidence.
- [Recovery](#recover-real-long-running-operations): given interruption after a
  cloud mutation starts, when the client or API restarts and resumes, then it reconciles
  the existing operation without duplicate resources.
  Evidence: fault-injected workflow tests and deployment-restart exercises.
- [SSH/Bastion](#provide-bastion-backed-ssh-and-editor-sessions): given a running VM,
  when terminal SSH and Remote-SSH share a session, then both work after the preparing
  CLI exits, and explicit close cleans up only owned session resources.
  Evidence: Windows/macOS/Linux session-lifetime, stale-PID, readiness, and host-trust checks.
- [RDP](#provide-an-explicit-rdp-desktop-setup): given a running owned VM, when
  desktop setup and interactive password initialization complete, then RDP connects
  through the managed loopback endpoint without public RDP exposure.
  Evidence: local command/template checks plus an operator-driven desktop login.
- [YubiKey](#forward-windows-yubikeys-to-linux-guests): given the requested
  forwarding mode, when a remote operation requests the key, then it uses the intended
  local hardware with the agreed consent semantics, and close ends forwarding.
  Evidence: Windows-to-Linux hardware-backed checks; local tests alone are insufficient.
- [Guest setup](#forward-windows-yubikeys-to-linux-guests): given a clean supported
  guest, when setup runs, the pinned broker and matching-kernel dependencies are
  installed over owner SSH before forwarding. Repeat setup is safe; failed sudo,
  packages, or kernel readiness prevents attachment. Preview changes nothing.
  Evidence: isolated guest-script command doubles and a separately authorized VM check.
- [CLI bootstrap](#provision-shared-infrastructure-and-isolate-users): given an
  eligible subscription administrator and existing consented API app, preview
  changes nothing; confirmed bootstrap creates private registry/hosting resources,
  builds an image and saves the API endpoint only after deployment. Azure-denied
  writes, unowned existing resources, or failed builds stop with accurate partial
  results. No effective-action API precheck is used. Context teardown preserves
  bootstrap resources.
  Evidence: strict Azure process doubles, compiled IaC, and an authorized cloud pilot.
- [Optionality](#keep-enterprise-integrations-optional-and-separate): given no providers,
  each provider individually, or failed providers, when VM operations run, then
  optional outbound calls and UI match configuration without bypassing central
  VM-limit policy on creates when administration is enabled.
  Evidence: network-spy tests across the provider combinations.
- [Telemetry](#send-telemetry-only-when-configured): given no telemetry config,
  then no telemetry is emitted; given valid config or an unavailable endpoint,
  then approved events export or degrade within the reviewed bound without sensitive fields.
  Evidence: fake-exporter tests and an optional approved ingestion check.
- [Notices](#show-notices-only-when-configured): given disabled, expired, changed,
  empty, malformed, or unavailable feeds, then CLI and extension agree on visibility,
  dismissal, and freshness without affecting action results.
  Evidence: fake-clock/feed tests and UI focus/placement checks.
- [Live extension](#keep-the-vs-code-client-thin-and-live): given real CLI output,
  when a lifecycle operation exceeds the old demo timeout or a connection is opened,
  then the extension follows progress and launches real SSH rather than a mock terminal.
  Evidence: delayed-process contract tests and Extension Development Host exercises.
- [Delivery](#keep-delivery-public-ready-and-cross-platform): given a clean supported
  host, when the documented artifacts are installed, then CLI/extension compatibility,
  core lifecycle, and Bastion connectivity work without private feeds or source access.
  Evidence: public-dependency review, release builds, and cross-platform pilot evidence.

## Open questions

- Review the detailed PoC contracts before accepting them as production architecture.
  The removal of duplicate Azure permission checks, protected bootstrap,
  owner-only Bastion SSH, Windows USB/IP reference, RDP restoration, and local recipe
  catalog are no longer unanswered user decisions.
- Maintainer: confirm Tuxlet-only admission under the existing direct-Azure model,
  or require a hard cap against out-of-band Azure writes. The latter changes the
  provisioning/RBAC boundary and warrants human-owned ADR review.
  Blocks a production claim for [VM limits](#let-administrators-limit-vm-counts-per-user).
- Maintainer: review the implemented tag-based policy-write path. It lets anyone
  with tag-write rights on the bootstrap group, including subscription-wide
  Contributors, change limits and maintenance. A narrower write path would need
  its own authorization contract. Affects [policy administration](#enforce-administration-at-the-service-boundary).
- Maintainer: review the implemented counting scope (stopped VMs count), unlimited
  default when no tag is set, per-user overrides, in-memory reservations, and the
  restart over-admission window. Affects [VM limits](#let-administrators-limit-vm-counts-per-user).
- Maintainer: should maintenance also apply upgrades (for example unattended
  security upgrades), and is root-equivalent run-command access for the API identity
  acceptable? Only `apt-get update` is implemented.
  Affects [package maintenance](#refresh-package-indexes-on-a-schedule).
- Approve the minimal telemetry schema for configured-provider rollout and identify
  a trusted optional notice feed. Both remain disabled without operator configuration.
- Authorize and execute the isolated cloud pilot, including Entra consent, quota,
  two-principal isolation, macOS/Linux connectivity, and hardware-backed forwarding.
  The current instruction authorizes implementation and local-only testing.

## Review

- Approved by: Pending.
- Approval reference: Pending for this complete draft. The user separately authorized
  the new demo implementation and local testing after resolving the scope questions
  above; that does not accept a human-owned ADR or every detailed spec clause.
  The 2026-11-04 responsibility change, maintenance request, and subsequent explicit
  standalone-mode authorization are recorded here;
  the implemented VM-limit and maintenance contracts have not received human approval.
