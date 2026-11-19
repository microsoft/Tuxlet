# Tuxlet — High-Level Architecture

Tuxlet is a fully **open-source, bring-your-own-subscription (BYO-sub)** redesign of the
old VM service. It removes the centrally hosted service and its internal
dependencies, and runs everything inside the **user's own
Azure subscription** — except a single central **Log Analytics / Monitor** observability plane
we operate for agreed fleet-health signals — using only public, open-source components.
Detailed diagnostics stay in the hosting subscription; central observability does not mean
exporting every diagnostic log. The [governing roadmap direction, dated 2026-11-18](roadmap/tdcv2-roadmap.md#diagnostics-and-fleet-observability)
defines the delivery stages and the decisions required before export.

> Supersedes the internal-dependent parts of the earlier prototype design (which relied on
> internal image hosting and centrally-managed infra).

---

## 1. Guiding Principles

1. **Fully open source.** No internal-only dependencies — no internal databases, image
   galleries, deployment pipelines, package feeds, or corp-only endpoints. Everything must be
   buildable and runnable by anyone with a public GitHub account and an Azure subscription.
2. **Minimal central footprint.** The only thing we operate centrally is a **Log Analytics /
   Monitor** observability plane (in our own subscription) for agreed fleet-health signals.
   Detailed diagnostics, compute, state and orchestration live in the hosting subscription;
   the user owns and pays for those. Central ingestion costs remain an open decision before export.
3. **BYO subscription.** The tool acts against a subscription the user provides. Auth is the
   user's own Azure identity (Azure CLI / VS Code sign-in). No shared service principals.
4. **CLI is the product; the extension is a thin wrapper.** All logic lives in the CLI/core
   library. The VS Code extension only shells out to the CLI and renders results.
5. **Config lives in GitHub, not in the binary.** Image/recipe catalogs and monitoring
   operation plans are fetched from public GitHub repos **at runtime**, because we cannot force
   users to upgrade the installed CLI. New images and new hotfix plans reach existing installs
   without a client update.

---

## 2. Component Overview

```
┌──────────────────────────────────────────────────────────────────────┐
│                          User's workstation                          │
│                                                                      │
│   ┌────────────────────┐        wraps / shells out                   │
│   │  VS Code Extension │ ─────────────────────────────┐              │
│   │  (thin wrapper)    │                              ▼              │
│   └────────────────────┘                    ┌────────────────────┐   │
│                                             │   tuxlet CLI       │   │
│                                             │  (Node/TS)         │   │
│                     ┌───────────────────────│  + tuxlet-core     │   │
│                     |                       └─────────┬──────────┘   │
│                     |                                 │              │
└─────────────────────┼─────────────────────────────────┼──────────────┘
                      |                                 |
                      |                                 |
                      | fetch catalogs / plans          │ user identity
                      ▼                                 │ (ARM tokens)
        ┌─────────────────────────────┐                 ▼
        │      Public GitHub repos    │      ┌─────────────────────────────┐
        │  • images/recipes catalog   │      │  User's Azure subscription  │
        │  • monitoring op plans      │      │                             │
        └─────────────────────────────┘      │  RG: tuxlet                 │
                      ▲                      │   ├─ VNet + Bastion subnet  │
                      │ pulled at runtime    │   ├─ Azure Bastion (Std)    │
                      │ by service           │   ├─ Service                │
                      └──────────────────────│   │   (Azure Automation /   │
                                             │   │    Functions + MI)      │
                                             │   ├─ Local diagnostics      │
                                             │   └─ Dev VMs (tagged)       │
        ┌───────────────────────────────┐    └─────────────┬───────────────┘
        │  Our's Azure subscription     │                  │
        │                               │  agreed fleet   │
        │  RG: tuxlet                   │  signals only   │
        │   └─ Log Analytics / Monitor <───────────────────┘
        └───────────────────────────────┘
```

The central path is gated by the export decisions in §2.6. Detailed diagnostics remain
in the hosting subscription.

### 2.1 tuxlet-core (shared library)
- Open-source TypeScript npm package. Encapsulates all Azure operations via public
  `@azure/arm-*` and `@azure/identity` SDKs.
- Responsibilities: subscription provisioning, VM lifecycle (create/start/stop/delete),
  Bastion tunnel + SSH key push, tag-based state, catalog/plan fetching from GitHub.
- Single source of truth for behavior — consumed by both the CLI and (indirectly) the extension.

### 2.2 tux CLI
- Open-source, cross-platform command-line tool built on `tuxlet-core`.
- The actual product surface. Everything a user can do is a CLI command.
- Auth via the user's Azure CLI login / device code / VS Code broker (their own identity).

### 2.3 VS Code extension (thin wrapper)
- **No business logic.** Discovers/installs the CLI, invokes CLI subcommands, and renders
  output (tree view of environments, create/connect webviews, status bar).
- Provides the `vscode-remote://ssh-remote+...` connect experience by delegating the tunnel/SSH
  setup to the CLI and then opening the remote window.
- Coexists side-by-side with any existing tooling.

### 2.4 GitHub-hosted configuration (runtime-loaded)
Two public repos (or two folders in one repo) act as the "control plane data":
- **Image/recipe catalog** — the list of available base images and recipes (see §5).
- **Monitoring operation plans** — the declarative operations the in-sub Service runs on
  VMs (see §4).
Both are fetched at runtime so updates propagate without a client upgrade.

### 2.5 In-sub Service (Azure Automation / Functions + MI)
- Deployed into the **user's** subscription (RG `tuxlet`) at provisioning time.
- Runs the maintenance operations on the dev VMs (OS updates, critical hotfixes) on a schedule.
- **Pulls its operation plans at runtime from the public GitHub repo** — the "pulled at runtime
  by service" arrow in the diagram (see §4).
- Runs under an RG-scoped **user-assigned managed identity**; no shared SP, no user secrets.
- Keeps detailed operational diagnostics in the hosting subscription. Only agreed
  fleet-health signals cross to **central Log Analytics / Monitor**, after the export
  decisions in §2.6.

### 2.6 Central observability (Log Analytics / Monitor)
- Hosted in **our** Azure subscription (RG `tuxlet`) — the one component we operate centrally.
- Provides fleet-wide visibility across hosting subscriptions using agreed fleet-health
  signals, not every diagnostic log. Detailed diagnostics remain available locally.
- Before any cross-subscription export, agree the exported signals, privacy, access and
  consent controls, and ingestion costs. Mechanisms and exact policy remain open (§8).
- [M1](roadmap/tdcv2-milestone-1.md#66-local-diagnostics-and-support-access) proves local
  diagnostics and temporary support access, and defines the export boundary and privacy requirements.
  [M2](roadmap/tdcv2-milestone-2.md#4-approach-sequence-and-gates) delivers production-required diagnostics
  and cross-subscription service-level measurement with release evidence.
- [Full central fleet observability](roadmap/tdcv2-milestone-3.md#91-full-central-fleet-observability-independent-workstream)
  is scheduled during M3 as a separately owned and accepted workstream. Its delivery is not a
  prerequisite for starting or finishing VM migration, retiring v1, or closing M3.
- The CLI/extension may also query central signals for status; local diagnostics and the
  M2 production requirements do not depend on the full M3 central capability.

---

## 3. Provisioning (`tux provision`)

A single command initializes a user's subscription. It is idempotent (discover-or-create).

`tux provision --subscription <id> --location <region> [--name <env>]`

Creates, in the user's subscription:
1. **Resource Group** — `tuxlet` (groups all Tuxlet resources in the user's sub).
2. **Networking** — VNet + `AzureBastionSubnet` + NSG (allow VirtualNetwork, deny Internet on
   22/3389, matching the hardened Bastion pattern).
3. **Azure Bastion** — Standard SKU with `enableTunneling=true` (native client tunnel support).
4. **In-sub Service** — the operator that runs maintenance on the VMs: an **Azure Automation
   Account** (or Function App) plus a **user-assigned managed identity** scoped to RG `tuxlet`.
   Provisioning also configures **subscription-local diagnostics** for the VMs/Bastion/Service.
   Central export is not an unconditional provisioning step: it must follow the agreed
   export boundary, privacy, access and consent controls, and ingestion-cost decisions (§2.6).
   The central workspace is separate from local diagnostic storage.

After provisioning, **the in-sub Service — not the client — is the mechanism used to run
operations on the VMs.** The CLI/extension talk to Azure control plane for lifecycle, but
recurring/maintenance operations are driven by the Service inside the sub.

> Open-source note: all four steps use only ARM + `@azure/arm-*`. No internal templates.
> Provisioning artifacts (Bicep/ARM/Terraform) live in the public repo.

---

## 4. In-sub Service (operator)

The Service is a small, self-contained operator deployed **into the user's own subscription**
during provisioning. It performs a **handful of maintenance operations** on the dev VMs —
e.g. **OS updates and critical hotfixes** — on a schedule.

### 4.1 Hosting
- **Azure Automation Account** (runbooks + schedules) or an equivalent **Function App**, chosen
  for being fully manageable via public ARM SDKs and requiring no central compute.
- Runs under the RG-scoped **managed identity** created at provisioning; no shared SP,
  no user secrets.
- Executes on VMs via `RunCommand` / Update Manager against the sub's own VMs, reachable over
  the VNet/Bastion.
- Keeps detailed run diagnostics in the hosting subscription for local queries and bounded
  support access. Only agreed fleet-health signals are exported to **central Log Analytics /
  Monitor** after the decisions in §2.6. Local diagnostic queries do not require the central plane.

### 4.2 Plans loaded from GitHub (not baked in)
- On each run, the service **pulls its operation plans from a pre-defined public GitHub repo**.
  Plans are declarative (e.g. "apply security updates weekly", "run hotfix script X on images
  tagged Y").
- **Why GitHub and not the installed client:** we cannot enforce that users update their CLI or
  redeploy the service. Hosting the plans in GitHub means a newly-published critical hotfix
  reaches every already-provisioned subscription on the next scheduled run — no client upgrade,
  no re-provision.
- The pinned repo/ref (and optionally a signature/allowlist) is set at provisioning time so the
  service always knows where to look, while the plan *content* stays updatable.

### 4.3 Operation categories (initial)
- **OS updates** — routine patching (Azure Update Manager or `apt/yum` via RunCommand).
- **Critical hotfixes** — targeted remediation scripts for CVEs, keyed by image/recipe tag.
- (Extensible) — idle-VM deallocate, health probe, cleanup — as declarative plan entries.

> This replaces the old VM service's central scheduled jobs (patching, expiry, and idle handling) with a
> per-sub, GitHub-driven operator.

---

## 5. Images & Recipes (runtime catalog from GitHub)

- The list of available **images and recipes is loaded at runtime from a public GitHub repo**,
  not compiled into the CLI. This lets the catalog grow (new base images, new recipes) without
  a client release.
- A **recipe** is a declarative spec: base image reference (a **public** image — Azure
  Marketplace / community gallery / publicly-shared image, never an internal-only SIG),
  machine size defaults, and provisioning/setup scripts (also open-source, referenced by repo
  path).
- Resolution flow: `tux create --recipe <name>` → fetch catalog from GitHub → resolve recipe →
  provision VM from the public base image → run open-source setup scripts → tag the VM as
  Tuxlet state.
- **State model:** VM **tags** are the source of truth (`tuxlet:recipe`, `tuxlet:status`,
  `tuxlet:claimedBy`, `tuxlet:expiry`, …). No external database.

> Open-source departure from the old VM service: it resolved images through internal configuration and an
> internal image gallery. Tuxlet resolves through a public GitHub catalog → public images.

---

## 6. Connectivity

- **Connect** = discover the RG's Bastion → open `az network bastion tunnel` (native client) →
  push a short-lived per-VM SSH key → open `vscode-remote://ssh-remote+tuxlet-<vmId>`.
- Per-VM `ed25519` keys managed client-side under `~/.ssh/tuxlet/`; SSH config uses
  `IdentitiesOnly yes` to avoid "Too many authentication failures".
- All connectivity uses public tooling (`az` CLI + Bastion extension, standard OpenSSH).

---

## 7. Open-Source Boundary Checklist

| Concern | Old VM service (internal) | Tuxlet (open source) |
|---|---|---|
| State store | Central internal database | VM tags in user's sub |
| Orchestration | Central service | Per-sub in-sub Service |
| Observability | Internal logging | Detailed diagnostics in the hosting sub; agreed fleet-health signals in central Log Analytics / Monitor (§2.6) |
| Images | Internal image gallery | Public images via GitHub catalog |
| Recipes/plans | Internal configuration | Public GitHub repos, runtime-loaded |
| Scheduled ops | Central timer triggers | GitHub-driven in-sub operator |
| Identity | Shared service principals | User identity + RG-scoped MI |
| Deployment | Internal pipelines | Public Bicep/ARM/Terraform |
| Distribution | Internal feeds | Public npm + VS Code Marketplace |

---

## 8. Open Questions / TBD

- Monitoring host choice: Azure Automation vs Function App (trade-offs on cost, cold start,
  RunCommand ergonomics).
- Image management & sourcing: do we standardize on a **curated** image set, or allow **any** public
  image ("just allow everything")? What allow-list / governance applies (see §5, §10)?
- Component update model: catalogs and plans update via GitHub at runtime (§1.5, §4.2), but how
  do we update the **CLI and in-sub Service components themselves** when every part runs outside
  our control (users can't be forced to upgrade)?
- Team scope & policy: in an open-source, BYO-sub world, how is a **"team"** defined (e.g., users
  reporting to the same L3/L4 manager)? Can we enforce per-team limits (e.g., allowed images) and
  support configurable per-team policies (see §10)?
- Central observability boundary: which agreed fleet-health signals cross from a hosting sub
  into our Log Analytics / Monitor; privacy, access and consent controls; and ingestion costs,
  including who pays. These decisions are required before export; mechanisms, exact policy
  and any opt-in default remain open. M1 defines the boundary and privacy requirements;
  M2 must still deliver production-required diagnostics and service-level measurement (§2.6).
- Plan integrity: signing/verification of GitHub-hosted plans and catalogs before execution.
- Catalog/plan repo governance: who can publish, review, and pin refs.
- OS-update mechanism: Azure Update Manager vs RunCommand scripts per recipe.
- Multi-VM / pool semantics in a BYO-sub world (if pooling is kept at all).
- Cost controls: idle deallocate policy expressed as a plan entry.

---

## 9. Multi-user access model (proposed)

Scenario: several users share one BYO subscription, each isolated in their own resource group,
served by shared networking.

### 9.1 Roles
- **Subscription admin (owner)** runs the one-time initial setup (`tux provision`). This step
  needs subscription-level rights because it creates the shared VNet/Bastion, the in-sub
  Service, and — critically — **role assignments**, which require `Owner`/`User Access
  Administrator`. Regular users cannot self-provision.
- **Regular user** is granted admin **scoped to their own resource group**, plus
  `Microsoft.Network/virtualNetworks/subnets/join/action` on their assigned shared subnet
  and read access to the shared Bastion/VNet resources needed for native-client connections.

### 9.2 Per-user resource groups
- The subscription admin runs `tux onboard-user <alias>` to create a **per-user RG**
  (e.g. `tuxlet-<alias>`) and assigns that user `Owner`/`Contributor` **scoped to that RG**.
- Onboarding also grants the Service's managed identity the VM-maintenance permissions
  required in that per-user RG; its assignment on RG `tuxlet` does not cover sibling RGs.
- All of that user's VMs are created **in their own RG**, so users are blast-radius isolated
  from each other and can be cleaned up per-RG.

### 9.3 Shared Bastion + networking (answers to your questions)
- **Bastion does not need to be in the same RG as the VMs.** Azure Bastion is a
  **per-virtual-network** resource, not per-RG; its `AzureBastionSubnet` must live in the same
  **VNet and RG as the Bastion host**, but the target VMs can be in any RG as long as their NICs
  are on that VNet (or a **peered** VNet). Cross-RG NIC↔VNet references are fully supported.
- **So one shared Bastion can serve every user's VMs in the sub.** Recommended: a single shared
  networking RG (`tuxlet-shared`) holds the VNet + `AzureBastionSubnet` + Bastion; per-user VMs
  attach NICs to subnets of that shared VNet. (Hub-and-spoke with per-user VNets + peering also
  works if stronger network isolation is wanted.)
- **Optional our-sub networking:** alternatively, the shared VNet could live in **our**
  subscription and users' VMs connect into it, centralizing firewalls. This may simplify Intune / network-policy exceptions (one exception per VNet)
  but shifts some networking cost/control back to us (see §10 Intune / network policy).
- **Connection limits:** Standard SKU scales **2–50 instances** (scale units). Microsoft's rough
  per-instance estimate is **~20 concurrent RDP / ~40 concurrent SSH** sessions (workload-
  dependent, not a hard SLA), so a fully scaled host is on the order of ~1,000 RDP / ~2,000 SSH
  concurrent. Size `AzureBastionSubnet` **/26 or larger** to allow scaling. For a mostly-SSH
  Linux fleet this comfortably covers a large team from one shared Bastion.
  - Sources: [Bastion configuration settings](https://learn.microsoft.com/en-us/azure/bastion/configuration-settings),
    [VNet peering and Bastion](https://learn.microsoft.com/en-us/azure/bastion/vnet-peering).

### 9.4 Implications
- Initial-setup-by-admin means provisioning splits into two commands: `tux provision` (admin,
  shared infra + RBAC) and `tux onboard-user <alias>` (creates the per-user RG + role
  assignment). Both still use only public ARM SDKs.
- `tuxlet:owner` VM tag + per-RG scoping give per-user state/isolation without a central DB.

---

## 10. TODO / Backlog

- **Multi-user access** in a user-owned subscription — see §9 for the proposed model.
- **Intune / network policy** — evaluate Intune/Entra-based device or user authentication for VM
  access. Open items: are exceptions handled at **service level** or per-**VNet**? Current
  thinking is an **exception per VNet**, but we need to confirm with the Intune team whether
  VNets can live in other locations. One option: host the VNet in **our** subscription and
  connect users' VMs (centralized firewalls) — see §9.3.
- **Per-team settings & policies** — define the scope of a **"team"** (e.g., users under the same
  L3/L4 manager) in an open-source model, enforce per-team limits (e.g., limit images per team),
  and support configurable per-team policies (see §8).
- **Subscription security baseline** — decide which groups/RBAC and subscription-level settings
  must be configured at provisioning (see §9 for the RBAC model).
- **Web UI** *(P3)* — nice-to-have browser UI; not required for initial releases.
- **Agent skills for VM creation** *(P2)* — expose VM create/manage via agent skills.
- **Public GH repo security** — decide what is safe to expose in the public catalog/plan repos.
  Open question: are resource **GUIDs** (subscription/RG/image IDs) acceptable to publish?
- **Plan/catalog integrity** — signing & verification before the in-sub Service executes them
  (also tracked in §8).

---

## 11. Rollout Phases

A staged rollout, each phase building on the previous one:

1. **Phase 1 — our sub + our images.** Closest to the old VM service: run in **our** subscription with **our**
   curated images only. Possibly **migrate existing VMs from the old service** into the new model.
2. **Phase 2 — user subscriptions.** Add BYO-subscription support so users run in their own subs.
3. **Phase 3 — user images.** Allow users to bring their own images / recipes.
