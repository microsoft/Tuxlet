# Data Model: In-sub Maintenance Operator (Milestone 1)

Phase 1 output for [plan.md](plan.md). The field-level contracts are the JSON Schemas in
[contracts/](contracts/). This document covers relationships, validation rules and state
transitions.

## Entities

### Plan pin

This is configuration (Automation variables), set at deployment and changed only by an
administrator.

| Field | Type | Rule |
|---|---|---|
| `planRepo` | `owner/repo` | Required. If missing, the trust result is `untrusted` (reason `no pin`). |
| `planTag` | string | Required. A protected release tag. |
| `planPath` | repo-relative path | Required. |
| `digestIndexPath` | repo-relative path | Required. |

### Digest index

[digest-index.schema.json](contracts/digest-index.schema.json). It lives in the plan repo at the
same commit as the plan.

- `schemaVersion` (const `1`).
- `entries[]`: each entry has `path` and `sha256` (64 lowercase hex characters).
- Rule: the plan is trusted only if there is an entry with `path == planPath` and
  `sha256 == SHA-256(raw plan bytes)`.

### Maintenance plan

[maintenance-plan.schema.json](contracts/maintenance-plan.schema.json).

| Field | Rule |
|---|---|
| `schemaVersion` | const `1`. Any other value is `invalid`. |
| `planId` | string, `^[a-z0-9-]{3,64}$` |
| `maxIntervalDays` | integer from 1 to 31 |
| `defaultWindow` | `{ dayOfWeek, startUtc "HH:mm", durationHours 1–8 }` |
| `updateClasses` | non-empty subset of `Critical`, `Security`, `Other` |
| `targets.deploymentIds` | optional list. If present, only VMs whose `tuxlet-deployment` tag is in the list are targeted. |
| `supportedOs[]` | `{ publisher, offer, skuPattern }` matched against the VM's image reference. `skuPattern` is a wildcard pattern. |
| `perVmTimeoutMinutes` | integer from 15 to 120, default 45 |
| `rebootPolicy` | const `ifRequiredUnlessSession` in M1 |

Kernel exclusion is **not** a plan field (research R4).

### Maintenance window setting

This is the subscription tag `tuxlet-maintenance-window`
([admin-settings.md](contracts/admin-settings.md)).

- Format: `<Day> <HH:mm> <N>h UTC`, for example `Sat 02:00 4h UTC`.
- Valid only if the window recurs weekly, `N` is from 1 to 8, and the weekly recurrence is no
  longer than the plan's `maxIntervalDays`. Weekly is 7 days, so a plan with
  `maxIntervalDays < 7` rejects every administrator window and uses the default window.
- An invalid value means the default window is used and `windowSettingStatus = invalid` is
  reported in the run record and the health row.

**Effective window** = the valid administrator window if there is one, otherwise the plan's
`defaultWindow`. The **window occurrence** is the most recent window start that is ≤ now and has
start + duration > now. If there is none, no run is due on this tick.

### Enablement setting

There is a tag at subscription scope and one at VM scope. The values are `enabled` and
`disabled` (case-insensitive). If the tag is absent, the setting is enabled. Any other value is
invalid, which is treated as disabled and reported.

The result is enabled only if *both* scopes are enabled.

### Owner attribution

This is read-only and written by provisioning, using these VM tags:

- `tuxlet-owner`: the responsible developer (an opaque object ID, not a name).
- `tuxlet-deployment`: the originating deployment.

Both must be present and non-empty, and `tuxlet-deployment` must equal this service's
deployment ID. Otherwise the VM is `unowned`.

### VM candidate

This is the operator's derived view of a VM, taken from Resource Graph:

- `id`, `name` and `resourceGroup`;
- `powerState`;
- tags;
- `imageReference`;
- `patchMode`;
- the setup state (tag `tuxlet-setup-state`).

### Maintenance run

[run-record.schema.json](contracts/run-record.schema.json). Table `runs`, with PartitionKey =
`runId`. RowKey is the record kind:

| RowKey | Status values | Written | Mutable? |
|---|---|---|---|
| `run` | `inProgress` → `completed` | Inserted by the lock holder, then completed with `If-Match` replace | Holder only, until `completed` |
| `trust` | `rejected` or `unavailable` | Insert-only, at most one per run ID | No |
| `missed` | `missed` | Insert-only | No |
| `skipped` | `skipped` (previous run active) | Insert-only | No |

