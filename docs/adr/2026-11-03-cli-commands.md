---
status: proposed
date: 2026-11-03
contact: dieterbrehm
---

# CLI Commands

## Context and Problem Statement

What CLI commands do we need to surface for users, and for the VSCode extension?

The visual studio code extension will likely heavily utilize the CLI, and bundle it,
as such, the CLI needs to be easily usable for direct-cli usage and by the extension.

## Decision Drivers

- VSCode compatibility (plain text / pipable output via JSON format)
- easy to navigation/discoverability

## Considered Options

| Area | Proposed commands | Semantics |
| --- | --- | --- |
| Installation and context | `version`, `doctor`, `auth status`, `auth login`, `configure`, `context list/use` | Show compatibility, prerequisites, identity, and explicit target scope. |
| Administrator setup and teardown | `provision`, `onboard-user`, `unprovision` | Deploy shared infrastructure, arrange per-user RG access, and tear down context-owned infrastructure with an explicit plan and confirmation. |
| Administrator VM management | `list --subscription ID`, `ls` `show/start/stop/restart/delete RESOURCE_ID` | Inventory all VMs across the selected subscription's resource groups and manage individual VMs by full resource ID, subject to Azure RBAC. |
| Discovery | `list` , `ls`, `show`, `catalog list/show`, `options create` | Return environments, recipes, and compatible input choices. |
| Lifecycle | `create`, `start`, `stop`, `delete` | Stop means deallocate; deletion reports exactly what is removed or retained. |
| Connectivity | `connect`, `connect --prepare`, `connect --editor vscode`, `connections list/show/close`, `ssh` , `rdp`, `yubikey` | Support terminal SSH, preparation-only results, forwarding yubikeys, optional VS Code launch, and shared connection lifetime. |
| Recovery/progress | `operations list/show/resume` | Inspect and reconcile interrupted local workflows against Azure. |
| Service notices | `notices list` | Show applicable outage, maintenance, and announcement notices, including source freshness. |