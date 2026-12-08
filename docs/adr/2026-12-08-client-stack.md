---
status: proposed
date: 2026-12-08
---

# Tuxlet client stack

## Context and Problem Statement

We need to decide what languages we will use to implement the Tuxlet clients.

## Decision Drivers

- Typesafe tooling
- Readily compiled crossplatform
- Large userbase
- 

## Considered Options (for the initial set of clients)

- Typescript for all clients, inc. a CLI
- Typescript for VS, Rust for CLI.
- Typescript for VS, C# for CLI

## Decision Outcome

For the mvp, we will utilize Typescript for VS, as it is the only supported language for VSCode extensions. We will also be using Rust for the CLI, as it is easy to compile crossplatform, has an excited and large userbase, and is very fast. TUIs (Terminal User Interfaces) are well supported in the package landscape of the language as well. If needed, we can pivot the implemention if initial user feedback is not positive and we deem it due to the language usage.