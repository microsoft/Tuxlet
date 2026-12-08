---
status: proposed
date: 2026-12-08
contact: dieterbrehm
---

# Tuxlet client platforms

## Context and Problem Statement

The initial tuxlet clients will be:

- A CLI tool
- A VSCode Extension

Which will be delivered to Windows, Linux, and MacOS in parallel.

## Decision Drivers

- Existing user base
- Users like using VSCode, however, it often changes standards, platform, etc and can be unstable at times.
- CLI tooling is better suited to agent use.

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
