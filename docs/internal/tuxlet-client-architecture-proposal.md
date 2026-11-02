# Tuxlet Client Architecture Proposal

## Overview

This document lays out a proposal describing the client layer for Tuxlet, which is a VM management tool for daily developer work. It references this parent proposal: [Tuxlet architecture](tuxlet-architecture.md). Compared to the old VM service, Tuxlet will be a decentralized tool allowing easy bring-your-own-subscription-and-compute functionality.

We need a client for our service because using azure bastion, one of our core tools for vm access, natively is a bad user experience that doesn't integrate well into developer workflows and requires every user to understand vm deployment in Azure.

We propose two different surfaces for developers to use to access VMs for daily work: a CLI, and a VSCode extension. LLMs may utilize the CLI to perform operations easily.

A core library will be written to handle common operations, and the VSCode extension may or may not simply call the CLI. If it does not, most functionality not related to UI management will be in the core library.

We have an initial prototype extension, which we will iterate on, that provides the core functionality of bootstrapping user's subscriptions and connecting to VMs.

## In scope

- `tux` CLI tool - client for managing vms on local machine
- `Tuxlet` Visual Studio Code extension, wrapped on `tux` cli, providing UI for managing vms
- to be determined administration client, potentially a website, or agentic interface. May also be built into planned CLI+extension
- `tuxlet-core` a code library underpinning all of the above in-scope clients.

## Out of scope

- `tuxlet` infrastructure
- `tuxlet` image hosting
- `tuxlet` log hosting plan
- design for a browser-based client surface

## Overview of Tuxlet architecture and context of client layer

