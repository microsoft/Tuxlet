---
status: proposed
date: 2026-12-08
contact: dieterbrehm
---

# Tuxlet VSCode Extension Structure

## Context and Problem Statement

Should the VSCode extension for tuxlet depend on the CLI, or operate independently, utilizing a core library for operations. It could use shel

## Decision Drivers

- delivery method of VSCode extension
- managing drift between CLI and VSCode extension

## Considered Options

- CLI Tool
- VSCode extension
- Website
- Github Copilot App
- Copilot Plugin

## Decision Outcome

The initial tuxlet clients will be:

- A CLI tool
- A VSCode Extension

Which will be delivered to Windows, Linux, and MacOS in parallel. This decision was driven largely by mirroring our existing tooling in the old service. It also offers a flexible balance between agentic-ready tooling and a UI that users are already familiar with in the VSCode framework. Our users are split between OS's, and previously users have developed their own clients to bring tuxlet functionality (from the old service) into MacOS, for example.
