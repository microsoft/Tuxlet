---
status: proposed
date: 2026-12-08
contact: dieterbrehm
---

# Tuxlet VSCode Extension Structure

## Context and Problem Statement

Should the VSCode extension for tuxlet depend on the CLI, or operate independently, utilizing a core library for operations.

## Decision Drivers

- delivery method of VSCode extension
- managing drift between CLI and VSCode extension
- cross-platform implementation and handling of cli binary

## Considered Options

- VSCode works independently from CLI
- VSCode and CLI both depend on a core library
- VSCode calls CLI via shell.

## Decision Outcome

We will begin with the approach of the extension calling the CLI, for simplicity, and for ease of version management and implementation drift preventation. It also keeps us out of our issue with the old service, where users have one client, but not the other, usually where they have a VSCode extension but not the CLI. We can choose later whether to bundle the cli with the extension or not. To ease the connection between the CLI and the extension, the CLI will support `json`/`jsonl` formats for operations to make parsing them easy.
