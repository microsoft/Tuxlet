---
status: proposed
date: 2026-12-08
---

# Client <-> Azure lifecycle management

## Context and Problem Statement

The motivation behind TDC is adding value by making it easy for users to deploy their own virtual machines, using their own subscriptions, resource groups, and quota. To that end, the design of the clients is that they will directly run azure CRUD operations using the REST apis Azure provides and `az` CLI.

One drawback, or at least consideration, of this approach is that a user may cancel the command, close their laptop, run the tooling on a machine that is about to update, etc. Additionally, the user may end up installing the CLI twice by accident, or a updating or bundling error may cause any locally tracked state to collide.

What would be a delightful and efficent way to track and recover from closed sessions while making Azure resource changes?

## Decision Drivers

- Variety of the client surfaces and platforms
- A shift left approach to devops
- Desire to programmatically deploy azure resources directly from user's clients
- User client's are not always online, or resilient
- The user may have multiple physical machines

## Considered Options

- Track state in a daemon running on each machine
- The subscription-scope admin service may track a minimal state.
- All operations are made idempotent, and anything not ready for use can just be reapplied
- Some combination of the above, making room for cross-client usage on one machine while being resilient to multiple machine usage.
- Prioritize checking azure state directly before an operation, in progress operations should have in-progress azure deployments. Cover all operations either with azure deployments or run-command instances

## Decision Outcome

The proposed solution for initial experimentation/MVP is to begin with only azure-native state management through deployments and run-command statuses. If we find the need to truly track state of operations beyond that, it will be folded into the subscription admin service.

If the client exits after VM provisioning succeeds but before submitting any setup scripts as run-commands, deployment and run-command statuses alone do not identify the pending setup. In that case, everything would show as complete but the user's scripts wouldn't have run. Initial experimentation needs to establish how another client discovers and resumes that work.

The only gap identified with this approach initially is how to handle collisions of deployments. If a user tries to create a VM on one machine, goes to another client and attempts to create it again, with identical details, azure will replace the old deploy with the new one. To overcome that, we can name the azure deployment after the vm name, allowing the client to query for existing deployments.
