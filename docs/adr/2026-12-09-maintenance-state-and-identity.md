---
status: proposed
date: 2026-12-09
deciders: Tuxlet dev team
---

# Keep maintenance coordination and records in subscription-local Table storage

## Context and Problem Statement

Scheduled maintenance needs shared state independent of any job or developer client.
Overlapping jobs must coordinate. Later jobs need to recognize completed work and recorded
restart attempts. Administrators need outcomes and health information after a job exits.

The [client lifecycle proposal](2026-12-08-client-azure-lifecycle.md) starts with Azure
deployment and Run Command state rather than a client operation database. This proposal is
for the maintenance operator's coordination and records only. It does not replace that
client direction or select the future durable setup store.

## Decision Drivers

- Keep coordination, audit records and access control in the hosting subscription.
- Support conditional writes and deterministic keys across independent jobs.
- Separate mutable working state from per-VM audit entries.
- Use a small Azure-native store without shared account keys or developer credentials.

## Considered Options

- Table storage for maintenance working state and audit records.
- Automation job history and variables, without a separate coordination store.
- Blob-based records and leases.
- Log Analytics for records, with a separate coordination store.
- Cosmos DB.

## Decision Outcome

**Proposed choice:** use a dedicated Azure Storage account with two tables, accessed through
Entra ID under the operator's user-assigned managed identity.

| Table | Purpose | Intended operator access |
| --- | --- | --- |
| `runs` | Run outcomes, leased lock, progress markers and passive health | Read, insert and update; no delete |
| `vmresults` | One final audit entry per VM per run | Read and insert; no update or delete |

Deterministic keys identify runs and VM results. Conditional writes using ETags coordinate
lock acquisition and renewal. Persistent progress markers record stages and restart attempts;
completed run and VM records prevent blindly repeating finished work.

Tables provide these primitives in one queryable service. Automation job history and
variables alone do not provide this design's shared conditional-write and per-VM record
model. Blob records and leases are an alternative, but require a different coordination and
query implementation. Log Analytics alone does not supply conditional coordination writes.
Cosmos DB adds capabilities and operational choices not needed for this trial.

### Identity and data boundary

The operator uses a dedicated identity, separate from administrator, developer, setup and
support identities. Grant only the VM discovery, patching, assessment, session-check and
restart actions needed at the narrowest workable scope. Table permissions are assigned per
table; the mutable-state role must not also grant audit-row updates.

Administrators can read records. Support access must be explicit, time-bound and revocable;
this ADR does not implement support-grant mechanics. Developers receive no direct record
access through this decision. Disable shared-key authentication and redact secrets from
records. Keep diagnostics in the hosting subscription; cross-subscription export is not
authorized here.

The proposed Automation cloud-job path uses a public storage endpoint with identity-based
access. It does not claim private network isolation. The session check requires Run Command
permission, which can execute arbitrary guest scripts even though the operator sends a
read-only count script. These boundaries need explicit identity and policy review.

The experiment's
[operator role contract](https://github.com/microsoft/Tuxlet/blob/d0da63fb2b358cab86f96704e431ad7def69a388/specs/001-insub-maintenance-operator/contracts/operator-role.md)
is the detailed permission-review input. This ADR does not independently approve each role
action or prove Azure enforcement of the intended access.

### Consequences and validation

This adds storage availability, role assignments and cleanup obligations. Table failure
must block new maintenance work that cannot establish its coordination and audit state.
The store remains operator-specific: future client or setup work must justify reuse rather
than treating it as an approved general-purpose operation database.

Insert-only operator access is not immutable storage. Run-level rows remain mutable, and a
subscription administrator can delete resources. Retention and broader support-access policy
remain decisions for the diagnostics workstream.

ETags and markers are mechanisms, not proof of complete recovery. Known experimental gaps
include installs outliving the lock lease, interruptions near the window end, and stale
health after a failed final write. A restart marker can precede a restart that was never
issued. Keep the first trial small and inspect interrupted or hung jobs before allowing
another job to act.

Validate conditional writes, duplicate handling and intended record shapes locally. Live
validation must check the actual identity, table-scoped read/insert/update/delete boundaries,
administrator access, and recorded VM outcomes. Full restart and concurrency acceptance
remains separate from the constrained initial trial.

## Related Decisions and Evidence

- [Proposed subscription identity inventory](2026-12-14-subscription-identity-inventory.md):
  planned roles, permission boundaries, lifecycle and inventory ownership.
- [Maintenance operator execution](2026-12-09-maintenance-operator-execution.md).
- [Maintenance plan trust](2026-12-09-maintenance-plan-trust.md).
- [M1 local diagnostics and support access](../internal/roadmap/tdcv2-milestone-1.md#66-local-diagnostics-and-support-access).
- [Speedrun research R7-R9](https://github.com/microsoft/Tuxlet/blob/d0da63fb2b358cab86f96704e431ad7def69a388/specs/001-insub-maintenance-operator/research.md):
  experimental rationale, not completed live validation.