Separate row keys mean a rejected tick and a later successful run in the same window both keep
their own audit entries, and neither overwrites the other (FR-015).

The mutability column describes application behavior, not a per-row access-control boundary.
The operator's role can update any row in `runs` because locks, health and progress share
that table. `vmresults` has separate intended read/insert-only permissions, still requiring
live enforcement checks. Neither table provides immutable storage; see the
[state and identity ADR](../../docs/adr/2026-12-09-maintenance-state-and-identity.md).

- `runId` = `{subscriptionId}:{windowStartUtc:yyyyMMddTHHmmZ}`.
- Fields:
  - `startedAt`, `endedAt`;
  - `actingIdentity` (the UAMI principal ID);
  - `planRepo`, `planTag`, `planRevision` (commit SHA), `planDigest`;
  - `trustResult`: `trusted`, `untrusted`, `invalid` or `unavailable`, plus `trustReason`;
  - `windowSource` (`admin` or `default`) and `windowSettingStatus`;
  - `status`;
  - `counts` for each VM outcome, computed from the run's `vmresults` partition;
  - `schemaVersion`.

**Run status transitions**

```text
(tick) ──not in window / not due──▶ (no record)
(tick) ──`run` record already completed──▶ (no-op)
(tick) ──lock: HeldByOther (different run ID)──▶ skipped        [terminal, RK=skipped]
(tick) ──lock: ActiveElsewhere (same run ID, live holder)──▶ (exit, no record)
(tick) ──lock: Acquired──▶ inProgress (insert RK=run)
(tick) ──lock: TakenOver (same run ID, expired lease)──▶ inProgress (resume, plan revision from RK=run)
inProgress ──all VMs have results──▶ completed (If-Match replace)  [terminal]
inProgress ──job stopped / crashed──▶ inProgress (a later tick may attempt takeover)
inProgress ──window ends──▶ completed (unstarted VMs = notReached)
(gap detected at start: lastSuccess + maxInterval < windowStart) ──▶ one `missed` record   [terminal, RK=missed]
(trust fails, any tick) ──▶ rejected | unavailable  [terminal, RK=trust, zero VM changes]
```

`rejected` is used for both `untrusted` and `invalid` trust results. The trust result itself
keeps the distinction.

**Trust is evaluated first, on every tick.** The effective window depends on the plan, so the
service cannot know whether a run is due until it trusts the plan. When trust fails:

1. Pick the run ID:
   - If the administrator window tag parses, use that window's occurrence. Skip the
     maximum-interval check, because the plan is not trusted.
   - Otherwise use the UTC day: `{subscriptionId}:{yyyyMMdd}T0000Z`.
   - If neither gives a run ID, no run record is written.
2. Write the `rejected` or `unavailable` record insert-only with RowKey `trust`, so there is at
   most one per window occurrence or day. It never touches the `run` record or the lock, so a
   run already in progress in another job is unaffected.
3. Update the health row on every tick.

### VM maintenance result (audit entry)

[vm-result.schema.json](contracts/vm-result.schema.json). Table `vmresults`, with PartitionKey =
`runId` and RowKey = the hex SHA-256 of the lowercased VM resource ID.

The fields are the ones FR-015 requires:

- `runId`, `recordedAt`, `actingIdentity`;
- `planRepo`, `planRevision`, `trustResult`;
- `vmId`, `ownerId`, `deploymentId`;
- `action`;
- `outcome`, `stage`, `reason`;
- `updatesApplied`, `kernelUpdatesWithheld`;
- `rebootStatus`;
- `verification` (`assessment`, `powerState` or `none`);
- `sessionState` (`none`, `open` or `unknown`);
- `schemaVersion`.

**Outcome values**: `succeeded`, `rebootHeld`, `failed`, `unverified`, `skipped`, `notReached`.

**Skip reasons**. FR-007 has four top-level reasons, and sub-reasons follow a colon:

- `notRunning`;
- `disabled`;
- `disabled:settingInvalid` (FR-009: an invalid setting is treated as disabled and reported);
- `unowned`;
- `ineligible:notTargeted`;
- `ineligible:unsupportedOs`;
- `ineligible:setupIncomplete`;
- `ineligible:platformAutoPatching`.

