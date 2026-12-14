# Tuxlet Client Architecture Design

## Overview

This document lays out a proposal describing the client layer for Tuxlet, which is a VM management tool for daily developer work. It references this parent proposal: [Tuxlet architecture](tuxlet-architecture.md). Compared to the old VM service, Tuxlet will be a decentralized tool allowing easy bring-your-own-subscription-and-compute functionality.

We need a client for our service because using azure bastion, one of our core tools for vm access, natively is a bad user experience that doesn't integrate well into developer workflows and requires every user to understand vm deployment in Azure.

We will have two different surfaces for developers to use to access VMs for daily work: a CLI, and a VSCode extension. LLMs may utilize the CLI to perform operations easily.

The VS Code extension will call the CLI utilizing piping/json-ready commands.

We have a proof of concept in the `demos/tuxlet-poc` folder, that provides the core functionality of bootstrapping user's subscriptions and connecting to VMs. It also serves as a design artifact for the UI experience of the tool.

## In scope

- `tux` CLI tool - client for managing vms on local machine
- `Tuxlet` Visual Studio Code extension, wrapped on `tux` cli, providing UI for managing vms, and for admins, users of their subscription's tuxlet instance.
- `tuxlet-core` a code library containing business logic for the CLI.

## Out of scope of this design document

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
        extension["VS Code Extension<br/>(thin wrapper in TS)"]
        cli["tux CLI<br/>(Rust)<br/>+ tuxlet-core"]
        extension -->|"shells out"| cli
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

We have a working prototype of Tuxlet from the client perspective in the `demos/tuxlet-poc` folder, with a Bring-Your-Own-Subscription (BYOS) approach. It largely covers the requirements of the client, but needs auditing for reliability and cross platform use, as well as integration with admin and image services.

It does have the following features:

- Allows user with their own auth to provide a subscription and resource group for BYOS
- bootstraps infra for the user in the supplied location
- Manages ssh connections / bastion tunnels to VMs
- Orchestrates RDP connections on windows to VMs
- Forwards Yubikey's to the VM
- Can utilize azure-native Linux distributions like Ubuntu 24.04, Azure Linux 3/4
- creates a similar UI to the old VM service for parity

It has a few drawbacks:

- does not integrate with a administration and patching service
- does not integrate with a log service
- does not integrate with a image storage service or setup
- requires az cli with bastion extension on user's PATH, not installed automatically or bundled
- all details around subscription, SKU, quota, image are defined locally on the user's machine.
- not robustly tested beyond initial agentic pass.

### Tuxlet client proof of concept

The current design mock explores a CLI-backed extension with native sidebar trees, expandable VM
and deployment details, Remote SSH entry points, lifecycle actions, and a full VM details page.

#### Environment list

![Tuxlet environment list](tuxlet-client-mock-screenshots/tuxlet-environments.png)

#### Expanded VM and deployment progress

![Expanded VM details and Azure deployment progress](tuxlet-client-mock-screenshots/tuxlet-sidebar-expanded.png)

#### Full VM details

![Tuxlet full VM details page](tuxlet-client-mock-screenshots/tuxlet-details.png)

## Goals

- Every operation works without VS Code and originates in the CLI.
- Enables CRUD operations on VMs
- bastion tunnel configuration(ssh) to the VMs should be automatic and seamless
- The client should record telemetry across all surfaces
- All surfaces should be cross-platform, working on Windows, MacOS, and Linux
- Adheres and surfaces any team/org-level admin policies if they exist
- Should be open source ready, not utilizing proprietary or internal tooling which public users would not be able to use. Azure SDKs are acceptable.
- Tolerant of Azure operation delay and idempotent where possible.
- Works without access to central Tuxlet platform where possible, does not require a central API
- Don't manage pooling, vm maintenance, image building.
- System should not allow mismitched distribution/usage of extension, CLI, and core. The extension should use a bundled CLI if it is required, or install it itself.

## Repo logisitics, technology, and packaging

The clients will live in a single repository, written in typescript and rust.

Reflecting the scope of the client, we will have the following components:
- `src/crates/tux` CLI tool - client for managing vms on local machine
- `src/vscode-extension` Visual Studio Code extension, wrapped on `tux` cli, providing UI for managing vms
- to be determined administration client, potentially a website, or agentic interface.
- `src/crates/tux/lib.rs` (or similar) a code library underpinning the CLI.

github actions will build and package the 3 products. Depending on if the extension depends on the cli, we will combine pipelines were possible. Each package should use semantic versioning, allowing us to roll back independent packages within a compatible range.

## Commands

Initial set of commands, which the cli and extension will provide:

| Area | `tux` commands | What they do |
| --- | --- | --- |
| **Environment CRUD** | `list` (alias `ls`), `show ENV`, `create --recipe RECIPE`, `delete ENV` | List, inspect, create, or delete VMs. |
| **VM power** | `start ENV`, `stop ENV`, `restart ENV` | Start, deallocate, or restart a VM. Stopping keeps its disks. |
| **Remote access** | `connect ENV`, `ssh ENV [-- COMMAND…]`, `rdp ENV`, `yubikey ENV` | Open a tunnel, use SSH or Remote Desktop, or forward a Windows YubiKey. |
| **Connections** | `connections list`, `connections show ID`, `connections close ID`, `connections prune` | Inspect or close sessions and clean up stale records. |
| **Operations** | `operations list`, `operations show ID`, `operations resume ID` | Track long-running work and resume interrupted operations. |
| **Notices** | `notices list`, `notices dismiss ID --revision N`, `notices reset` | View notices, dismiss a revision locally, or restore dismissed notices. |
| **Recipes and options** | `catalog list`, `catalog show RECIPE`, `options create`, `options admin`, `options yubikeys` | Browse recipes and creation defaults, check Azure admin capabilities, or discover available YubiKeys. |
| **Sign-in and contexts** | `auth status`, `auth login`, `configure --context NAME`, `context list`, `context use NAME` | Sign in, check the current account, and configure or switch Azure contexts. |
| **Subscription administration** | `bootstrap --api-client-id ID --source PATH`, `provision`, `onboard-user ALIAS`, `unprovision --context NAME` | Deploy the optional admin service and registry, provision shared infrastructure, grant access, or tear down shared infrastructure. |
| **VM limits** | `limits show`, `limits list`, `limits set --user USER --max N`, `limits clear --user USER` | Check usage or manage default and per-user VM limits. |
| **Maintenance** | `maintenance show`, `maintenance set --apt-update-hours N`, `maintenance disable` | Inspect, schedule, or disable periodic `apt-get update` on running VMs. |
| **CLI utilities** | `doctor`, `version`, `completions SHELL`, `help [COMMAND]` | Diagnose setup, show version and protocol, generate shell completions, or get help. |

Support explicit context, subscription, resource-group, region, and full resource-ID selectors where applicable.
Use `--yes` for an explicitly confirmed destructive action and `--non-interactive` to prohibit all prompts.
Support `--output json` for final results and `--output jsonl` for streaming operations.
Support `--dry-run` on mutations to return the resolved action plan, scope, and resource consequences.
Examples: `tux create --recipe ubuntu-dev --context team-dev` and `tux show --id <resource-id> --output json`.