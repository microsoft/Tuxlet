# Speedrun experiment record

This is the historical record of the 2026-11-25 experiment, not current deployment guidance.
On 2026-12-08 the requesting human authorized its technology choices for main and an
[initial integration trial](../../src/insub-maintenance/INTEGRATION-TRIAL.md).
The experiment-only restrictions and gate results below describe the original run.

**Current correction (2026-12-14):** The merged maintenance ADRs remain proposed; see
[plan.md](plan.md#architecture-alignment) for alignment and review status. The historical
restart-after-unload assumption below was incorrect for PowerShell cloud jobs: they stop
at the three-hour limit without automatic restart. [Research R10](research.md#r10-scale-and-time-fr-023-sc-010)
records the corrected behavior; the trial does not claim recovery or 50-VM capacity.

Branch `exp/m1-insub-speedrun`, forked from tag `insub-spec-clean` (`921d549`). This branch tests
how far the Spec Kit flow can carry the M1 In-sub maintenance operator toward implementation.
Nothing here is an accepted decision. The clean spec on `dev/m1-insub-service-spec` remains the
reviewable baseline.

## Experiment assumptions (stand-ins for open M1 decisions)

Recorded 2026-11-25 by the human driver. These stand in for the maintenance operator design
decision (M1 §7) only inside this experiment.

| Open decision | Experiment assumption |
|---|---|
| Language | PowerShell 7.4 |
| Hosting | Azure Automation runbook on a schedule, running under a user-assigned managed identity |
| Update mechanism | Update Manager's on-demand install and assessment APIs, called by the runbook. A Run Command check for open SSH sessions decides the reboot setting. Update Manager's own maintenance schedules are not used |
| Plan trust | Protected release tag resolved to a revision, plus a SHA-256 digest that must appear in a digest index in the same repository (clarify Q1 replaced the original "pinned commit SHA" assumption) |
| Infrastructure | Bicep, validated locally and never deployed |

## Constitution waivers (experiment only)

- "Critical-path build work starts only after its governing decision is recorded": waived. The
  assumptions above stand in for the decision.
- Review gates: kept. The human approves each `/speckit-*` step quickly.
- No Azure deployments, no published Issues or PRs, and no merge to main without separate
  authorization.

## Retro log

Notes on how well each step worked, written to inform the M1 pilot's adopt/adapt/drop decision.

### `/speckit-clarify` (2026-11-25)

- Five questions asked and answered:
  1. B: tag plus digest index.
  2. A: ownership means developer and deployment.
  3. C: the plan sets the interval and the admin sets the window.
  4. B: 50 VMs, with "not reached" VMs carried to the next run.
  5. B: passive health signal only.
- What it caught: it found real design gaps that `/speckit-specify` missed: plan propagation, the
  scheduling owner, scale against Automation's roughly 3-hour job limit, and alerting. Q1 and Q4
  directly change the architecture.
- Friction:
  - Q1 made the earlier commit-pin wording (FR-005, Story 2) contradictory. The skill's
    "no contradictions" check caught it only because someone ran the final pass by hand.
  - Clarify keeps adding known gaps (CR-13, CR-15, CR-24). Speed comes at the cost of accepting
    debt.
- New in the spec: FR-023 and SC-010. Gaps carried forward: no active alerting, and plan trust
  in the same repository.

### `/speckit-plan` (2026-11-25)

- Artifacts: `plan.md`, `research.md` (R1–R18), `data-model.md`, `quickstart.md`, and five
  JSON Schemas plus two Markdown contracts in `contracts/`.
- The Constitution Check found real issues and logged them:
  - a violation of III (PowerShell outside the shared core);
  - a gap in IX (no live runs);
  - the decision-first workflow, waived for the experiment.

  All three are in Complexity Tracking. The gate passes only because the experiment waiver
  exists. In a real run, III would need a human ruling.
- What planning caught that clarify didn't:
  - Using `IfRequired` reboots makes the session check stale, so we switched to `NeverReboot`
    plus a controlled restart.
  - `unattended-upgrades` and `AutomaticByPlatform` patch VMs behind the operator's back.
  - `runCommand/action` is effectively root on every VM.
  - The operator can delete its own "append-only" audit rows.
  - Automation's 3-hour unload forces deterministic run IDs and resume markers.
- Spec drift: planning found that FR-014 was missing `notReached` (a clarify Q4 integration
  bug) and fixed it in the spec. Lesson: clarify's own validation step is weaker than it claims.
- Unverified claims to check during implementation or live testing:
  - Automation's restart-after-unload behavior;
  - whether `InstallPatches` honors `PackageNameMaskToExclude` for metapackage dependencies;
  - Azure Linux 3 support;
  - whether Run Command polling needs `locations/operations/read`.

### `/speckit-tasks` (2026-11-25)

- 57 tasks: Setup 6, Foundational 13, US1 9, US2 3, US3 4, US4 6, US5 4, Durability 4,
  Infrastructure 3, Polish 5. 30 tasks are marked [P].
- Tests were included because constitution IX makes them mandatory. The template treats tests
  as optional by default, which conflicts with our constitution. Worth adapting the template.
- Writing tasks exposed another design gap: the window depends on the plan, so after a trust
  failure there is no window to derive a run ID from. The rule was added to `data-model.md`.
  That is the third stage in a row to find a gap in the stage before it.
- Template friction:
  - The user-story-first structure fights a pipeline-shaped service. US1 needs trust, US1
    eligibility and a placeholder reboot path, which later stories replace. Cross-cutting
    phases (durability, infrastructure) don't have story labels.
  - Hot-spot files: the orchestrator is touched by 6 tasks. The "[P]" promise is weaker than it
    looks.

### `/speckit-analyze` (2026-11-25)

- 14 findings: 2 CRITICAL, 4 HIGH, 5 MEDIUM, 3 LOW. All were remediated on request.
- **The headline:** analyze found a double-reboot race (C1). Every hourly tick in a window
  computes the same run ID, so the old lock "resumed" while the first job was still alive. That
  meant two jobs on one VM and a possible second reboot. Three self-reviews during plan and
  tasks missed it. The fix is a leased lock with a per-job holder ID (research R8) plus a real
  concurrency test (T046).
- Other material fixes:
  - infrastructure owner tag (constitution VII);
  - a no-delete, table-scoped data role, so the operator cannot rewrite its own audit trail;
  - git smart-HTTP instead of the 60-request-per-hour GitHub REST API;
  - plain-data adapter factory for `ForEach-Object -Parallel`;
  - separate RowKeys for `run`, `trust`, `missed` and `skipped` records.
- New unverified claims, to check before any live run:
  - git smart-HTTP and raw content limits from shared Automation egress IPs;
  - table-scope `add/action` alone permits Insert Entity.
- Process observation: analyze is "read-only", but its value came entirely from the
  remediation pass, which touched 9 files. Budget for that; it was the longest stage so far.
- Severity was useful. Constitution-mapped CRITICALs were concrete and actionable, not
  boilerplate.

### `/speckit-implement` — Setup + Foundational

- Scope: T001–T019 only. All 19 are checked. `pwsh -NoProfile -File src\insub-maintenance\tests\Invoke-Tests.ps1`
  exits 0 with 73 passed, 0 failed and 0 skipped. PSScriptAnalyzer 1.25.0 with
  `PSScriptAnalyzerSettings.psd1` reports 0 findings.
- Bicep (T006): `bicep` was missing. `winget install --id Microsoft.Bicep -e` installed
  **Bicep CLI 0.49.2 (b34271ac51)**. A new shell needs a PATH refresh to see it.
- `Test-Json -SchemaFile` in PowerShell 7.6 handles draft 2020-12, including `const`, `enum`,
  `if`/`then` and `$ref`. It does **not** enforce `"format": "date-time"`: the string
  "not a date" passes. There is no workaround. Records get their times from
  `ConvertTo-RecordTime`, so this matters only for hand-built records.
- Deviations from tasks.md:
  1. **One function per file** beats the task's single paths. `Get-VmRowKey` (T011) and
     `Update-RunLock` and `Exit-RunLock` (T013) are in their own files.
  2. **Added helpers**:
     - `Test-ContractJson` returns `@{Valid;Errors}` for raw JSON text, which the trust checks
       need.
     - `ConvertTo-RecordTime`, `ConvertTo-TableEntity` and `ConvertFrom-TableEntity`.
     - `Trust/Get-HttpFailure` is the shared 404/403/429/5xx classifier.
  3. **`service=git-upload-pak` is a typo** in T014 and R6. The implementation uses the real
     `git-upload-pack` service.
  4. **The fake adapter has more than T008 lists.**
     - It also exports `Add-FakeVm`, `Add-FakeFault`, `Set-FakeHttpRoute` and
       `New-GitRefsAdvertisement`.
     - MutationLog entries add `Table`, `PartitionKey`, `RowKey` and `Fault`.
     - A `Calls` log records every adapter call, so T017 can check URLs.
  5. **StrictMode is off** in the module and the fake. Under StrictMode 3, reading a missing
     hashtable key throws, which breaks plans parsed with `-AsHashtable`.
  6. **The adapter contract adds behavior** (T007 comment-based help):
     - `InstallPatches` returns `@{Status}`, and a timeout throws `System.TimeoutException`.
     - A missing VM throws `ItemNotFoundException`.
     - Callers unwrap errors with `GetBaseException()`.
  7. **`Add-TerminalRunRecord` checks that status matches kind.** `trust` takes
     rejected or unavailable; `missed` and `skipped` take their own status.
  8. **`Complete-RunRecord` throws on a stale ETag.** It does not return a result.
  9. **`Enter-RunLock` renews on re-entry.** If the same holder calls it again with the same
     run ID while the lock is unexpired, it renews and returns `Acquired`. The task doesn't
     list this case.
  10. **Unlisted HTTP statuses are `unavailable`.** This covers 401, a 403 without rate-limit
      headers and other 4xx. A malformed ref advertisement is also `unavailable`.
  11. **Extra files**:
      - `src/insub-maintenance/.gitattributes` (`samples/*.json -text`), so `core.autocrlf`
        cannot break the sample digest;
      - `.gitkeep` files in empty directories;
      - an extra `tests/Unit/AdapterBoundary.Tests.ps1`, which enforces the adapter-only rule
        for Az, web cmdlets and the clock.
  12. **The manifest exports functions that don't exist yet.** `FunctionsToExport` lists the
      three planned Public functions; the loader exports only Public files that exist.
- Gaps for a human:
  - **Trust classification conflict**:
    - R6 and T014 say a 404 means `untrusted` (wrong repo or tag).
    - quickstart B4 expects a nonexistent repository to be `unavailable`.
    - GitHub returns 401, not 404, for a nonexistent or private repository's `info/refs`, so
      the live result would be `unavailable` (deviation 10).
    - Decide which is intended.
  - **Same-run insert race.** On an insert `Conflict` or a replace `PreconditionFailed`, the
    lock returns `HeldByOther`, as T013 requires, even when the winner holds the same run ID.
    The orchestrator would then write a "previous run active" `skipped` record into that
    run's own partition. `ActiveElsewhere` is probably the correct answer for a same-run race.
  - **Nested `counts` in Table storage.** Azure Table storage can't hold the nested `counts`
    object on the run record. The real adapter (T027) must flatten or serialize it. The fake
    stores it nested.
  - **`format: date-time` is not enforced.** See the `Test-Json` note above.
  - **`InstallPatches` timeout is unspecified.** The design doesn't define its return shape or
    timeout behavior. The contract above fills the gap; confirm it before T027.
  - **`Get-RunCounts` breaks the singular-noun rule.** The name from tasks.md triggers
    `PSUseSingularNouns`, which is suppressed with a justification.
- Environment note: PSScriptAnalyzer was installed from the `azure-powershell` feed proxy
  because PSGallery isn't registered on this machine.

### `/speckit-implement` — US1 + US2 (MVP)

- Scope: T020–T031 plus the `Enter-RunLock` same-run race fix. All 12 tasks are marked `[X]`;
  none was skipped.
- Validation:
  - `pwsh -NoProfile -File src\insub-maintenance\tests\Invoke-Tests.ps1`: 129 passed, 0 failed,
    0 skipped (baseline 73).
  - `Invoke-ScriptAnalyzer -Path src\insub-maintenance -Recurse -Settings
    src\insub-maintenance\PSScriptAnalyzerSettings.psd1`: 0 findings.
  - Nothing touched Azure. The real adapter (T027) and the runbook (T028) are tested only
    offline, with stubbed Az cmdlets and mocked web calls.
- Deviations:
  1. **Run-lock race reclassification.** On an insert `Conflict` or a replace
     `PreconditionFailed`, `Enter-RunLock` re-reads the row:
     - same run ID with a different live holder → `ActiveElsewhere`;
     - same run ID with an expired lease → one takeover retry;
     - a different run ID → `HeldByOther`.
     This stops a same-run loser from writing a "previous run active" skip into its own run.
     Covered by 3 unit tests.
  2. **Shared scenario fixture.** `tests/Fakes/ScenarioFixture.psm1` holds the plan, VM and
     state builders shared by the US1 and US2 scenario tests, instead of copying them per file.
  3. **Install error with pending patches.** If an install errors and in-scope patches are
     still pending afterwards, the VM is recorded `failed` with stage `install`.
  4. **`rebootRequired` is never recorded.** It is an intermediate outcome until the reboot
     policy (T040).
  5. **Empty plan and `considered`.** `considered` counts the per-VM skip rows (FR-015). A
     separate zero-VM case checks `considered = 0`.
  6. **Power state in US1.** US1 uses the `GetVms` power-state snapshot. Live re-reads come
     with US4.
  7. **`TakenOver` behaves like `Acquired`** until resume (T048).
  8. **`HeldByOther` returns `$null`** without a record until T048 defines the skip.
  9. **Best-effort lock release.** If `New-RunRecord` fails after the lock is taken, the lock
     is released on a best-effort basis.
  10. **US4 adapter methods are stubs.** `RunSessionCheck`, `RestartVm` and `GetPowerState`
      on the real adapter throw `NotImplementedException` until T040. Their unused parameters
      are suppressed by name, with a justification.
  11. **Runbook subscription.** The runbook takes `SubscriptionId` from the Az context after
      the managed-identity sign-in, because no Automation variable is specified for it.
  12. **`ThrottleLimit` isn't passed yet.** The runbook omits it until T049.
  13. **Trust-record window fields.** On a trust failure, the run ID is the admin-tag
      occurrence when the tag parses. Otherwise it is UTC midnight (`…T0000Z`).
     - If the tag parses but there is no occurrence, nothing is written.
     - The `trust` row is insert-only.
  14. **Table flattening.** Nested dictionaries and arrays are stored as `<name>__json`. Null
      values are listed in `__nulls`. Both are restored on read by pure, unit-tested
      functions. DateTime values use `ConvertTo-RecordTime`, and reads keep date strings as
      strings.
  15. **`Invoke-WebRequest` instead of `Invoke-RestMethod`** for Table REST calls. It uses
      `-SkipHttpErrorCheck` because Pester mocks can't populate `-StatusCodeVariable` or
      `-ResponseHeadersVariable`, and the adapter needs status codes and ETag/continuation
      headers.
  16. **Classification may be a `string[]`.** Azure reports several classifications per
      patch. `Get-VmOutcome` treats a patch as in scope when any of them is in the plan, and
      the `Assert-MaintenanceAdapter` doc comment says so.
  17. **The adapter uses the `-ResourceId` parameter set** of `Invoke-AzVMInstallPatch` and
      `Invoke-AzVMPatchAssessment`.
  18. **Assessment `CompletedWithWarnings` maps to `Failed`.** Only `Succeeded` counts.
  19. **`TableQuery` entities carry no ETag** (`odata=nometadata`). Callers that need an ETag
      use `TableGet`.
  20. **Az stubs in the tests.** Adapter tests define global stub functions with the real
      parameter names and remove them afterwards. One test checks the names against the
      installed Az.Compute, and is skipped only if Az isn't installed.
  21. **Kernel-mask array fix.** `Get-KernelExcludeMask` returns a plain array. The `, @()`
      form nested the masks, so kernel packages weren't excluded.
  22. **T031 check is defensive.** The 40-hex SHA and raw-URL prefix check can only fail if the
      resolver misbehaves, so its unit test mocks `Resolve-PlanRevision`.
  23. **Export list lives in `Private/Adapters`.** `$script:AdapterFactoryCommands` is defined
      next to `New-AzureAdapter`, and the psm1 exports it. This keeps `New-Az*` names out of
      the psm1, so `AdapterBoundary.Tests.ps1` stays strict.
- Gaps for a human:
  - **Tag read path.** `GetSubscriptionTags` uses `Get-AzTag` (Az.Resources plus tag read
    permission). R11 implies Resource Graph. Confirm the module and the RBAC.
  - **Empty-plan `considered`.** Decide whether `considered` should be 0 or count the FR-015
    skip rows.
  - **Install-error classification.** It is ambiguous whether an install error with patches
    still pending is `failed/install` or `failed/assessment`.
  - **Reboot-pending outcome.** `Get-VmOutcome` has no defined result for a pending reboot
    before T040.
  - **Subscription source.** An identity with access to several subscriptions makes the
    context's subscription ambiguous. Consider an Automation variable.
  - **`windowSettingStatus` for an untrusted plan.** It isn't specified when the admin tag is
    valid but the plan is untrusted.
  - **404 vs 401 trust classification.** This is still open from the previous batch.
  - **`date-time` format.** It is still not enforced by `Test-Json`.
  - **`MaximumDuration` minimum.** Azure may reject install durations below a service
    minimum. Confirm against the live API.
  - **Patch classifications.** Multi-classification patches don't match the contract's
    singular `Classification`. Update the contract.
  - **Hourly runbook failures.** While the plan is untrusted, the runbook throws every hour,
    even outside the window. Decide whether that's the intended alerting.
  - **Progress-marker rows** stay in the run partition. Decide whether to keep or clean them.

### `/speckit-implement` — US3 + US4 + US5

- Scope: T032–T045. All 14 tasks are marked `[X]`; none was skipped. This replaces the three
  placeholders from the previous batch: the intermediate `rebootRequired` outcome, the
  `NotImplementedException` adapter stubs, and US1's snapshot-only power state.
- Validation:
  - `pwsh -NoProfile -File src\insub-maintenance\tests\Invoke-Tests.ps1`: 227 passed, 0 failed,
    0 skipped. That total includes 13 tests from the parallel agent's `Infra.Tests.ps1`, so
    this batch's suites contribute 214 (baseline 129).
  - `Invoke-ScriptAnalyzer -Path src\insub-maintenance -Recurse -Settings
    src\insub-maintenance\PSScriptAnalyzerSettings.psd1`: 0 findings.
  - Nothing touched Azure. The new Azure adapter methods are tested offline only, with
    stubbed Az cmdlets and mocked job cmdlets.
  - The session-check script is tested under WSL bash with stubbed `who` and `loginctl`.
    Tests assert that its output never contains a user name or a command.
- Deviations:
  1. **`Sleep(seconds)` is part of the adapter contract.** The 30-second power-state polls go
     through the adapter, so tests advance the fake clock without waiting. The boundary test
     now forbids `Start-Sleep` outside `Private/Adapters`.
  2. **A live power-state check runs before install.** This replaces the US1 snapshot.
     - `deleted` (ItemNotFound) → `skipped` with reason `notRunning:deleted`, stage
       `eligibility`.
     - Any other read error → `failed` / `eligibility`, reason `observed state: unknown`.
     - After install, a non-running state → `failed` / `install`. An `unknown` state
       proceeds to assessment.
  3. **A held reboot at a later run skips the install.** This applies when the
     pre-assessment shows `RebootPending` with no in-scope updates pending (data-model "Held
     reboot at a later run"). That run's action is `rebootOnly` on restart, or `none` while
     the reboot is still held.
  4. **`rebootHeld` uses action `patch`**, because the updates were applied and only the
     reboot is withheld. It is `none` when the install was skipped.
  5. **Restart outcomes:**
     - A `RestartVm` error → `failed` / `reboot` with `rebootStatus=unknown`.
     - An assessment failure after the reboot → `unverified` with stage `assess`,
       `rebootStatus=rebooted` and `verification=powerState`.
     - A reboot still pending after the restart → `failed` / `verify`.
  6. **`Complete-VmRestart` never restarts the VM.** It only waits, re-assesses and
     classifies, so T048 resume can reuse it after the `RebootIssuedAt` marker.
  7. **`Restart-AzVM` is synchronous** (no `-NoWait`). Polling still guards the return to
     `running`.
  8. **`RunSessionCheck` returns stdout only**, taken from the `ComponentStatus/StdOut/*`
     entries. It runs as a job: `Wait-Job -Timeout 60`, then `Stop-Job` and a
     `TimeoutException`, with `Remove-Job` in a `finally` block.
  9. **Setup state is case-sensitive.** Only the exact value `ready` passes. Enablement
     values are trimmed and compared case-insensitively.
  10. **The FR-008 "never start or stop VMs" check** is a mixed-power-state run plus a static
      check that the adapter contract exposes no start, stop or create method.
  11. **Health updates after a trust failure** happen only when the `trust` record is
      newly created. A repeat tick in the same window doesn't rewrite health.
  12. **Missed-record fields:**
      - run ID: `Get-RunId -Start nextDueBy`;
      - `endedAt`: equal to `startedAt`, which is the detecting run's start;
      - `statusReason`: `no completed run by <nextDueBy>`.
      The other plan and trust fields are copied from the detecting run.
  13. **Reader parameter sets.** The readers take `-AdapterFactory` (the default) or
      `-Adapter`. Without `-RunId`, the report reads the health row's `lastRunId`. Progress
      rows are excluded. `Run` falls back to the terminal record when no `run` row exists.
  14. **Fake extensions.** New options: `Add-FakeFault -Skip N`; `Add-FakeVm` gains
      `Deleted`, `GraphPowerState`, `InstallMinutes`, `AfterInstall`, `SessionCheckOutput`,
      `SessionCheckSeconds`, `RestartSeconds` and `RunningAt`; and `Add-ScenarioVm
      -FakeOptions`.
  15. **The US1 placeholder test** for `rebootRequired` is replaced by a reboot-success
      test: `succeeded`, `rebooted`, `patchAndReboot`, and one `RestartVm`.
  16. **`.gitattributes` pins `*.sh` to LF.** The script is shipped byte-identical as
      `runbooks/vm-scripts/get-ssh-session-count.sh` and as module content
      `Tuxlet.Maintenance/VmScripts/get-ssh-session-count.sh`. A test checks that the two
      copies match.
  17. **The skipped-run health update** is tested directly through `Update-HealthRow`,
      because no run writes a `skipped` record until T048.
- Gaps for a human:
  - **Deleted-VM reason.** `notRunning:deleted` adds a sub-reason that the data model
    doesn't list. Confirm it, or choose `notRunning`.
  - **Power-state read errors.** The spec doesn't say whether a non-NotFound `GetPowerState`
    error should be `failed` or `skipped`.
  - **`rebootHeld` action.** Confirm `patch` (or `none` with no install).
  - **Tag-value case.** Confirm whether setup and enablement tag values are matched case
    sensitively.
  - **A broken `loginctl` holds reboots.** When `loginctl` exists but errors, the script exits
    non-zero, the result is `unknown`, and the reboot is held. That is conservative, but a
    broken `loginctl` could hold reboots indefinitely.
  - **Missed runs during a trust failure.** `Test-MissedRun` runs only on the trusted path,
    so no `missed` record is written while the plan stays untrusted or unavailable.
    `Get-MaintenanceHealth` still shows `Missed=$true` from `nextDueBy`.
  - **Reader identity.** `New-AzureAdapter` requires `-OperatorClientId`, even for an
    administrator who reads with their own Az context. Any value works in that case because
    connect is skipped. The task list's file note puts T045 in `New-AzureAdapter.ps1`, but
    T045 itself specifies no adapter change. Decide whether readers need a dedicated
    construction path.
  - **Scenario 3 of US5** (access denial) is RBAC and isn't unit-testable. T050 and quickstart
    live scenario 6 cover it.

### `/speckit-implement` — Durability + Polish

- Scope: T046–T049 and T053–T055. All 7 tasks are marked `[X]`. T056 and T057 are left to
  the coordinating agent. This replaces the placeholders from the previous batch:
  - `TakenOver` now resumes;
  - `HeldByOther` now writes a `skipped` record;
  - the runbook passes `-ThrottleLimit 10`;
  - `Complete-VmRestart` is reused after a reboot marker;
  - the `skipped` health path now runs end to end.
- Validation:
  - `pwsh -NoProfile -File src\insub-maintenance\tests\Invoke-Tests.ps1` was run 3 times at
    the end. Each run: 264 passed, 0 failed, 0 skipped (49.9s, 48.7s and 56.9s). The 37 new
    tests are Recovery 10, Scale 4 and Redaction 23; the baseline was 227.
  - T046 C1 gated (B ticks the same run ID while A is parked inside a VM install), 20/20
    iterations in each of the 3 runs:
    - the winner varies (A won 14, 13 and 10 times);
    - the loser returns `$null` and makes no VM call; its only table write, if any, is a
      lock insert that conflicts;
    - each VM has exactly 1 `InstallPatches`, and vm2 has exactly 1 `RestartVm`.
  - T046 C1 free race (both jobs start at once), 20/20 in each run. Completed/null splits:
    7/13, 12/8 and 7/13.
  - Mutation check: disabling the `ActiveElsewhere` guard makes the gated C1 test fail. The
    free-race test still passes without the guard, so it is a smoke test only.
  - Disabling `ConvertTo-RedactedText` makes 4 Redaction tests fail.
  - `Invoke-ScriptAnalyzer -Path src\insub-maintenance -Recurse -Settings
    src\insub-maintenance\PSScriptAnalyzerSettings.psd1`: 0 findings. There were 3 in new
    test files: an unused discovery variable and two test helpers without ShouldProcess.
  - Nothing touched Azure. Parallel runspaces run only against the fake.
- T046 also covers:
  - lease expiry: B takes over with `TableReplace` and installs only the unfinished VM; A
    loses its lock, warns and starts no VM;
  - a completed run ticked again;
  - a tag moved mid-window;
  - a service restart with an `install` marker;
  - a crash after `RebootIssuedAt` (0 extra restarts);
  - SC-006 over 20 seeded crash points;
  - FR-021 after 3 skipped weeks;
  - overlapping runs.
- T047 results (50 VMs, 40-minute installs):
  - `ThrottleLimit` 1: 5 `succeeded` and 45 `notReached`, with every install starting by
    05:15. The next window patches the next 5 VMs.
  - `ThrottleLimit` 4: two blocked installs are reached at the same time, and all 50 VMs
    succeed when installs are instant.
- Deviations:
  1. **Resume is keyed on an existing in-progress `run` row**, not on `TakenOver`. After any
     lock acquisition the `run` row is read again. Completed means release the lock and
     return the row. Present means resume. `TakenOver` with no `run` row starts a new run.
  2. **A pinned revision that fails re-verification** writes no record. The job warns,
     releases the lock and returns `$null`.
  3. **`notReached` rows use stage `null`** and reason `window ended`. The cutoff is checked
     per VM, just before its work starts.
  4. **Sequential mode** is used when `ThrottleLimit` ≤ 1 or at most 1 VM is eligible.
  5. **A parallel worker error stops the run** without releasing the lock, like a sequential
     crash. A later tick resumes once the lease expires.
  6. **`Update-RunLock` retries** up to 20 times on 412 while this job still holds the lock,
     because 10 workers renew the same row.
  7. **Progress markers carry `PendingInScopeBefore`, `UpdatesApplied` and `Action`.** A
     resumed reboot marker can then finish the VM with `Complete-VmRestart` and report the
     original action without restarting it.
  8. **`HeldByOther` returns the `skipped` record.** The runbook prints "skipped (previous
     run active)".
  9. **Fake changes:**
     - Block faults with gates (`Wait-FakeGate`, `Open-FakeGate`);
     - adapter `Label`s on log entries;
     - an atomic `Add-FakeTime`;
     - install minutes are charged only when patches are applied.
     The fake clock is shared and additive, so parallel installs inflate it. That is a fake
     artifact.
  10. **T053 added redaction (FR-016).** Without it, Azure error text flowed into
      vm-result reasons and thrown errors unchanged.
      - `ConvertTo-RedactedText` removes bearer tokens, JWTs, URL query strings and `sig=`.
        It is applied to vm-result reasons, to the parallel worker error, and through a
        `trap` to every error that leaves `Invoke-MaintenanceRun`. An error that needs no
        redaction is rethrown unchanged.
      - The session-check failure verbose message now logs the exception type only.
  11. **T053 scope.** "Every scenario fixture" is read as 10 fixture scenarios that cover
      every record kind and outcome. The redaction test does not rerun each Scenario test
      file.
- Gaps for a human:
  - **Run ID source on resume.** The run ID and window come from the current tag's plan,
    while the resumed revision is pinned. A tag move that changes the window would compute
    a different run ID.
  - **Failed re-verification on resume** writes no audit record.
  - **Lease versus a hung install.** An install longer than the 60-minute lease lets a
    later tick take over and install again. The worst case is 45 + 1 + 10 minutes plus
    assessments.
  - **Crash near the window end.** A crash after end − 60 minutes leaves the run
    `inProgress`, and no later tick writes `notReached` for the remaining VMs.
  - **Crash during the final health upsert** leaves the health row stale until the next run.
  - **Cutoff in parallel mode** applies when the VM's work starts. Queued workers check it
    when they start, but nothing stops an install that is already running at the cutoff.
  - **`notReached` order.** There is no fairness or rotation rule. VMs are processed in
    `GetVms` order.
  - **Unverified in Automation:**
    - whether the Az context reaches `ForEach-Object -Parallel` runspaces (the runbook uses
      `Disable-AzContextAutosave -Scope Process`, and each runspace connects itself);
    - whether the module imports by path inside Automation runspaces;
    - lock renewal contention with 10 workers against real ETags.
  - **Free-race C1 test** isn't discriminating. Only the gated test proves the guard.
- R18 and `contracts/operator-role.md` impact, for T057:
  - No new Azure action or permission. Table operations are unchanged:
    Get, Insert, Replace, Upsert and Query. Resume adds a `vmresults` partition query.
  - New behaviour and failure modes:
    - an insert-only `skipped` run record and health update while another run holds the
      lock;
    - `notReached` VM rows after the cutoff;
    - up to 10 parallel runspaces, each with its own adapter and Az connection;
    - lock-renewal retries;
    - a worker error ends the job without releasing the lease;
    - a lost lock ends the job with a warning;
    - resume fetches the plan and digest index again at the pinned SHA, which adds GitHub
      raw fetches;
    - errors are redacted before they reach records or job output.
  - The runbook now passes `-ThrottleLimit 10`.

### `/speckit-implement` — T056 quickstart Part A and final retro (2026-11-25)

**Quickstart Part A results** (Bicep CLI 0.49.2, Pester 5.2.2, PowerShell 7.6):

| Step | Command | Result |
|---|---|---|
| A1 | `Invoke-Pester -Path src/insub-maintenance/tests/Contract` | 45 passed, 0 failed, 0 skipped |
| A2 | `Invoke-Pester -Path src/insub-maintenance/tests` | 264 passed, 0 failed, 0 skipped |
| A3 | `Invoke-ScriptAnalyzer -Recurse -Severity Warning,Error` | 0 findings |
| A4 | `bicep build` / `bicep lint` on `infra/main.bicep` | both exit 0, no warnings |

No tests were skipped. Part B (live runs) was not run; the experiment isn't authorized to
touch Azure. Constitution IX's milestone gate is therefore **not met**.

**T057 reconciliation**
- R18: data role is two per-table definitions; new failure modes (lost lease, worker error,
  redaction, two residuals); Az.Resources dependency and outbound endpoints added.
- operator-role.md: corrected the "one definition with two assignments" option, which can't
  meet the per-table permissions. No control-plane action changed.

**Final retro: what the speedrun produced**
- 57/57 tasks, 264 Pester tests, ~45 module files, a runbook, a VM script and Bicep, in about
  2.5 hours of agent time across 4 implementation batches. Each batch was committed and tagged.
- About 70 recorded implementation deviations, and roughly 30 questions for a human. Most are
  small and some are real design gaps, especially lease vs. hung install, run ID on resume after
  a tag move, and 404 vs. 401 for a missing plan repository.
- Every batch found something earlier stages missed: the lock race reappearing through
  conflict handling, a kernel-mask array bug, unredacted Azure error text, and the
  one-definition data role claim. Implementation is still a design-review stage.
- Mutation checks were the most valuable verification step. Disabling the `ActiveElsewhere`
  guard fails T046's gated test, and the free-race test turned out to be a smoke test only.
- Nothing here is proven against Azure. The riskiest unverified claims are table-scope data
  roles, Automation PowerShell 7.4 runtime packages and Az bundle contents, the Az context in
  `-Parallel` runspaces, and the Run Command and patch API behaviour.
- Spec Kit fit: specify, clarify, plan and analyze added real value. Tasks were too
  story-sliced for a pipeline-shaped service. Implement worked best in coarse, phase-sized,
  delegated batches with a human-style verification gate. Task-by-task execution would have
  been slower with no benefit.