**Per-VM state machine**. Progress markers are in table `runs`, with PartitionKey = `runId` and
RowKey = `progress:<hash>`, insert or replace. They are kept out of `vmresults`, so that table
holds only audit entries.

```text
candidate ──eligibility fails──▶ skipped(reason)                            [final]
candidate ──window closing──▶ notReached(window ended)                      [final]
candidate ──▶ installing (marker: stage=install)
installing ──install error──▶ failed(stage=install)                          [final]
installing ──timeout──▶ failed(stage=install, reason=timed out)              [final]
installing ──done──▶ assessing (marker: stage=assess)
assessing ──assessment fails──▶ unverified                                   [final]
assessing ──pending in-scope > 0──▶ failed(stage=verify, reason=updates still pending) [final]
assessing ──rebootPending=false, running──▶ succeeded                        [final]
assessing ──rebootPending=true──▶ sessionCheck
sessionCheck ──open | unknown──▶ rebootHeld(sessionState)                    [final]
sessionCheck ──none──▶ rebooting (marker: rebootIssuedAt written BEFORE restart)
rebooting ──running + re-assess ok──▶ succeeded(rebootStatus=rebooted)       [final]
rebooting ──not running within 10 min──▶ failed(stage=reboot)                [final]
rebooting ──re-assess fails──▶ unverified(rebootStatus=rebooted)             [final]
(VM stopped/deleted mid-flow) ──▶ failed(stage=<current>, reason=observed state) or skipped(notRunning) [final]
```

**Resume rules (R9)**. These apply only after `TakenOver`. The run uses the plan revision
recorded in its `run` record, re-verified against that revision's digest index.

These are application-level recovery mechanisms, not Automation checkpoints or proof of
safe recovery from every interruption. A hung Azure operation can outlive the lease and a
restart marker can exist without an issued restart. The
[initial trial](../../src/insub-maintenance/INTEGRATION-TRIAL.md) therefore keeps inputs fixed
and requires inspection rather than exercising takeover.

- If a final row exists, do nothing.
- If the marker is `install` or `assess`, re-enter at `assessing`. Do not install blindly; if
  the assessment shows pending in-scope updates, run the install again, which is safe at the
  package level.
- If the marker is `rebootIssuedAt`, do not restart. Verify the power state, then assess.

**Held reboot at a later run**: when a VM's assessment at the start shows `rebootPending=true`
with zero in-scope updates pending, the flow goes straight to `sessionCheck`. The install is a
no-op.

### Health row

[health.schema.json](contracts/health.schema.json). Table `runs`, with PartitionKey = `health`
and RowKey = `subscription`. It is upserted at the end of every run record.

Fields:

- `lastRunId`, `lastRunStatus`, `lastRunEndedAt`;
- `lastSuccessfulRunEndedAt`;
- `planTrustStatus`, `planRevision`;
- `windowSettingStatus`;
- `nextDueBy`;
- `schemaVersion`.

A run is **successful** if its status is `completed` (individual VM failures are allowed).
Readers derive `missed` as `now > nextDueBy`.

### Lock row

Table `runs`, with PartitionKey = `lock` and RowKey = `subscription`. Fields:

- `runId`;
- `holderId` (a per-job GUID);
- `acquiredAt`;
- `heartbeatAt`;
- `expiresAt` = the last heartbeat + `perVmTimeoutMinutes` + 15 minutes.

It is replaced only with `If-Match` (research R8).

### Internal rows

The lock row and progress markers are operator working state, not contracts. They have no
JSON Schema, `Test-ContractRecord` does not validate them, and readers and reports ignore them.
Contract rows (`run`, `trust`, `missed`, `skipped`, `health` and every `vmresults` row) are
always validated before they are written.

## Relationships

```text
Plan pin 1──resolves──▶ 1 revision ──contains──▶ Maintenance plan + Digest index
Maintenance plan 1──governs──▶ * Maintenance run
Maintenance run 1──has──▶ * VM maintenance result (one per VM candidate considered)
VM candidate ──has──▶ Owner attribution, Enablement setting (VM scope)
Subscription ──has──▶ Enablement setting (sub scope), Maintenance window setting, Health row, Lock row
```
