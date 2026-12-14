---
description: "Task list for the M1 In-sub maintenance operator (speedrun experiment)"
---

# Tasks: In-sub Maintenance Operator (Milestone 1)

**Status note (2026-12-08)**: Checked tasks record the original implementation work, not
successful Azure validation or M1 acceptance. The human-authorized next step is the
[initial integration trial](../../src/insub-maintenance/INTEGRATION-TRIAL.md); remaining
recovery limitations are recorded there rather than silently treated as completed behavior.

**ADR alignment (2026-12-14)**: The merged maintenance ADRs remain proposed. See
[architecture alignment](plan.md#architecture-alignment) and the
[constitution check](plan.md#constitution-check) for the applicable boundaries and outstanding
human reviews. This reconciliation does not change task completion or claim live acceptance.

**Input**: Design documents from `specs/001-insub-maintenance-operator/`. They are
[plan.md](plan.md), [spec.md](spec.md), [research.md](research.md),
[data-model.md](data-model.md), [contracts/](contracts/) and [quickstart.md](quickstart.md).

**Tests**: Required. Constitution IX says "every behavior change MUST ship with automated tests
covering its acceptance scenarios". Every scenario test runs against the fake adapter and
asserts on its mutation log.

**Organization**: Phases follow the user stories in priority order. Durability and scale
(FR-003, FR-021, FR-023), infrastructure and polish are cross-cutting phases with no story
label.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (a different file, with no dependency on an incomplete task).
- **[Story]**: US1–US5, mapped to the user stories in spec.md.

## Path Conventions

- The product root is `src/insub-maintenance/`, per plan.md.
- The module is `src/insub-maintenance/Tuxlet.Maintenance/`. One function per file, at
  `Private/<Area>/<Verb-Noun>.ps1` or `Public/<Verb-Noun>.ps1`.
- Tests are in `src/insub-maintenance/tests/{Unit,Contract,Scenario,Fakes}/`.
- **Only the adapter calls out.** No function outside `Private/Adapters/` may call an `Az*`
  cmdlet, `Invoke-RestMethod`, `Invoke-WebRequest` or `Get-Date`. Every function takes the
  adapter as a parameter and reads time from `$Adapter.Now()`.

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: Project skeleton, tooling and samples.

- [X] T001 Create the directory tree from plan.md "Source Code" under `src/insub-maintenance/`:
  - `Tuxlet.Maintenance/{Public,Private/{Trust,Schedule,Eligibility,Patching,Records,Adapters},Schemas}`;
  - `runbooks/vm-scripts`;
  - `infra`;
  - `samples`;
  - `tests/{Unit,Contract,Scenario,Fakes}`.
- [X] T002 Create the module manifest and loader:
  - `src/insub-maintenance/Tuxlet.Maintenance/Tuxlet.Maintenance.psd1`, with
    `PowerShellVersion = '7.4'`, no `RequiredModules` (the Az modules are imported lazily by the
    Azure adapter only), and `FunctionsToExport` set to the Public function names.
  - `src/insub-maintenance/Tuxlet.Maintenance/Tuxlet.Maintenance.psm1`, which dot-sources
    `Private/**/*.ps1`, then `Public/*.ps1`, and sets `$script:SchemaRoot` to `Schemas/`.
- [X] T003 [P] Create `src/insub-maintenance/PSScriptAnalyzerSettings.psd1` (default rules,
  Severity Warning and Error) and `src/insub-maintenance/tests/Invoke-Tests.ps1`. The runner:
  - imports Pester 5.2 or later;
  - runs `tests/Unit`, `tests/Contract` and `tests/Scenario` with `-Output Detailed`;
  - exits 1 if any test fails.
- [X] T004 [P] Copy every `specs/001-insub-maintenance-operator/contracts/*.schema.json`,
  byte-identical, to `src/insub-maintenance/Tuxlet.Maintenance/Schemas/`.
- [X] T005 [P] Create `src/insub-maintenance/samples/plan.json`. It must be valid against
  `maintenance-plan.schema.json`, with these values:
  - `planId` `linux-patching-m1`;
  - `maxIntervalDays` 7;
  - `defaultWindow` `{ "dayOfWeek": "Sat", "startUtc": "02:00", "durationHours": 4 }`;
  - `updateClasses` `["Critical","Security"]`;
  - `supportedOs` for Canonical `0001-com-ubuntu-server-jammy` (`22_04-lts*`) and Canonical
    `ubuntu-24_04-lts` (`server*`);
  - `perVmTimeoutMinutes` 45;
  - `rebootPolicy` `ifRequiredUnlessSession`.

  Create `src/insub-maintenance/samples/digests.json` with one entry:
  `path` `plans/linux-patching.json` and `sha256` set to the lowercase hex SHA-256 of
  `samples/plan.json`'s raw bytes.
- [X] T006 [P] Make sure the standalone Bicep CLI is available (`bicep --version`). If it is
  missing, install it with `winget install Microsoft.Bicep` (research R16), and record the
  version in `specs/001-insub-maintenance-operator/speedrun-notes.md`.

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: The adapter contract, the fake, schema validation, schedule math, records, the
lock and core plan trust. Every story needs these.

**⚠️ CRITICAL**: No user story work starts until this phase is complete.

- [X] T007 Define the adapter contract in
  `src/insub-maintenance/Tuxlet.Maintenance/Private/Adapters/Assert-MaintenanceAdapter.ps1`.
  - It throws unless the object has all of these script methods: `Now()`, `GetIdentity()`,
    `GetSubscriptionTags()`, `GetVms()`, `HttpGet(url)`, `InstallPatches(vm, classes,
    excludeMasks, maxMinutes)`, `AssessPatches(vm)`, `RunSessionCheck(vm, scriptText)`,
    `RestartVm(vm)`, `GetPowerState(vm)`, `TableGet(table, pk, rk)`,
    `TableInsert(table, entity)`, `TableReplace(table, entity, etag)`,
    `TableUpsert(table, entity)` and `TableQuery(table, pk)`.
  - The return shapes are documented in comment-based help:
    - `HttpGet` returns `@{ Status; Bytes; Headers }`.
    - `AssessPatches` returns `@{ Status = 'Succeeded'|'Failed'; AvailablePatches = @(@{ Name; Classification }); RebootPending }`.
    - `TableInsert` returns `'Created'|'Conflict'`.
    - `TableReplace` returns `'Replaced'|'PreconditionFailed'`.
    - `TableGet` returns the entity with `ETag`, or `$null`.
- [X] T008 Implement the fake adapter in
  `src/insub-maintenance/tests/Fakes/FakeAdapter.psm1`, with two functions: `New-FakeState`
  and `New-FakeAdapter -State`.
  - **State**: one .NET object built only from `ConcurrentDictionary` and `ConcurrentQueue`, so
    it can be shared by reference across `ForEach-Object -Parallel` runspaces (research R10). It
    holds:
    - a settable clock;
    - subscription tags;
    - VMs, each with `Id`, `Name`, `ResourceGroup`, `PowerState`, `Tags`, `ImageReference`,
      `PatchMode`, `PendingPatches` (`Name`, `Classification`, `RequiresReboot`),
      `RebootPending`, `SshSessions` and `BootCount`;
    - HTTP routes, a map from URL to `@{ Status; Bytes }`. Helpers build the git smart-HTTP
      `info/refs` pkt-line body for lightweight and annotated (peeled) tags;
    - tables, with an ETag per entity.
  - **`New-FakeAdapter -State`** builds the script-method adapter over that state. It is called
    once per runspace, so script methods never cross runspaces.
  - **Semantics**:
    - `InstallPatches` removes the pending patches in the given classes whose name does not
      match any exclude mask (`-like`). It sets `RebootPending` if any removed patch has
      `RequiresReboot`.
    - `RestartVm` increments `BootCount` and clears `RebootPending`.
    - `TableInsert` returns `Conflict` when the key exists.
    - `TableReplace` returns `PreconditionFailed` on an ETag mismatch.
  - **Fault injection**: per method and per VM, configurable throw, timeout and
    "apply then throw" (lost response) behavior.
  - **MutationLog**: a thread-safe list of `@{ Method; VmId; At }` entries for
    `InstallPatches`, `RestartVm`, `RunSessionCheck`, `TableInsert`, `TableReplace` and
    `TableUpsert`.
- [X] T009 [P] Implement `Test-ContractRecord -Name <schema> -Record <hashtable>` in
  `src/insub-maintenance/Tuxlet.Maintenance/Private/Records/Test-ContractRecord.ps1`.
  - It converts the record to JSON and validates it with
    `Test-Json -SchemaFile $script:SchemaRoot/<Name>.schema.json`.
  - On failure it throws with the validation errors. Records are never written unvalidated.
- [X] T010 [P] Implement window handling in
  `src/insub-maintenance/Tuxlet.Maintenance/Private/Schedule/`, one function per file:
  - **`ConvertFrom-WindowSetting`** parses `<Day> <HH:mm> <N>h UTC`, where Day is `Sun`–`Sat`
    and "`N` is from 1 to 8". It returns a window object or `$null`.
  - **`Get-EffectiveWindow -Plan -AdminTag`** returns `@{ Window; Source = 'admin'|'default';
    SettingStatus = 'valid'|'invalid'|'absent' }`. The setting is invalid if it doesn't parse
    or if "a plan with `maxIntervalDays < 7` rejects every administrator window and uses the
    default window".
  - **`Get-WindowOccurrence -Window -Now`** returns `@{ Start; End }`, "the most recent window
    start that is ≤ now and has start + duration > now", or `$null`.
- [X] T011 [P] Implement the key helpers in
  `src/insub-maintenance/Tuxlet.Maintenance/Private/Schedule/Get-RunId.ps1`:
  - `Get-RunId -SubscriptionId -Start` returns
    `{subscriptionId}:{windowStartUtc:yyyyMMddTHHmmZ}`.
  - `Get-VmRowKey -VmId` returns "the hex SHA-256 of the lowercased VM resource ID".
- [X] T012 Implement the record store in
  `src/insub-maintenance/Tuxlet.Maintenance/Private/Records/`, per data-model "Maintenance run":
  - `Add-VmResult` inserts into `vmresults` (PK = runId, RK = Get-VmRowKey). `Conflict`
    counts as idempotent success and returns `'Exists'`.
  - `Get-VmResult`.
  - `New-RunRecord` inserts the `runs` row (PK = runId, RK = `run`, status `inProgress`).
    `Conflict` returns the existing row.
  - `Complete-RunRecord` replaces that row with `If-Match`, setting `completed`, `endedAt` and
    `counts`. `counts` are computed by `Get-RunCounts` from a `TableQuery` over the run's
    `vmresults` partition.
  - `Add-TerminalRunRecord -Kind trust|missed|skipped` is insert-only. RK equals the kind.
  - `Set-ProgressMarker` and `Get-ProgressMarker` use table `runs`, PK = runId,
    RK = `progress:<hash>`, with fields `Stage` and `RebootIssuedAt`.

  Every contract write (`run`, `trust`, `missed`, `skipped`, `health` and `vmresults`) calls
  `Test-ContractRecord` first. Lock and progress rows are internal and are not validated
  (data-model "Internal rows"). Depends on T009 and T011.
- [X] T013 Implement the lock in
  `src/insub-maintenance/Tuxlet.Maintenance/Private/Records/Enter-RunLock.ps1`, per research R8.
  - The lock row is in `runs`, with PK = `lock` and RK = `subscription`. Its fields are
    `runId`, `holderId`, `acquiredAt`, `heartbeatAt` and `expiresAt`.
  - `Enter-RunLock -Adapter -RunId -HolderId -LeaseMinutes` returns one of:
    - `'Acquired'`: no lock, or an expired lock with a different run ID;
    - `'TakenOver'`: an expired lock with the same run ID;
    - `'ActiveElsewhere'`: an unexpired lock with the same run ID and a different holder;
    - `'HeldByOther'`: an unexpired lock with a different run ID, or `PreconditionFailed` on
      replace.
  - `Update-RunLock -HolderId` renews the lease with `If-Match`. It returns `$false` if the
    ETag or the holder changed.
  - `Exit-RunLock` sets `expiresAt` to now.
- [X] T014 Implement `Resolve-PlanRevision -Adapter -Repo -Tag` in
  `src/insub-maintenance/Tuxlet.Maintenance/Private/Trust/Resolve-PlanRevision.ps1`.
  - It calls `GET https://github.com/{repo}.git/info/refs?service=git-upload-pack` and parses
    the pkt-line ref advertisement. For an annotated tag, it uses the peeled line
    `refs/tags/{tag}^{}`; otherwise `refs/tags/{tag}`. No REST API is used (research R6).
  - It returns `@{ Result = 'ok'; Sha }`, or a failure classified per research R6:
    - a tag missing from the advertisement, or a 404, is `untrusted` / `tag not found`;
    - transport errors, 5xx, 429, and 403 with rate-limit headers are `unavailable`.
- [X] T015 Implement `Get-TrustedPlan -Adapter -Pin [-Revision <sha>]` in
  `src/insub-maintenance/Tuxlet.Maintenance/Private/Trust/Get-TrustedPlan.ps1`, per research R6.
  It returns `@{ TrustResult; TrustReason; Revision; Digest; Plan }`. It caches nothing and
  never falls back (FR-006). When `-Revision` is given, which happens on resume (research R9),
  step 2 is skipped and every other check still runs at that SHA. The steps:
  1. If any of `PlanRepo`, `PlanTag`, `PlanPath` or `DigestIndexPath` is missing, return
     `untrusted` / `no pin`.
  2. Resolve the revision (T014).
  3. Fetch `https://raw.githubusercontent.com/{repo}/{sha}/{PlanPath}` and the index at the
     same SHA as raw bytes.
  4. Compute the lowercase hex SHA-256 of the plan bytes.
  5. Validate the index against `digest-index`. A failure here is `untrusted` /
     `digest index invalid`.
  6. Require an entry with `path == PlanPath` and `sha256 ==` the computed digest. Otherwise
     return `untrusted` / `digest not in index`.
  7. Parse the plan as UTF-8 JSON and validate it against `maintenance-plan`. A failure here is
     `invalid`.
  8. Apply the default `perVmTimeoutMinutes = 45`.
- [X] T016 [P] Write `src/insub-maintenance/tests/Unit/Schedule.Tests.ps1`. It covers:
  - window parsing (valid, invalid day, N = 0 and N = 9);
  - an administrator window rejected when `maxIntervalDays` is 3;
  - occurrence inside, before and after a window, and across a week boundary;
  - run ID format;
  - VM row key stability under case changes.
- [X] T017 [P] Write `src/insub-maintenance/tests/Unit/Trust.Tests.ps1`. It covers every
  `Get-TrustedPlan` outcome, using fake HTTP routes:
  - trusted;
  - no pin;
  - tag missing from the ref advertisement;
  - annotated tag resolved through its peeled line;
  - `-Revision` given, with no ref request made;
  - digest mismatch;
  - path missing from the index;
  - index schema invalid;
  - plan JSON invalid;
  - plan schema invalid (`schemaVersion` 2);
  - 503 and rate-limited 403, both `unavailable`.

  It also asserts that no URL contains anything other than the resolved SHA.
- [X] T018 [P] Write `src/insub-maintenance/tests/Unit/Records.Tests.ps1`. It covers:
  - insert then re-insert returning `Exists`;
  - an invalid record rejected before any `TableInsert`;
  - lock and progress rows written without schema validation;
  - `Complete-RunRecord` with a stale ETag failing, and counts computed from `vmresults`;
  - trust, missed and skipped rows never overwriting the `run` row;
  - each `Enter-RunLock` result: Acquired, TakenOver, ActiveElsewhere, HeldByOther, and a
    replace race returning HeldByOther;
  - `Update-RunLock` returning `$false` after another holder takes over.
- [X] T019 [P] Write `src/insub-maintenance/tests/Contract/Contracts.Tests.ps1`, per quickstart
  A1. It checks that:
  - the samples validate;
  - the digest matches the sample plan;
  - the `Schemas/` copies are byte-identical to `specs/001-insub-maintenance-operator/contracts/`.

**Checkpoint**: Foundation ready. `tests/Invoke-Tests.ps1` passes.

---

## Phase 3: User Story 1 - Scheduled patching with the laptop off (Priority: P1) 🎯 MVP

**Goal**: An hourly runbook tick inside the effective window patches eligible running VMs,
verifies each one on the VM, and writes one audit entry per VM. No developer client is
involved.

**Independent Test**: Run `Invoke-MaintenanceRun` against a fake with three eligible VMs that
have pending non-kernel, non-reboot patches. Each VM ends `succeeded` with
`verification=assessment`, and there is exactly one `vmresults` row per VM.

### Tests for User Story 1 ⚠️ (write first; they must fail)

- [X] T020 [P] [US1] Write `src/insub-maintenance/tests/Scenario/US1.LaptopOffRun.Tests.ps1`.
  Each case is a separate `It`:
  - Story 1 scenario 1: patched and verified.
  - Scenario 2: an install throws on one VM. That VM is `failed` / `install`, the others are
    unaffected, and the VM is never restarted or stopped.
  - Scenario 3: the assessment fails after install, giving `unverified` and never `succeeded`.
  - Scenario 4: exactly one audit row per VM, with every FR-015 field.
  - Edge "Per-VM time limit": an install timeout gives `failed` / "timed out", and the run
    continues.
  - Edge "Lost result": install applies then throws, and the outcome comes from re-assessment.
  - Edge "Empty plan": `targets.deploymentIds` matches nothing, the run completes with
    `considered=0`, and the run record is still written.
  - Edge "Telemetry outage": the `TableInsert` of the `run` record throws, the run aborts, and
    there are zero `InstallPatches` calls.
  - Outside the window: no run record and no mutations.
  - FR-012 / SC-009: kernel packages are never removed from pending (masks applied), and
    `kernelUpdatesWithheld` equals the number of pending kernel patches. Covered masks:
    `linux-image-*` and `linux-azure*` on Ubuntu, and `kernel*` on RPM.
  - FR-013: patches outside the plan's `updateClasses` stay pending.
- [X] T021 [P] [US1] Write `src/insub-maintenance/tests/Unit/AzureAdapter.Tests.ps1`. It uses
  Pester `Mock` on the `Az*` cmdlets and `Invoke-RestMethod` and `Invoke-WebRequest`, and
  asserts that:
  - `InstallPatches` passes `-Linux -RebootSetting NeverReboot`, the plan classes, every kernel
    mask, and `-MaximumDuration PT<n>M`;
  - table calls send `x-ms-version`, a bearer token and `If-Match`, and map 409 and 412;
  - `HttpGet` returns raw bytes and does not decode text;
  - no token value appears in any output or error stream.

### Implementation for User Story 1

- [X] T022 [P] [US1] Implement the kernel masks in
  `src/insub-maintenance/Tuxlet.Maintenance/Private/Patching/Get-KernelExcludeMask.ps1`:
  - `Get-KernelExcludeMask` returns the fixed list from research R4: `linux-image-*`,
    `linux-headers-*`, `linux-modules-*`, `linux-generic*`, `linux-azure*`, `linux-virtual*`,
    `linux-tools-*`, `linux-cloud-tools-*`, `linux-signed-*`, `kernel` and `kernel-*`.
  - `Test-IsKernelPackage -Name` returns true if the name matches any mask, case-insensitively.
  - The plan cannot change this list.
- [X] T023 [P] [US1] Implement the base eligibility rules in
  `src/insub-maintenance/Tuxlet.Maintenance/Private/Eligibility/Get-VmEligibility.ps1`.
  - It takes `-Vm -SubscriptionTags -Plan -Config` and returns `@{ Eligible; Reason }`.
  - US1 rules, in this order:
    1. `disabled` if the subscription or VM tag `tuxlet-maintenance` is `disabled`
       (case-insensitive). An absent tag means enabled.
    2. `notRunning` if the power state is not `running`.
    3. `unowned` unless the `Config.TagOwner` tag is non-empty and `Config.TagDeployment`
       equals `Config.DeploymentId`.
    4. `ineligible:notTargeted` if `plan.targets.deploymentIds` is present and doesn't contain
       the VM's deployment.
    5. `ineligible:unsupportedOs` unless the publisher and offer are equal and
       `sku -like skuPattern` (case-insensitive).
- [X] T024 [P] [US1] Implement `Get-VmOutcome -Assessment -Plan -PowerState` in
  `src/insub-maintenance/Tuxlet.Maintenance/Private/Patching/Get-VmOutcome.ps1`. This is a pure
  classification, per research R3:
  - `succeeded` only if all of these hold: the assessment `Succeeded`, zero available patches
    in the plan classes that aren't kernel packages, `RebootPending` false, and power state
    `running`.
  - `failed` / `verify` / "updates still pending" if in-scope patches remain.
  - `unverified` if the assessment failed.
  - It returns `@{ Outcome; Stage; Reason; KernelUpdatesWithheld; RebootPending }`.
- [X] T025 [US1] Implement `Invoke-VmMaintenance -Adapter -Vm -Plan -RunContext` in
  `src/insub-maintenance/Tuxlet.Maintenance/Private/Patching/Invoke-VmMaintenance.ps1`,
  following the data-model per-VM state machine up to `assessing`:
  1. Set the marker `install`.
  2. Call `InstallPatches` with the classes, `Get-KernelExcludeMask` and
     `perVmTimeoutMinutes`.
  3. On a timeout, record `failed` / `install` / "timed out". On another error, mark
     `assess` and assess anyway, to cover a lost response. If that assessment also fails,
     the result is `failed` / `install`.
  4. Set the marker `assess`, call `AssessPatches`, and classify with `Get-VmOutcome`.
  5. **US1 placeholder:** if `RebootPending`, the outcome is `rebootHeld` with
     `sessionState='unknown'` and reason "session check not implemented". US4 replaces this.
  6. Compute `updatesApplied` as pending in-scope before minus after, from a pre-install
     `AssessPatches`.

  It returns a vm-result hashtable. Depends on T022 and T024.
- [X] T026 [US1] Implement
  `src/insub-maintenance/Tuxlet.Maintenance/Public/Invoke-MaintenanceRun.ps1`
  (`-AdapterFactory -Config [-ThrottleLimit 1]`). `-AdapterFactory` is the plain hashtable
  `@{ ModulePath; Command; Arguments }` from research R10. The orchestrator builds its own
  adapter from it. The steps:
  1. Build the adapter, assert it, capture `Now()`, and generate `HolderId` (a GUID).
  2. `Get-TrustedPlan`. On failure, return early; US2 adds the record.
  3. `Get-EffectiveWindow` and `Get-WindowOccurrence`. If there is no occurrence, return
     `$null` without writing anything.
  4. `Get-RunId`. If the `run` row exists with status `completed`, return it without writing
     anything.
  5. `Enter-RunLock` with `LeaseMinutes = perVmTimeoutMinutes + 15`. On `ActiveElsewhere`,
     return `$null` with no record. US2 and durability handle `HeldByOther` and `TakenOver`.
  6. `New-RunRecord` (`inProgress`). This is the storage write test; if it throws, abort
     before any VM work.
  7. `GetVms`, then `Get-VmEligibility` for each VM. Skipped VMs get `Add-VmResult` with
     outcome `skipped`.
  8. Run `Invoke-VmMaintenance` sequentially on eligible VMs, then `Add-VmResult`. Call
     `Update-RunLock` before and after each VM. If it returns `$false`, stop starting VMs and
     exit without completing the run.
  9. `Complete-RunRecord` (`completed`, `endedAt`, and counts from `Get-RunCounts`), then
     `Exit-RunLock`.

  The run record carries `actingIdentity` from `GetIdentity()`, `planRepo`, `planTag`,
  `planRevision`, `planDigest`, `trustResult` and `windowSource` / `windowSettingStatus`. Every
  vm-result carries the FR-015 fields: `ownerId` and `deploymentId` come from the tags,
  `action` is `none` for skipped VMs and `patch` otherwise. Depends on T012–T015, T023 and T025.
- [X] T027 [US1] Implement the real adapter in
  `src/insub-maintenance/Tuxlet.Maintenance/Private/Adapters/New-AzureAdapter.ps1`
  (`-SubscriptionId -TableEndpoint -OperatorClientId`), per research R2, R3, R6 and R7:
  - **`GetVms`**: `Search-AzGraph` over `Resources | where type =~
    'microsoft.compute/virtualmachines'`, projecting `id`, `name`, `resourceGroup`, `tags`,
    `properties.storageProfile.imageReference`,
    `properties.osProfile.linuxConfiguration.patchSettings.patchMode` and
    `properties.extended.instanceView.powerState.code`, normalized to `running` or `stopped`.
    It pages with `-SkipToken`.
  - **`GetSubscriptionTags`**: `Get-AzTag -ResourceId /subscriptions/<id>`.
  - **`InstallPatches`**: `Invoke-AzVMInstallPatch -Linux -RebootSetting NeverReboot
    -ClassificationToIncludeForLinux -PackageNameMaskToExclude -MaximumDuration`.
  - **`AssessPatches`**: `Invoke-AzVMPatchAssessment`, normalized to the T007 shape.
  - **`HttpGet`**: `Invoke-WebRequest -SkipHttpErrorCheck`, returning the raw content bytes.
  - **Table operations**: `Invoke-RestMethod` with a token from `Get-AzAccessToken -ResourceUrl
    https://storage.azure.com/` (convert the SecureString), `x-ms-version: 2020-12-06` and
    `Accept: application/json;odata=nometadata`.
  - **`Now`**: `[DateTimeOffset]::UtcNow`.
  - **`GetIdentity`**: the UAMI principal ID.
  - **`TableQuery`**: an OData `$filter=PartitionKey eq '<pk>'` request that follows
    continuation headers.
  - The US4 methods (`RunSessionCheck`, `RestartVm`, `GetPowerState`) are added in T040.
- [X] T028 [US1] Implement the Automation entry point
  `src/insub-maintenance/runbooks/Start-TuxletMaintenance.ps1`:
  1. `Connect-AzAccount -Identity -AccountId (Get-AutomationVariable OperatorClientId)`.
  2. Read the variables listed in contracts/admin-settings.md into `$Config`.
  3. `Import-Module Tuxlet.Maintenance`, then call `Invoke-MaintenanceRun` with
     `-AdapterFactory @{ ModulePath = (Get-Module Tuxlet.Maintenance).Path; Command =
     'New-AzureAdapter'; Arguments = @{ SubscriptionId; TableEndpoint; OperatorClientId } }`.
     `New-AzureAdapter` must therefore be exported (a documented exception to the Public-only
     rule).
  4. Write a one-line summary: runId, status and counts. Never tokens.
  5. `throw` when the status is `rejected` or `unavailable`, so the Automation job shows
     Failed.

**Checkpoint**: US1 scenario tests pass. The MVP patches and audits honestly.

---

## Phase 4: User Story 2 - Untrusted or tampered plans are rejected (Priority: P1)

**Goal**: A plan that fails trust gives zero VM changes, a distinct recorded reason, and no
fallback.

**Independent Test**: Run with tampered, wrong-source, no-pin, invalid and unavailable plans.
The mutation log has zero `InstallPatches`, `RestartVm` and `RunSessionCheck` calls and zero
`GetVms` calls. One run record has the right `status` and `trustResult`.

### Tests for User Story 2 ⚠️

- [X] T029 [P] [US2] Write `src/insub-maintenance/tests/Scenario/US2.PlanTrust.Tests.ps1`:
  - Story 2 scenario 1: a digest not in the index gives `rejected` / `untrusted`.
  - Scenario 2: a different repo, and a tag resolving to another SHA. Both are `rejected`.
  - Scenario 3: a 503 gives `unavailable`, distinct from untrusted.
  - Scenario 4: a previously trusted revision is still served by the fake, but the run does
    not use it.
  - Edge "Tag moved to unapproved content": the tag moves to a SHA whose index lacks the
    digest. The run is rejected, with no fallback to the earlier SHA.
  - No pin gives `untrusted` / `no pin`.
  - A plan with `schemaVersion` 2 gives `rejected` / `invalid`.
  - Run ID selection after a trust failure follows data-model.md: the administrator window
    occurrence if the tag parses, otherwise the UTC day. A second tick in the same day writes
    no second record.
  - A tick that is rejected mid-window, followed by a trusted tick in the same window: both the
    `trust` row and the `run` row exist, and neither overwrote the other.
  - Every assertion includes "zero VM mutations".

### Implementation for User Story 2

- [X] T030 [US2] Extend `src/insub-maintenance/Tuxlet.Maintenance/Public/Invoke-MaintenanceRun.ps1`
  with the trust-failure path:
  - Pick the run ID per the data-model.md rule ("Trust is evaluated first, on every tick").
  - Write the record with `Add-TerminalRunRecord -Kind trust`. `status` is `rejected` for
    `untrusted` / `invalid` and `unavailable` for `unavailable`. It also carries
    `trustResult`, `trustReason`, `statusReason`, `startedAt` and `endedAt`.
  - Then return. `GetVms` is never called, no lock is taken, and the `run` row of any run in
    progress is not touched.
- [X] T031 [US2] In `src/insub-maintenance/Tuxlet.Maintenance/Private/Trust/Get-TrustedPlan.ps1`,
  add a defensive check that the revision used for both fetches equals the SHA that
  `Resolve-PlanRevision` returned. Add a comment that cites FR-006 explaining why there is no
  cache.

**Checkpoint**: US1 and US2 pass. The P1 MVP is complete.

---

## Phase 5: User Story 3 - Ineligible VMs stay unchanged (Priority: P2)

**Goal**: Every non-eligible VM is skipped with a specific reason, and the operator never
changes power state.

**Independent Test**: Use a fake with one VM per skip category next to eligible VMs. The
skipped VMs have zero mutation-log entries and unchanged `PowerState` and `BootCount`.

### Tests for User Story 3 ⚠️

- [X] T032 [P] [US3] Write `src/insub-maintenance/tests/Scenario/US3.Eligibility.Tests.ps1`:
  - Story 3 scenario 1: stopped or deallocated gives `notRunning`, and the VM stays stopped.
  - Scenario 2: VM-level and subscription-level `disabled`.
  - Scenario 3: no owner tag, or another deployment, gives `unowned`.
  - Scenario 4: `ineligible:notTargeted`, `ineligible:unsupportedOs`,
    `ineligible:setupIncomplete` and `ineligible:platformAutoPatching`.
  - Scenario 5: the VM is stopped between `GetVms` and install, giving `skipped` /
    `notRunning`. A deleted VM (`GetPowerState` throws NotFound) gives `skipped` /
    `notRunning` with reason "deleted". In both cases there is no start and no install.
  - Edge "Invalid enablement setting" at VM scope gives `disabled:settingInvalid`. At
    subscription scope, every VM gets `disabled:settingInvalid` and the run record's
    `statusReason` says so.
  - Edge "Missing attribution": owner present but deployment missing gives `unowned`.
  - Precedence: a VM that is disabled *and* stopped reports `disabled`.
  - FR-008: across the whole suite, the mutation log never contains a method outside
    `InstallPatches`, `AssessPatches`, `RunSessionCheck`, `RestartVm` and the table writes.

### Implementation for User Story 3

- [X] T033 [US3] Extend `src/insub-maintenance/Tuxlet.Maintenance/Private/Eligibility/Get-VmEligibility.ps1`.
  The final rule order is:
  1. `disabled`.
  2. `disabled:settingInvalid`: a `tuxlet-maintenance` value other than `enabled` or
     `disabled`, at either scope (FR-009 treats it as disabled).
  3. `notRunning`.
  4. `unowned`.
  5. `ineligible:notTargeted`.
  6. `ineligible:unsupportedOs`.
  7. `ineligible:setupIncomplete`: the `Config.TagSetupState` tag is not `ready`.
  8. `ineligible:platformAutoPatching`: `patchMode` is `AutomaticByPlatform` (research R13).

  The tag names come from `Config.TagOwner`, `Config.TagDeployment` and `Config.TagSetupState`,
  defaulting to `tuxlet-owner`, `tuxlet-deployment` and `tuxlet-setup-state`.
- [X] T034 [US3] In `src/insub-maintenance/Tuxlet.Maintenance/Private/Patching/Invoke-VmMaintenance.ps1`,
  call `GetPowerState` immediately before install:
  - Not running gives `skipped` / `notRunning`.
  - A NotFound exception gives `skipped` / `notRunning` / "deleted".
  - Losing the VM after install starts gives `failed` with the current stage and the reason
    "observed state: <state>".

  The operator never calls start, stop or create.
- [X] T035 [US3] In `src/insub-maintenance/Tuxlet.Maintenance/Public/Invoke-MaintenanceRun.ps1`,
  set the run record's `statusReason` to "subscription maintenance setting invalid" when the
  subscription-scope tag is invalid.

**Checkpoint**: US1, US2 and US3 pass.

---

## Phase 6: User Story 4 - Reboots wait for active sessions (Priority: P2)

**Goal**: A reboot is never issued while an interactive SSH session is open or the session state
is unknown. A held reboot completes once at a later run.

**Independent Test**: A fake VM with a reboot-requiring patch and `SshSessions=1` gives
`rebootHeld` with zero `RestartVm` calls. Then set `SshSessions=0` and advance to the next
window: exactly one `RestartVm`, and the result is `succeeded` / `rebooted`.

### Tests for User Story 4 ⚠️

- [X] T036 [P] [US4] Write `src/insub-maintenance/tests/Scenario/US4.RebootHold.Tests.ps1`:
  - Story 4 scenarios 1–5. Scenario 4 runs three consecutive windows with the session open.
    Scenario 5: the session check throws, times out or returns garbage, giving `unknown` and a
    hold.
  - FR-011: at most one `RestartVm` per VM per run.
  - A VM that is not running 10 minutes after restart gives `failed` / `reboot`.
  - Re-assessment failing after a reboot gives `unverified` / `rebootStatus=rebooted`.
  - The `rebootIssuedAt` marker is written before `RestartVm` (mutation-log order).
- [X] T037 [P] [US4] Write `src/insub-maintenance/tests/Unit/SessionCheck.Tests.ps1`. It covers
  `ConvertFrom-SessionCheckOutput`:
  - `{"sshSessions":0}` gives none.
  - `{"sshSessions":2}` gives open.
  - Empty output, non-JSON, a negative count and extra fields all give unknown.

  It also checks that `get-ssh-session-count.sh` prints only that JSON shape. The test runs
  the script under `bash` when it's available and skips with a reason otherwise.

### Implementation for User Story 4

- [X] T038 [P] [US4] Write `src/insub-maintenance/runbooks/vm-scripts/get-ssh-session-count.sh`,
  a POSIX `sh` script, read-only, with no usernames in its output.
  - It counts interactive SSH sessions: `who` entries on `pts/*` whose session `Service` is
    `sshd` according to `loginctl show-session`.
  - If `loginctl` is missing, it counts `pts/*` entries from `who` alone.
  - It prints exactly `{"sshSessions":<n>}` and exits 0.
  - Any internal error prints nothing and exits non-zero.
- [X] T039 [P] [US4] Implement `ConvertFrom-SessionCheckOutput` and
  `Get-SessionState -Adapter -Vm` in
  `src/insub-maintenance/Tuxlet.Maintenance/Private/Patching/Get-SessionState.ps1`. It returns
  `none`, `open` or `unknown`. Any exception, a timeout over 60 seconds, or unparseable output
  gives `unknown` (FR-010).
- [X] T040 [US4] Add `RunSessionCheck` to
  `src/insub-maintenance/Tuxlet.Maintenance/Private/Adapters/New-AzureAdapter.ps1`, using
  `Invoke-AzVMRunCommand -CommandId RunShellScript -ScriptString` with the script content
  embedded in the module. Also add `RestartVm` (`Restart-AzVM`) and `GetPowerState`
  (`Get-AzVM -Status`, the `PowerState/*` code). Extend `AzureAdapter.Tests.ps1` to cover them.
- [X] T041 [US4] Replace the US1 placeholder in
  `src/insub-maintenance/Tuxlet.Maintenance/Private/Patching/Invoke-VmMaintenance.ps1` with the
  data-model reboot branch:
  1. If `RebootPending`, call `Get-SessionState`.
     - `open` or `unknown` gives `rebootHeld`, with `rebootStatus=held` and `sessionState`.
     - `none` sets the marker `RebootIssuedAt=Now()`, then calls `RestartVm`.
  2. Poll `GetPowerState` every 30 seconds for up to 10 minutes.
  3. Once the VM is running, re-assess and classify. The result is `succeeded` with
     `rebootStatus=rebooted`, or `unverified`.
  4. If it never returns to running, the result is `failed` / `reboot`.

  `action` is `patchAndReboot`, or `rebootOnly` when `updatesApplied` is 0.

**Checkpoint**: US1–US4 pass.

---

## Phase 7: User Story 5 - Administrators can see maintenance health (Priority: P3)

**Goal**: A passive health row plus reader functions let an administrator answer "did it run,
what happened, why" from subscription data alone. Missed runs are visible without the service
running.

**Independent Test**: After a completed run, a rejected run and the clock advanced past
`nextDueBy`, `Get-MaintenanceHealth` shows the last success, the last status, the trust status
and `Missed=$true`. `Get-MaintenanceRunReport` lists per-VM outcomes with reasons.

### Tests for User Story 5 ⚠️

- [X] T042 [P] [US5] Write `src/insub-maintenance/tests/Scenario/US5.Health.Tests.ps1`:
  - Story 5 scenario 1: the report shows the start and end, the revision, the trust result,
    and per-VM outcomes with reasons.
  - Scenario 2: with the clock past `nextDueBy`, `Missed=$true` without running the service.
  - The health row is updated after completed, rejected, unavailable and skipped runs.
  - At the start of a run after a gap, exactly one `missed` run record is written, and a
    second tick writes no duplicate.
  - The health row validates against `health.schema.json`.
  - SC-007: the `run` row's `endedAt` and the health row's `updatedAt` are written in the same
    tick as the last `vmresults` row, at most 15 fake-clock minutes after it. A missed run is
    visible through `Get-MaintenanceHealth` exactly when `now > nextDueBy`.
  - Scenario 3 (access denial) is RBAC. It is covered by T050 (role assignments) and the
    quickstart live scenario 6, and it is noted as not unit-testable.

### Implementation for User Story 5

- [X] T043 [P] [US5] Implement `Update-HealthRow -Adapter -RunRecord -Plan` in
  `src/insub-maintenance/Tuxlet.Maintenance/Private/Records/Update-HealthRow.ps1`.
  - It upserts `runs` / `health` / `subscription` with `updatedAt`, `lastRunId`,
    `lastRunStatus`, `lastRunEndedAt`, `lastSuccessfulRunEndedAt` (kept unless the status is
    `completed`), `planTrustStatus`, `planRevision`, `windowSettingStatus`, and
    `nextDueBy = lastSuccessfulRunEndedAt + maxIntervalDays`.
  - `nextDueBy` stays unchanged when no plan is trusted.
- [X] T044 [US5] Implement `Test-MissedRun` in
  `src/insub-maintenance/Tuxlet.Maintenance/Private/Schedule/Test-MissedRun.ps1`.
  - The run is missed if the health row's `nextDueBy < windowStart`.
  - Then write one `missed` record with `Add-TerminalRunRecord -Kind missed`, run ID =
    `Get-RunId -Start nextDueBy`.
  - Call it from `Invoke-MaintenanceRun.ps1` after the lock is acquired. Also call
    `Update-HealthRow` after every run-record write in `Invoke-MaintenanceRun.ps1`.
- [X] T045 [P] [US5] Implement the reader functions:
  - `src/insub-maintenance/Tuxlet.Maintenance/Public/Get-MaintenanceHealth.ps1` returns the
    health row plus derived `Missed` (`now > nextDueBy`) and `NeverRun`
    (`lastSuccessfulRunEndedAt` is null).
  - `src/insub-maintenance/Tuxlet.Maintenance/Public/Get-MaintenanceRunReport.ps1`
    (`-RunId`, or the latest) returns the run record and every vm-result.

  Both are read-only and use only `TableGet` and `TableQuery`.

**Checkpoint**: All five stories pass.

---

## Phase 8: Durability and scale (cross-cutting: FR-003, FR-021, FR-023)

**Purpose**: Overlapping runs, restarts, lost responses, 50 VMs and window cutoff.

- [X] T046 [P] Write `src/insub-maintenance/tests/Scenario/Recovery.Tests.ps1`:
  - Edge "Overlapping runs": a second run with a different run ID while the lock is held gives
    a `skipped` record (RK `skipped`) with reason "previous run active".
  - **Same-window concurrent tick (C1)**: while job A holds the lease mid-run, job B ticks with
    the same run ID. B gets `ActiveElsewhere`, writes nothing and makes zero VM calls. Run A and
    B as real parallel runspaces on one fake state: across 20 iterations there are zero
    duplicate `InstallPatches` for a VM and at most one `RestartVm` per VM per run ID.
  - Lease expiry: kill A after VM 3 (stop its renewals), advance the clock past `expiresAt`,
    and B gets `TakenOver` and finishes the run. A renewal by A after the takeover returns
    `$false`, and A starts no further VMs.
  - A completed run, ticked again in the same window, is a no-op: the `run` row is unchanged
    and there are no new mutations.
  - A tag moved mid-window, then `TakenOver`: the resumed run uses the revision in the `run`
    row, and every `vmresults` row in the run has that revision.
  - Edge "Service restart mid-run": run the same run ID twice, the second time after a
    simulated crash post-install. The result is no duplicate `vmresults` row, no second
    `InstallPatches` for VMs that are final, and a re-assessment for the VM with the
    `install` marker.
  - A crash after `RebootIssuedAt`: on resume there is zero `RestartVm` for that VM, and its
    outcome is verified.
  - SC-006: across 20 randomized crash points, zero duplicate rows and at most one
    `RestartVm` per VM per run ID.
  - FR-021: missed windows are never replayed. After 3 skipped weeks, there is exactly one
    run, plus one `missed` record.
- [X] T047 [P] Write `src/insub-maintenance/tests/Scenario/Scale.Tests.ps1`, covering SC-010:
  - 50 eligible fake VMs, where each install advances the fake clock by 40 minutes, with a
    4-hour window and `ThrottleLimit 1`.
  - The run starts no new VM after `windowEnd - perVmTimeout`. Every VM has exactly one result,
    and the rest are `notReached` / "window ended".
  - The next window's run picks up the `notReached` VMs.
  - Repeat with `ThrottleLimit 4` to exercise the parallel path.
- [X] T048 Implement resume in
  `src/insub-maintenance/Tuxlet.Maintenance/Public/Invoke-MaintenanceRun.ps1` and
  `Private/Patching/Invoke-VmMaintenance.ps1`, per data-model "Resume rules":
  - If `Enter-RunLock` returns `TakenOver`, re-run `Get-TrustedPlan -Revision` with the `run`
    row's `planRevision` (research R9), and skip VMs with a final `vmresults` row.
  - The `install` and `assess` markers re-enter at assessing.
  - The `RebootIssuedAt` marker means no restart: verify the power state, then assess.
  - `HeldByOther` gives an `Add-TerminalRunRecord -Kind skipped` with "previous run active".
  - `ActiveElsewhere` exits with no record (handled in T026).
- [X] T049 Implement the window cutoff and parallelism in
  `src/insub-maintenance/Tuxlet.Maintenance/Public/Invoke-MaintenanceRun.ps1`:
  - Before starting each VM, if `Now() > windowEnd - perVmTimeoutMinutes`, write
    `notReached` / "window ended".
  - When `-ThrottleLimit > 1`, use `ForEach-Object -Parallel`. Pass only plain data through
    `$using:`: the `AdapterFactory` hashtable, the plan, the run context and the VM. Never pass
    script blocks or the adapter object, because PowerShell 7 rejects script blocks in
    `$using:` and script methods have runspace affinity (research R10). Each runspace imports
    the module by path and calls `& $factory.Command @($factory.Arguments)` to build its own
    adapter. The fake shares state through its .NET concurrent state object (T008).
  - Lease renewal (`Update-RunLock`) runs in each runspace after its VM finishes. On a 412, it
    re-reads the lock and retries while the holder is still this job.
  - The runbook passes `-ThrottleLimit 10`.

---

## Phase 9: Infrastructure (cross-cutting)

- [X] T050 Write `src/insub-maintenance/infra/main.bicep`, per research R16. It contains:
  - a UAMI `tuxlet-maint-operator`;
  - a custom role definition with **exactly** the actions in contracts/operator-role.md,
    assigned to the UAMI at subscription scope;
  - a storage account with `allowSharedKeyAccess: false`, `minimumTlsVersion: 'TLS1_2'` and
    `supportsHttpsTrafficOnly: true`;
  - tables `runs` and `vmresults`;
  - the custom data-plane role(s) from contracts/operator-role.md "Data-plane role", assigned
    to the UAMI at **table** scope: read and add only on `vmresults`; read, add and update on
    `runs`. No `delete` anywhere, and no `Storage Table Data Contributor`;
  - a `Storage Table Data Reader` assignment for each entry in `adminPrincipalIds`;
  - an Automation account with the UAMI attached and a PowerShell 7.4 runtime environment;
  - the `Tuxlet.Maintenance` module from parameter `moduleContentUri`;
  - the runbook from `runbookContentUri`;
  - the Automation variables from contracts/admin-settings.md;
  - an hourly schedule and a job schedule linking it to the runbook.

  Every resource is tagged `tuxlet-owner=<ownerId>` (a required parameter), 
  `tuxlet-deployment=<deploymentId>` and `tuxlet-component=insub-maintenance`. This covers
  constitution VII: owner and originating operation. There are no network resources and no
  public IP. Support reader access is **not** created here; it is time-bound and out of band
  (FR-016).
- [X] T051 [P] Write `src/insub-maintenance/infra/main.bicepparam.example` with placeholder
  values only: no real subscription, tenant or principal IDs.
- [X] T052 Write `src/insub-maintenance/tests/Contract/Infra.Tests.ps1`. It runs
  `bicep build --stdout` and asserts that:
  - the custom role actions equal the JSON block in contracts/operator-role.md;
  - the data-plane role assignments are table-scoped, `vmresults` has no `update/action`, and
    no role contains `entities/delete` or `Storage Table Data Contributor`;
  - there are no `Microsoft.Network/*` resources;
  - `allowSharedKeyAccess` is false;
  - every resource has all three tags: `tuxlet-owner`, `tuxlet-deployment` and
    `tuxlet-component`.

  If `bicep` is unavailable, the test is skipped with an explicit reason, never passed.

---

## Phase 10: Polish and cross-cutting concerns

- [X] T053 [P] Write `src/insub-maintenance/tests/Contract/Redaction.Tests.ps1`. It runs every
  scenario fixture once and checks:
  - every written entity validates against its schema (additional properties are rejected);
  - no record or output stream contains `Bearer`, `eyJ` (JWT prefix), `sig=` or the fake
    SSH usernames (FR-016).
- [X] T054 [P] Write `src/insub-maintenance/README.md`. It covers:
  - purpose, with links to the spec, plan and quickstart;
  - layout;
  - how to run the tests;
  - the adapter rule;
  - a pointer to the operating record in research R18;
  - a banner: "experiment branch; not an accepted design".
- [X] T055 Run `Invoke-ScriptAnalyzer -Path src/insub-maintenance -Recurse -Settings
  src/insub-maintenance/PSScriptAnalyzerSettings.psd1` and fix every warning and error.
- [X] T056 Run quickstart.md Part A (A1–A4) through `src/insub-maintenance/tests/Invoke-Tests.ps1`
  and the Bicep commands. Record the pass and fail counts, and every skipped test with its
  reason, in `specs/001-insub-maintenance-operator/speedrun-notes.md` under the retro log.
- [X] T057 Update `specs/001-insub-maintenance-operator/research.md` R18 (the operating record)
  and contracts/operator-role.md if the implementation changed any action, failure mode or
  dependency.

---

## Dependencies and Execution Order

### Phase dependencies

- **Setup (T001–T006)**: T001 first. T002–T006 can then run in parallel.
- **Foundational (T007–T019)**: depends on Setup. T007 comes before T008. T009, T010 and T011 can
  run in parallel. T012 needs T009 and T011. T013 needs T012. T014 comes before T015. The tests
  (T016–T019) can run in parallel once their targets exist.
- **US1 (T020–T028)**: depends on Foundational. This is the MVP.
- **US2 (T029–T031)**: depends on US1's T026, because it extends the orchestrator.
- **US3 (T032–T035)**: depends on US1's T023, T025 and T026.
- **US4 (T036–T041)**: depends on US1's T025 and T027.
- **US5 (T042–T045)**: depends on US1's T026. US2 is needed for the rejected-run health
  assertions.
- **Durability and scale (T046–T049)**: depends on US1 and US4 (the reboot marker).
- **Infrastructure (T050–T052)**: depends only on Setup, and can run in parallel with any
  story.
- **Polish (T053–T057)**: depends on everything above.

### Story dependency graph

```text
Setup → Foundational → US1 (MVP) ─┬─▶ US2 ──▶ US5
                                  ├─▶ US3
                                  ├─▶ US4 ──▶ Durability & scale
                                  └─────────▶ (Infra runs in parallel from Setup)
                                                        └─▶ Polish
```

### Shared-file hot spots (no [P] across these)

- `Public/Invoke-MaintenanceRun.ps1`: T026, T030, T035, T044, T048 and T049, in that order.
- `Private/Patching/Invoke-VmMaintenance.ps1`: T025, T034, T041 and T048.
- `Private/Adapters/New-AzureAdapter.ps1`: T027, T040 and T045.

## Parallel Examples

```text
# Phase 2, after T007-T008:
T009 Test-ContractRecord | T010 Schedule functions | T011 Get-RunId | T014 Resolve-PlanRevision

# US1 tests and pure functions together:
T020 US1 scenario tests | T021 adapter tests | T022 kernel masks | T023 eligibility | T024 outcome

# US4:
T036 scenario tests | T037 session tests | T038 shell script | T039 Get-SessionState

# Anytime after Setup:
T050 main.bicep | T051 bicepparam.example
```

## Implementation Strategy

1. **MVP = Setup + Foundational + US1 + US2.** Both P1 stories are needed: an operator that
   patches without trust checks violates constitution VI. Stop and run `Invoke-Tests.ps1`.
2. **Add US3, then US4.** These are the safety stories: no wrong VMs, and no interrupted
   sessions.
3. **Add US5 and durability and scale.** This covers operational readiness.
4. **Infrastructure and polish.** Run quickstart Part A and record the evidence.
5. **Part B live runs need separate authorization.** Until they run, the live success criteria
   stay unproven.

## Notes

- Commit at each phase checkpoint on `exp/m1-insub-speedrun` and tag it `speedrun/impl-<phase>`.
- Within each story, write tests first and confirm they fail.
- Never mark a task `[X]` unless its tests pass. A skipped test is recorded as skipped, not as
  passed.
- Constitution "Work items": outside the experiment, each user story or phase gets one GitHub
  Issue labelled `spec-work` that links to its section here. No Issue drafts are created on this
  experiment branch, because drafting and publishing are not authorized.