The diagram below renders the [parent proposal's component overview](tuxlet-architecture.md#2-component-overview). The client components are highlighted in blue; the cloud resources and public repositories
are shown as context, not additional scope for this proposal.

```mermaid
flowchart TB
    subgraph workstation["User's workstation"]
        direction LR
        extension["VS Code Extension<br/>(thin wrapper)"]
        cli["tux CLI<br/>(Node/TS)<br/>+ tuxlet-core"]
        extension -->|"wraps / shells out"| cli
    end

    github["Image repos<br/>Images/recipes catalog<br/>Monitoring operation plans"]

    subgraph userSubscription["User's Azure subscription"]
        subgraph userRG["RG: tuxlet"]
            network["VNet + Bastion subnet"]
            bastion["Azure Bastion (Standard)"]
            service["Service<br/>(Azure Automation / Functions<br/>+ managed identity)"]
            vms["Dev VMs (tagged)"]
        end
    end

    subgraph operatorSubscription["Our Azure subscription"]
        subgraph operatorRG["RG: tuxlet"]
            monitor["Log Analytics / Monitor"]
        end
    end

    cli -->|"fetch catalogs / plans"| github
    cli -->|"user identity (ARM tokens)"| userRG
    service -->|"pull operation plans at runtime"| github
    service -->|"operational telemetry"| monitor
    vms -->|"diagnostics / telemetry"| monitor
    cli -.->|"optional status queries"| monitor

    classDef client fill:#e8f0fe,stroke:#2563eb,stroke-width:2px,color:#172554
    class extension,cli client
    style workstation stroke:#2563eb,stroke-width:2px
```

## What's covered in the current VS Code prototype

We have a working prototype of a Tuxlet VS Code extension, with a Bring-Your-Own-Subscription approach. It largely covers the requirements of the client, however does not implement a modular layering architecture putting the extension above a cli and a core library.

It does have the following features:

- Allows user with their own auth to provide a subscription and resource group for BYOS
- bootstraps infra for the user in the supplied location
- Manages ssh connections / bastion tunnels to VMs
- creates a similar UI to the old VM service for parity

It has a few drawbacks:

- not using a CLI backend
- requires az cli with bastion extension on user's PATH, not installed automatically or bundled
- several hardcoded fields like VM SKU

### Tuxlet client mock

The current design mock explores a CLI-backed extension with native sidebar trees, expandable VM
and deployment details, Remote SSH entry points, lifecycle actions, and a full VM details page.

#### Environment list

![Tuxlet environment list](tuxlet-client-mock-screenshots/tuxlet-environments.png)

#### Expanded VM and deployment progress

![Expanded VM details and Azure deployment progress](tuxlet-client-mock-screenshots/tuxlet-sidebar-expanded.png)

#### Full VM details

![Tuxlet full VM details page](tuxlet-client-mock-screenshots/tuxlet-details.png)

## Goals

- Every operation works without VS Code and originates in the CLI or core library.
- Enables CRUD operations on VMs
- bastion tunnel configuration(ssh) to the VMs should be automatic and seamless
- The client should record telemetry across all surfaces
- All surfaces should be cross-platform, working on Windows, MacOS, and Linux
- Adheres and surfaces any team/org-level admin policies if they exist
- Should be open source ready, not utilizing proprietary or internal tooling which public users would not be able to use. Azure SDKs are acceptable.
- Tolerant of Azure operation delay and idempotent where possible.

## Non-Goals

- Works without access to central Tuxlet platform where possible, does not require a central API
- Don't manage pooling, vm maintenance, image building.
- System should not allow mismitched distribution/usage of extension, CLI, and core. The extension should use a bundled CLI if it is required.

## Repo logisitics, technology, and packaging

`Tuxlet-Client` will live in a single repository, written in typescript and utilizing npm workspaces to manage packaging for the 3 client surfaces. The client will live alongside the infrastructure, but likely not the image repository.

Reflecting the scope of the client, we will have the following components:
- `tuxlet-cli` CLI tool - client for managing vms on local machine
- `tuxlet-extension` Visual Studio Code extension, wrapped on `tux` cli, providing UI for managing vms
- to be determined administration client, potentially a website, or agentic interface.
- `tuxlet-core` a code library underpinning all of the above in-scope clients.

ADO pipelines, using azure spoke templates, will build and package the 3 products. Depending on if the extension depends on the cli, we will combine pipelines were possible. Each package should use semantic versioning, allowing us to roll back independent packages within a compatible range.

## Commands

Initial set of commands, which the cli and extension will provide:

| Area | Proposed commands | Semantics |
|---|---|---|
| Installation and context | `version`, `doctor`, `auth status`, `auth login`, `configure`, `context list/use` | Show compatibility, prerequisites, identity, and explicit target scope. |
| Administrator setup and teardown | `provision`, `onboard-user`, `unprovision` | Deploy shared infrastructure, arrange per-user RG access, and tear down context-owned infrastructure with an explicit plan and confirmation. |
| Administrator VM management | `list --subscription ID`, `show/start/stop/restart/delete RESOURCE_ID` | Inventory all VMs across the selected subscription's resource groups and manage individual VMs by full resource ID, subject to Azure RBAC. |
| Discovery | `list`, `show`, `catalog list/show`, `options create` | Return environments, recipes, and compatible input choices. |
| Lifecycle | `create`, `start`, `stop`, `delete` | Stop means deallocate; deletion reports exactly what is removed or retained. |
| Connectivity | `connect`, `connect --prepare`, `connect --editor vscode`, `connections list/show/close` | Support terminal SSH, preparation-only results, optional VS Code launch, and shared connection lifetime. |
| Recovery/progress | `operations list/show/resume` | Inspect and reconcile interrupted local workflows against Azure. |
| Service notices | `notices list` | Show applicable outage, maintenance, and announcement notices, including source freshness. |

Support explicit context, subscription, resource-group, region, and full resource-ID selectors where applicable.
Reject conflicting selectors and ambiguous names; do not silently pick the first VM with a matching name.
Use `--yes` for an explicitly confirmed destructive action and `--non-interactive` to prohibit all prompts.
Support `--output json` for final results and `--output jsonl` for streaming operations.
Support `--dry-run` on mutations to return the resolved action plan, scope, and resource consequences.
Examples: `tux create --recipe ubuntu-dev --context team-dev` and `tux show --id <resource-id> --output json`.

### Administrator infrastructure teardown

`tux unprovision --context NAME --dry-run` previews infrastructure-only teardown. It removes
context-owned shared networking, Bastion and its public IP, the in-sub operator, and
Tuxlet-managed role assignments. Block this mode while dependent VMs exist; administrators must
first remove those VMs or choose full teardown.

`tux unprovision --context NAME --include-vms --dry-run` previews full teardown, including
context-owned developer VMs, NICs, OS disks, and data disks across the context's per-user
resource groups, before removing shared infrastructure. Neither mode deletes the subscription,
resource groups, unrelated resources, unrelated role assignments, or central monitoring.
Ownership and dependencies must be resolved before mutation; fail closed if ownership cannot
be established. Full teardown is not a subscription-wide delete operation.

Both modes require an explicit context, appropriate administrator permissions, and `--yes`
for execution. `--include-vms` is an additional destructive opt-in, not implied by `--yes`.
Report the resolved subscription, resource groups, removed and retained resources, dependency
blockers, and operation progress. Preview remains available without confirmation.

The VS Code extension exposes **Unprovision Infrastructure (Admin)** separately from VM
deletion. Select a context and either infrastructure-only or full teardown, review the CLI
plan, and confirm in a modal showing the subscription and resource consequences. Cancellation
must not execute teardown; blocked plans cannot be confirmed.

### Administrator subscription VM pane

VS Code provides an **Admin: Subscription VMs** sidebar entry with explicit subscription
selection that opens a full **Subscription Management** details page. The sidebar also shows
subscription-wide **Virtual machines** and **Users** counts. Users means
distinct VM owners, normalized case-insensitively, not all onboarded users or RBAC principals.
Show zero counts for an empty subscription and refresh the summary with inventory/lifecycle
changes without navigating away from the current page. The primary admin VM
inventory is a table, not a per-VM sidebar tree. Show VM name, power state, owner, resource group,
size, region, and row actions for details, start, stop, restart, and delete. Include all VMs
visible to the administrator across resource groups, including VMs outside Tuxlet-managed contexts.
Keep the selected subscription name and ID visible beside switch, refresh, **Open Subscription
in Azure Portal**, and scoped
infrastructure teardown controls; provide an explicit empty state. Reuse VM details and
lifecycle controls, but pass full resource IDs to
the CLI so identical VM names in different resource groups cannot target the wrong resource.
The CLI equivalent is `tux list --subscription ID`; it is distinct from context-scoped `list`.
Reject simultaneous subscription and context selectors. Inventory and lifecycle actions use
the signed-in identity's Azure RBAC permissions; the admin surface does not grant access.

Search locally across the displayed VM fields using case-insensitive, space-separated terms
that must all match. Make each data-column header keyboard-accessible and sortable ascending
or descending, with a visible direction indicator and `aria-sort`. Default to VM name
ascending; use natural numeric ordering and a resource-ID tie-breaker. Show the matching and
total VM counts plus an explicit no-matches state. Preserve search and sort when refreshing
the inventory within a subscription, without changing row-action targets or querying Azure
for each keystroke. Pagination or virtualization can be added for large inventories later.

## Outage and announcement banner

Provide a persistent, non-modal banner for service incidents, planned maintenance, and product
announcements. A notice is advisory: it must not disable VM actions or introduce a central
service dependency into otherwise usable BYOS workflows. Show which component and operations
are affected rather than implying every VM or subscription is unavailable.

### Presentation and behavior

In VS Code, place a **Service Notices** view above the environment and administrator trees.
Use a compact banner-style webview in that view. In full VM details pages, place notices
**below Common actions**, never above the header or routine controls. In subscription
management pages, place them below the VM table. Notice appearance, removal, or expansion
must not reposition common action buttons. Update only the notice container rather than
rebuilding the details document, preserving control focus and scroll state.
Both surfaces use the same notice model and dismissal state. The sidebar banner
applies to the current developer context and selected administrator subscription; a VM details
banner applies to that VM's scope. Label targeted notices with their scope.

| Notice | Appearance | Behavior |
|---|---|---|
| Active outage | Error icon and theme error styling | Remains visible until resolved or expired; not dismissible. |
| Degraded service or maintenance | Warning icon and theme warning styling | Show affected operations and the maintenance window; active impact remains visible. |
| Announcement | Information icon and theme information styling | Dismissible per notice revision on this device; expires automatically. |

Display a short title, concise impact/message, last-updated time, and optional **View status**
or **Learn more** link. Announce meaningful updates accessibly without stealing keyboard focus;
use icons and text, not color alone. Show the highest-severity notice first, then the most
recent update, with **View all notices (N)** for additional notices. Hide the view when there
are no applicable notices and no feed-freshness warning.

Resolve outages by updating their status to `resolved`; clear the active warning and show a
dismissible recovery notice until its expiry. A materially revised announcement is shown again.
Do not generate repeated toast notifications on every refresh or require a modal to proceed.

### Notice source and lifecycle

Operators publish a versioned, read-only JSON feed on a trusted HTTPS endpoint hosted
independently of the service it reports on, so an outage does not also prevent publication
of its banner. Feed hosting and the operator publishing workflow are outside the client
implementation scope. The feed is optional and must not require a successful service login.

Each notice carries a stable `id`, `revision`, kind, severity, status, title, plain-text message,
affected components/operations, audience scope (global or subscription/context/region),
`startsAt`, `updatedAt`, `expiresAt`, and an optional HTTPS details link. The feed also carries
its schema version and publication time. Scope and affected operations are explicit, not
inferred from free text; use UTC timestamps. Do not include private incident details in a
public feed. Validate the schema, render text without publisher-supplied HTML or scripts,
and allow only trusted HTTPS links.

`tuxlet-core` owns retrieval, validation, scope filtering, local caching, and dismissal by
`id`/`revision`, keeping the CLI and extension consistent. Refresh asynchronously on extension
activation and every five minutes while active, using a bounded timeout and backoff on failure.
Apply cached notices immediately, exclude future and expired notices, and re-filter when
context or administrator subscription changes.

When refresh fails or the cached feed is older than ten minutes, label remaining notices
**Cached - status may have changed**, display the last successful check, and provide **Retry**.
If no usable cache remains, show **Service status unavailable** rather than an all-clear or an
invented outage. Successful empty feeds clear previous notices; failed or invalid responses
do not replace a good cache. Feed errors are visible but never block unrelated operations.

### CLI equivalent

`tux notices list [--context NAME | --subscription ID]` returns applicable notices and feed
freshness; `--output json` returns a structured result containing `notices`, `lastCheckedAt`,
and a feed state such as `fresh`, `stale`, or `unavailable`. Reject conflicting scope selectors.
For normal interactive commands, print applicable active outage/maintenance warnings to stderr
without changing the operation's exit code. Reuse cached data and refresh within a short,
bounded budget; do not delay VM actions waiting for the feed. Keep JSON/JSONL stdout clean and
omit unsolicited announcement prose in machine-output or non-interactive mode; automation can
explicitly query `notices list`. Notice-fetch failures do not change VM operation results.

## Questions

- **Should the extension shell-out to the CLI or call the core library?** We want a slim extension without bloat, however, just calling a core library let's us avoid dealing with reading context from shell output, handling PATH, and may enable better error handling. Downsides to directly using the core library would be that we need to work harder to manage version drift.
- **Should administrators use the same interface as the users?** If possible, can we just have org/team admins use the same cli?
