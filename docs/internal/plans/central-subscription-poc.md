# Deliver the central-subscription proof of concept

Spec: [Central-subscription proof of concept](../../specs/central-subscription-poc.md).
Spec approval: **Pending.** The user separately authorized an autopilot PoC
implementation in a new demo folder, local-only testing, and an operator README.

This is a provisional sequencing proposal, not an implementation-ready backlog.
Review the spec before turning these slices into approved `spec-work` Issues.
The later implementation instruction is distinct from spec approval; neither it
nor this plan authorizes cloud execution, committing, or publication in this turn.
The [PoC README](../../../demos/tuxlet-poc/README.md) is the runnable operator guide.

**Reconciled after the 2026-11-04 direction:** the working-tree PoC removes the
permission-only API and implements
[administrator-configured VM limits](../../specs/central-subscription-poc.md#let-administrators-limit-vm-counts-per-user)
and [scheduled package-index maintenance](../../specs/central-subscription-poc.md#refresh-package-indexes-on-a-schedule),
verified only by local tests. Azure authorizes provisioning, onboarding, inventory,
lifecycle, teardown, and policy-tag writes directly; no client operation depends
on an API authorization gate. The agent-made contract choices and their open
questions are recorded in the spec and still need human review before these
slices become an approved backlog.

**Subsequent 2026-11-04 direction:** the user requested
[standalone mode](../../specs/central-subscription-poc.md#run-without-the-administration-service)
and clarified that limits and maintenance are nonessential. Explicit
`standalone: true` with `admin: null` now removes the API deployment, API grants,
and admission from the core PoC path. Missing/failed API configuration is not an
implicit opt-out. The operator README covers both paths; no cloud execution or
broader spec approval is implied.

## Approach and scope

### Start with the Rust demo, not a second client stack

Build a separate `demos/tuxlet-poc` from
[the existing Rust clients](../../../demos/tuxlet-cli-rust/README.md), as explicitly
requested; leave that original demo intact. This is not a production migration.
Begin with the existing `tux` and `tuxlet-core` boundaries. Add
interfaces and platform modules where real I/O is needed; do not introduce a
general-purpose plugin framework or a separate crate for every command.

The Rust CLI pivot is user-confirmed, not an open language question. All core
operations must work without VS Code; the extension is only a layer above that CLI.

Reuse the clap command structure, renderers, typed outcomes, tests, and the extension's
CLI adapter, trees, and webviews. Replace the in-memory `MockService`, tick-based
operation progress, mock SSH terminal, and preview-only Remote-SSH behavior.
Keep simulation explicitly isolated for offline tests/demos.

The reviewed prototype demonstrates public ARM provisioning, VM lifecycle, local SSH
keys, Bastion tunnel startup, and Remote-SSH launch. Its operations are coupled to
VS Code authentication/state; its private-image configuration and internally derived
helpers are not a public-ready implementation base. Use it as reference for flows,
not as code to transplant. No prototype deployment was executed during planning.

### Recommended runtime boundary

- **Rust CLI/core:** context and authentication, user-scoped Azure lifecycle,
  operation reconciliation, SSH/Bastion sessions, machine-readable contracts,
  and optional integration interfaces.
- **VS Code extension:** launch the compatible Rust CLI, render results and
  progress, manage editor UI, and request real terminal/Remote-SSH entry points.
  No independent Azure SDK lifecycle implementation.
- **Optional small Azure Container App (C# and F#):** validate delegated Entra API tokens,
  admit Tuxlet creates against administrator VM limits, and run scheduled
  `apt-get update` maintenance. Its own managed identity can read policy tags and,
  per onboarded user group, read VMs and use Run Command. It is not an ARM mutation
  proxy and performs no Azure-permission prechecks. Client mutations execute as the
  caller in the CLI; Azure enforces the final permissions and deny conditions.
- **Azure resources:** an optional separate API/bootstrap resource group, context-owned
  shared networking/Bastion, and isolated per-user VM resource groups, all in
  the configured central subscription for this PoC, not a subscription compiled
  into the clients or deployment templates.
- **Optional enterprise adapters:** Application Insights telemetry and HTTPS
  service notices, independently configured. Future enterprise API use gets
  explicit interfaces rather than hooks inside every command.

The user first confirmed central APIs only where needed, with Azure grants defining
authority, then (2026-11-04) replaced the API's permission checks with VM-limit
policy and scheduled maintenance. Client image/size checks and VM limits are not
Azure Policy: users with direct ARM grants can bypass them outside Tuxlet.

Suggested implementation tools are Bicep for Azure resources and a small HTTP service
using established async/HTTP libraries. By user direction the service is written in
C# and F#: an F# library holds the policy rules and workflows, and a thin C#
ASP.NET Core host supplies hosting, JWT validation via Microsoft IdentityModel, the
ARM client, and the maintenance scheduler. The CLI uses a single subprocess-based
Azure CLI adapter. Neither invents an Azure SDK.

### Make the central deployment reusable for later BYO

The central subscription is the first configured deployment, not a separate
implementation of the product. Keep these boundaries small and explicit:

- **Deployment context:** tenant, subscription, region, resource scopes, API endpoint,
  and capabilities are validated configuration. Apply the same target validation
  to any selected trusted deployment rather than comparing against global operator
  constants. Ship only the central deployment path now.
- **Administration provider:** the client depends on the administration contract,
  not one organization-hosted endpoint. Parameterize the API and infrastructure
  deployment so the same stack can later run in a customer subscription. Do not
  implement a second BYO adapter or decide the eventual BYO hosting model now.
- **Image resolution:** separate recipe resolution from VM creation. Implement a
  public Ubuntu 24.04 image source now; allow a later private/gallery source to
  supply the same resolved-image contract without rewriting the clients.
- **Enterprise configuration:** telemetry, notices, and future API integrations
  remain optional deployment configuration, never requirements baked into the
  generic Azure or client logic.

Demonstrate these seams using alternate test contexts, a fake image source, and
parameterized IaC review. This is future compatibility work, not delivery or testing
of real BYO onboarding/private images during the PoC.

### Bootstrap and persistent truth

Standalone deployments skip service bootstrap and begin with `tux provision`,
then `onboard-user` and `configure`. They still require the caller's Azure grants
for provisioning and developer-role assignment; no permissions are bypassed.
Existing API grants/schedulers are not removed by changing local configuration.

For API-enabled deployments, the Container App cannot authorize its own first
deployment. By subsequent user direction, `tux bootstrap` preflights the caller's
effective subscription actions
through ARM so a missing grant stops before any billable resource exists, then
creates a protected RG/private ACR, a registry-scoped AcrPull identity, and the
API's own identity. It builds the service image in ACR and deploys the API. Azure
still authorizes each write. It supports preview and explicit confirmation; login
never triggers billable bootstrap. An existing Entra application and consent remain
tenant-administrator prerequisites, not inferred from Azure Owner. Then
`tux provision` prepares shared contexts as the caller, followed by `onboard-user`.
Context teardown preserves the service and its bootstrap resources.

Use Azure resources, role assignments, and ARM deployment/operation references as
cloud truth. Persist client contexts, operation journals, and session records with
atomic updates and cross-process coordination. Tags on the protected bootstrap
group hold administrator policy values, not an authorization store: Azure decides
who may write them. Do not make a Container App's memory the only record of an
in-flight client operation; its in-memory admission reservations and maintenance
history are documented PoC limits.

For the first connection path, use supported Azure CLI Bastion tunneling and OpenSSH
under a Rust-owned session lifecycle. An on-demand worker can outlive the invoking
CLI; a permanent machine-wide daemon is not assumed. Verify readiness, ownership,
and shared-consumer cleanup on all supported hosts.

### PoC limits and review gates

Default to a single public Ubuntu 24.04 recipe. Defer BYO onboarding and private
images while preserving the boundaries above. No image pipeline, AI doctor, or TUI
is included. RDP was explicitly restored: install XFCE/xrdp on demand and carry
loopback RDP through SSH/Bastion. YubiKey uses the requested Windows usbipd-to-Linux
USB/IP reference behavior, not SSH-agent forwarding. Keep deterministic diagnostics.

Keep the existing optional banner model/UI where useful, but replace fixture feeds
with a configured provider. With no feed, hide banners and report the capability as
disabled. Telemetry and notices are independently optional. Administration may be
explicitly disabled for the standalone PoC; when enabled, admission never fails open.

Before production adoption or a wider rollout, a maintainer must:

- Review and approve the spec, including its proposed PoC deferrals.
- Review the implemented caller-identity/RBAC details and pilot access evidence.
- Validate owner-only key enrollment, pinned host keys, stopped-VM rejection, and
  workstation recovery in the actual deployment.
- Validate Windows-to-Linux forwarding with real hardware.
- Approve telemetry fields/export configuration and a notice-feed trust model.

The trust boundary, central-subscription tenancy, and enterprise-extension boundary
meet the repository's ADR test. Capture their rationale through human-owned ADR
review; do not silently mark the current CLI ADR or design proposals accepted.

## Work slices

These remain proposed Issue slices for a reviewed delivery backlog, not an execution
status board. The experimental implementation was authorized separately. Dependencies
below remain technical prerequisites; their cloud acceptance evidence is not implied
by successful local tests.

### Promote the Rust client baseline and contracts

- Requirements: [Rust baseline](../../specs/central-subscription-poc.md#build-on-the-rust-clients),
  [future deployment/image reuse](../../specs/central-subscription-poc.md#keep-deployment-and-image-boundaries-reusable),
  [command surface](../../specs/central-subscription-poc.md#deliver-the-scoped-cli-command-set),
  [optional interfaces](../../specs/central-subscription-poc.md#keep-enterprise-integrations-optional-and-separate).
- Labels: `spec-work`.
- Deliverable and boundaries: derive the separate PoC from the existing clients; introduce mock/live
  backend separation, versioned capabilities, and testable deployment/admin/image/
  integration seams. Start with modules rather than speculative plugin machinery.
  Preserve CLI UX and clean JSON/JSONL output. Remove live-package AI-doctor
  affordances. No Azure operations or provider integrations in this slice.
- Dependencies: approved spec and agreed API/client contract boundary.
- Completion evidence: existing behavior tests retained where applicable; live
  failure cannot return fixtures; excluded commands and disabled capabilities have
  honest results; extension rejects incompatible CLI contracts; an alternate test
  deployment and fake image source require no client-logic rewrite.
- Issue: Not published.

### Establish standalone authentication, configuration, and local state

- Requirements: [central scope](../../specs/central-subscription-poc.md#constrain-operations-to-the-central-subscription),
  [API-free mode](../../specs/central-subscription-poc.md#run-without-the-administration-service),
  [deployment portability](../../specs/central-subscription-poc.md#keep-deployment-and-image-boundaries-reusable),
  [identity/state](../../specs/central-subscription-poc.md#persist-identity-and-context-outside-the-editor),
  [recovery](../../specs/central-subscription-poc.md#recover-real-long-running-operations).
- Labels: `spec-work`.
- Deliverable and boundaries: real `auth`, `configure`, `context`, `version`, and
  deterministic `doctor`; per-user durable context/journal/session storage; explicit
  deployment targeting and explicit standalone configuration shared with VS Code.
  Standalone skips API-token acquisition and reports limits/maintenance as unavailable.
  Proposed first authentication adapter reuses Azure CLI's
  login so Bastion and ARM use the same identity, with separate API audience tokens.
  Prove API-token acquisition and consent with that approach; if a separate public
  client is needed, review its login flow rather than passing an ARM token to the API.
  No plaintext token store or automatic elevated dependency installation.
- Dependencies: [client baseline](#promote-the-rust-client-baseline-and-contracts);
  approved identity and configuration contract.
- Completion evidence: CLI works without VS Code; restart/concurrency tests preserve
  state; wrong-tenant/ambiguous targets fail against the selected deployment rather
  than a hard-coded subscription; missing tools produce actionable diagnostics.
- Issue: Not published.

### Bootstrap the protected administration service

- Requirements: [administration](../../specs/central-subscription-poc.md#enforce-administration-at-the-service-boundary),
  [bootstrap](../../specs/central-subscription-poc.md#provision-shared-infrastructure-and-isolate-users),
  [reusable deployment](../../specs/central-subscription-poc.md#keep-deployment-and-image-boundaries-reusable),
  [public readiness](../../specs/central-subscription-poc.md#keep-delivery-public-ready-and-cross-platform).
- Labels: `spec-work`.
- Deliverable and boundaries: for API-enabled deployments, a minimal single-replica
  Container App with its own
  least-privilege managed identity, versioned policy contract, same-user delegated
  token validation, public-ready parameterized deployment artifacts, a Rust bootstrap
  command, private registry image builds/pulls, and an operator bootstrap runbook.
  No generic ARM proxy, Azure-permission precheck, or mandatory telemetry store.
- Dependencies: [client contracts](#promote-the-rust-client-baseline-and-contracts);
  Azure action requirements and developer RBAC matrix. Client authentication work
  can proceed independently against the same approved contract.
- Completion evidence: direct API requests with wrong audience/tenant fail; the
  API identity has no subscription-wide role; integration tests use fake ARM; a
  separately authorized deployment proves identity wiring.
  Bootstrap tests additionally cover permissions, confirmation, source-upload
  filtering, repeated-resource previews, build failure, and config persistence.
- Issue: Not published.

### Enforce VM limits and schedule package maintenance

- Requirements: [VM limits](../../specs/central-subscription-poc.md#let-administrators-limit-vm-counts-per-user),
  [package maintenance](../../specs/central-subscription-poc.md#refresh-package-indexes-on-a-schedule),
  [administration](../../specs/central-subscription-poc.md#enforce-administration-at-the-service-boundary).
- Labels: `spec-work`.
- Deliverable and boundaries: optional policy tags written by administrators as themselves,
  API admission before `create`, limit/maintenance status, and a scheduled
  `apt-get update` through Managed Run Command. No upgrades, VM starts, write API
  route, or claim of a hard cap against out-of-band Azure writes.
- Dependencies: [admin service](#bootstrap-the-protected-administration-service) and
  [onboarding](#provision-shared-networking-and-onboard-isolated-developers), which
  grants the API identity its per-user-group role.
- Completion evidence: CLI contract tests (refused admission creates no key or
  deployment; policy writes need the deployment-owned group), API tests for counting,
  invalid tags, concurrency, and maintenance targeting, then an authorized pilot.
- Issue: Not published.

### Provision shared networking and onboard isolated developers

- Requirements: [shared infrastructure](../../specs/central-subscription-poc.md#provision-shared-infrastructure-and-isolate-users),
  [administration](../../specs/central-subscription-poc.md#enforce-administration-at-the-service-boundary),
  [preview safety](../../specs/central-subscription-poc.md#make-previews-and-destructive-actions-trustworthy).
- Labels: `spec-work`.
- Deliverable and boundaries: `provision` and `onboard-user`, with server-side scope
  checks, repeatable Bicep/ARM deployments, shared Bastion/native tunneling, reviewed
  NSGs, per-user RGs, and minimum subnet/Bastion access. Do not grant blanket
  subscription Owner/Contributor to developers or infer membership from tags.
- Dependencies: [client auth/configuration](#establish-standalone-authentication-configuration-and-local-state);
  [admin service](#bootstrap-the-protected-administration-service) only when
  administration is enabled. Standalone onboarding skips the API custom role and
  identity grant without changing the developer grants.
- Completion evidence: repeated requests converge; duplicate role grants are avoided;
  Azure denies callers lacking the needed grants; two-user isolation and relevant
  network paths are verified; interrupted deployments can be inspected after restart.
- Issue: Not published.

### Create and discover real Ubuntu environments

- Requirements: [Ubuntu environments](../../specs/central-subscription-poc.md#create-and-manage-plain-ubuntu-environments),
  [image-source boundary](../../specs/central-subscription-poc.md#keep-deployment-and-image-boundaries-reusable),
  [central targeting](../../specs/central-subscription-poc.md#constrain-operations-to-the-central-subscription),
  [recovery](../../specs/central-subscription-poc.md#recover-real-long-running-operations).
- Labels: `spec-work`.
- Deliverable and boundaries: the single public Ubuntu recipe; truthful `catalog`,
  `options create`, `create`, `list`/`ls`, and `show`; Azure resource/image validation
  and per-user NIC/VM/disk creation through the resolved-image contract. Start durable
  operation recording with the first live mutation. No private-image adapter, image
  pipeline, warm pool, or per-create shared-infrastructure redeploy. Explicit
  standalone creates skip only central admission and report limits as disabled;
  API-enabled creates still fail closed.
- Dependencies: [onboarding/shared infrastructure](#provision-shared-networking-and-onboard-isolated-developers);
  approved image configuration and guest authentication method.
- Completion evidence: creation uses the public Ubuntu 24.04 image; invalid size/region
  inputs fail explicitly; private networking is observed; interrupted create does
  not duplicate resources when reconciled; inventory exposes actual Azure states.
- Issue: Not published.

### Complete lifecycle, administrative inventory, and recovery

- Requirements: [command coverage](../../specs/central-subscription-poc.md#deliver-the-scoped-cli-command-set),
  [lifecycle](../../specs/central-subscription-poc.md#create-and-manage-plain-ubuntu-environments),
  [previews](../../specs/central-subscription-poc.md#make-previews-and-destructive-actions-trustworthy),
  [operation recovery](../../specs/central-subscription-poc.md#recover-real-long-running-operations).
- Labels: `spec-work`.
- Deliverable and boundaries: start/deallocate/restart/delete; subscription-wide
  administrative inventory and exact resource-ID actions; `operations list/show/resume`;
  accurate removed/retained resource plans. Avoid unbounded waits and invented
  percentage progress. Do not turn unmanaged inventory into context-owned resources.
- Dependencies: [real create/discovery](#create-and-discover-real-ubuntu-environments).
- Completion evidence: state transitions and disk retention are real; preview/cancel
  cause no mutation; duplicate-name targets remain distinct; denied actions and partial
  failure are explicit; resume handles process termination and lost responses.
- Issue: Not published.

### Establish Bastion SSH and shared connection lifetimes

- Requirements: [SSH sessions](../../specs/central-subscription-poc.md#provide-bastion-backed-ssh-and-editor-sessions),
  [standalone identity](../../specs/central-subscription-poc.md#persist-identity-and-context-outside-the-editor).
- Labels: `spec-work`.
- Deliverable and boundaries: `connect`, preparation-only/editor metadata, `ssh`,
  and connection list/show/close; managed tunnel workers, readiness checks, safe
  SSH config/key handling, and shared-consumer ownership. RDP and YubiKey forwarding
  are separate slices. No host-key-check bypass or PID-only cleanup.
- Dependencies: [real environments](#create-and-discover-real-ubuntu-environments);
  approved SSH/key enrollment and stopped-VM preparation semantics.
- Completion evidence: a prepared connection survives CLI exit; actual SSH and
  Remote-SSH work; connection sharing/close is predictable; stale PIDs, conflicting
  ports, missing credentials, and mismatched Azure identities are handled on each host OS.
- Issue: Not published.

### Deliver guarded context teardown

- Requirements: [destructive safety](../../specs/central-subscription-poc.md#make-previews-and-destructive-actions-trustworthy),
  [admin checks](../../specs/central-subscription-poc.md#enforce-administration-at-the-service-boundary).
- Labels: `spec-work`.
- Deliverable and boundaries: caller-executed infrastructure-only and `--include-vms`
  unprovision plans/execution. Resolve ownership/dependencies, recheck at execution,
  journal deletions, and preserve bootstrap/API and unrelated resources. This is not
  a resource-group or subscription-wide delete shortcut.
- Dependencies: [shared provisioning](#provision-shared-networking-and-onboard-isolated-developers)
  and [lifecycle/recovery](#complete-lifecycle-administrative-inventory-and-recovery).
- Completion evidence: dependent-VM blockers, cancellation, stale plans, unknown
  ownership, interrupted teardown, and explicit full teardown are exercised without
  deleting unrelated resources or disabling the administration service.
- Issue: Not published.

### Add optional Application Insights telemetry

- Requirements: [integration optionality](../../specs/central-subscription-poc.md#keep-enterprise-integrations-optional-and-separate),
  [telemetry](../../specs/central-subscription-poc.md#send-telemetry-only-when-configured).
- Labels: `spec-work`.
- Deliverable and boundaries: one optional provider behind the shared telemetry
  interface; supplied key/connection-string configuration; approved events, redaction,
  bounded export, and visible provider errors. Prefer regional connection-string
  configuration. Verify a supported Rust export path before committing to a dependency.
  No mandatory collector or organization-specific endpoint.
- Dependencies: [client interfaces](#promote-the-rust-client-baseline-and-contracts)
  and [configuration](#establish-standalone-authentication-configuration-and-local-state);
  approved privacy schema and key-only semantics.
- Completion evidence: disabled means zero export calls; configured events contain
  only approved fields; exporter failures do not change VM outcomes or stall CLI exit.
- Issue: Not published.

### Add optional service-notice banners

- Requirements: [integration optionality](../../specs/central-subscription-poc.md#keep-enterprise-integrations-optional-and-separate),
  [notices](../../specs/central-subscription-poc.md#show-notices-only-when-configured).
- Labels: `spec-work`.
- Deliverable and boundaries: independently configurable notice provider, real feed
  retrieval/validation/cache, shared dismissal state, disabled capability handling,
  and CLI/VS Code integration using the existing models/rendering as a starting point.
  No always-on demo outage, mandatory service login, or notice publishing portal.
- Dependencies: [client interfaces](#promote-the-rust-client-baseline-and-contracts)
  and [configuration](#establish-standalone-authentication-configuration-and-local-state);
  approved feed trust/configuration contract. Independent of telemetry.
- Completion evidence: offline/invalid/empty/stale/expired/revised feeds behave
  correctly; disabled providers hide UI; notice updates preserve action placement;
  stdout and operation exit status remain unaffected.
- Issue: Not published.

### Connect the VS Code UI to live workflows

- Requirements: [thin live extension](../../specs/central-subscription-poc.md#keep-the-vs-code-client-thin-and-live),
  [command coverage](../../specs/central-subscription-poc.md#deliver-the-scoped-cli-command-set).
- Labels: `spec-work`.
- Deliverable and boundaries: replace mock terminal and preview branches, consume
  live CLI capabilities, show real operation progress and refreshed inventory,
  and retain explicit admin scope/confirmation UX. Replace the fixed buffered
  timeout strategy with the approved operation contract. UI rendering can be built
  against contract fixtures earlier; end-to-end completion requires the backends.
- Dependencies: [lifecycle/recovery](#complete-lifecycle-administrative-inventory-and-recovery),
  [Bastion sessions](#establish-bastion-ssh-and-shared-connection-lifetimes), and
  [teardown](#deliver-guarded-context-teardown).
- Completion evidence: real SSH terminal/Remote-SSH host; long operations survive
  process boundaries; normal users do not receive admin affordances; no AI doctor
  or simulation in the live flow. RDP preparation consumes CLI metadata.
  Optional-banner integration is completed
  by its separate slice.
- Issue: Not published.

### Add owner-only RDP desktop access

- Requirements: [RDP setup](../../specs/central-subscription-poc.md#provide-an-explicit-rdp-desktop-setup).
- Labels: `spec-work`.
- Deliverable and boundaries: explicit XFCE/xrdp installation, interactive guest
  password initialization, loopback-only SSH forwarding, native Windows launch and
  structured endpoint metadata for other clients. No public RDP ingress or stored passwords.
- Dependencies: [Bastion session management](#establish-bastion-ssh-and-shared-connection-lifetimes).
- Completion evidence: local command/template checks and an operator-driven desktop
  login/cleanup exercise. Local tests do not establish guest desktop compatibility.
- Issue: Not published.

### Deliver the approved YubiKey forwarding mode

- Requirements: [YubiKey forwarding](../../specs/central-subscription-poc.md#forward-windows-yubikeys-to-linux-guests).
- Labels: `spec-work`.
- Deliverable and boundaries: implement only the agreed forwarding mechanism and
  supported platform adapters, integrated with connection cleanup and diagnostics.
  Do not substitute ordinary SSH-key authentication for remote forwarding.
  Subsequent user direction adds automatic owner-SSH guest package setup before
  forwarding, including `microsoft-identity-broker=3.0.3-noble`, with a setup-only
  command and fail-closed package/kernel checks.
- Dependencies: [Bastion session management](#establish-bastion-ssh-and-shared-connection-lifetimes);
  Windows usbipd-win 5+ and Linux USB/IP/FIDO2 prerequisites, following the user's
  requested reference behavior. Hardware acceptance remains a pilot requirement.
- Completion evidence: hardware-backed remote-use and disconnect tests on the
  agreed hosts; missing/unsupported devices and agents produce truthful results.
- Issue: Not published.

### Package and exercise the complete pilot

- Requirements: [public cross-platform delivery](../../specs/central-subscription-poc.md#keep-delivery-public-ready-and-cross-platform)
  and the spec's [acceptance scenarios](../../specs/central-subscription-poc.md#acceptance-scenarios).
- Labels: `spec-work`.
- Deliverable and boundaries: locally built native CLI artifacts, a compatible development extension,
  public build/install instructions, operator bootstrap/onboarding/teardown runbooks,
  and an explicitly authorized pilot in a bounded context. Public Marketplace
  publication and wider rollout are separate authorizations.
- Dependencies: all included implementation slices and their blocking decisions.
  Optional providers must pass disabled/configured/failure tests even when the pilot
  leaves one unconfigured.
- Completion evidence: Windows/macOS/Linux builds plus actual Bastion/SSH checks;
  CLI workflows on hosts without VS Code, followed by real Extension Development
  Host use; two-user/admin permission matrix; interrupted create/resume and safe
  teardown; no private dependency/configuration leakage.
- Issue: Not published.

## Rollout and rollback

First useful vertical milestone: approve boundaries, promote the clients, establish
auth/state, explicitly select standalone mode, provision shared networking, onboard
one developer, create one Ubuntu VM, and connect through Bastion from the CLI.
Bootstrap the optional API and re-run onboarding when adding limits/maintenance.
This keeps the core integration milestone independent of policy-service deployment.

Lifecycle/recovery, RDP, guarded teardown, live VS Code integration, and the included
enterprise/YubiKey slices complete the PoC scope. Enterprise providers can be
developed independently after their interfaces/configuration exist; do not put
telemetry or banners on the create-to-SSH critical path.

Use a bounded pilot context with a named operator, cost approval, region/SKU
availability checks, and an explicit cleanup window. Shared Bastion can incur costs
even while developer VMs are deallocated. Planning does not authorize creating it.

Roll back application revisions and paired client artifacts only within the reviewed
protocol/state compatibility contract. Preserve Azure resources and operation
journals during a client/API rollback. Disable optional providers independently.
Stop new provisioning on serious failure; require an explicit reviewed teardown
plan for resource cleanup instead of automatically destroying VMs.

Distinguish local implementation/testing completion from cloud pilot acceptance.
The user requested the former in this session; the README carries the latter's
operator steps. No deployment or hardware success is inferred from local tests.

## Open questions

The blocking questions and affected requirements are recorded in the
[spec](../../specs/central-subscription-poc.md#open-questions). The API execution split,
Azure-based administration, owner-only Bastion SSH, local catalog, RDP inclusion,
and Windows USB/IP mechanism have been clarified by the user.

Also resolve during implementation design, without widening scope:

- Pilot evidence for the selected C#/F# JWT service and Azure CLI adapter.
- Interrupted synchronous-action recovery: use persisted intent and conservative
  reconciliation, not an in-memory service job or blind mutation replay.
- Release target architectures, CLI/extension protocol compatibility, and the
  minimum tested Azure CLI/Bastion/OpenSSH versions.
- The operator-managed location/configuration of the one Ubuntu recipe and optional
  feed, without committing deployment identities or internal endpoints.

**Next operator activity:** follow the PoC README's standalone or API-enabled pilot
instructions when cloud execution is authorized. Review this draft before adopting
it as a production backlog. No GitHub Issues have been published; finalized drafts
must retain the `spec-work` label and cite an actually approved spec revision.
