# Research: In-sub Maintenance Operator (Milestone 1)

Phase 0 output for [plan.md](plan.md).

Each item follows the same format: Decision, Rationale, Alternatives. Items marked *experiment
assumption* originated as stand-ins for the open M1 §7 decision. The merged
[execution](../../docs/adr/2026-12-09-maintenance-operator-execution.md),
[plan-trust](../../docs/adr/2026-12-09-maintenance-plan-trust.md), and
[state-and-identity](../../docs/adr/2026-12-09-maintenance-state-and-identity.md)
ADRs now record those proposals, but remain **proposed**, not accepted. The current trial
authorization and review gaps are recorded in [plan.md](plan.md#constitution-check).

## R1. Hosting and language *(experiment assumption)*

- **Decision**: An Azure Automation account with a PowerShell 7.4 runbook.
  - It runs from an hourly Automation schedule under a user-assigned managed identity (UAMI).
  - The runbook decides on each tick whether a run is due.
- **Rationale**:
  - Automation hosts PowerShell natively.
  - The module files are packaged in a ZIP for Automation import.
  - The schedule is Azure-native, and the managed identity is first-class.
  - An hourly tick gives at most one hour of start-time jitter, which is fine for maintenance
    windows measured in hours.
  - Automation's minimum schedule interval is one hour, which fits.
- **Alternatives**:
  - Azure Functions with a timer trigger. This introduces a different hosting and packaging
    path. The current client stack proposal is separate from the maintenance hosting choice.
  - Logic Apps. Poor testability for eligibility and trust logic.
  - Update Manager scheduled maintenance configurations alone. See R2.

## R2. Update mechanism *(experiment assumption)*

- **Decision**: The runbook orchestrates Update Manager's on-demand APIs on each VM:
  1. `Invoke-AzVMInstallPatch -Linux`, with these settings:
     - `-RebootSetting NeverReboot`;
     - `-ClassificationToIncludeForLinux` taken from the plan;
     - `-PackageNameMaskToExclude` set to the kernel masks (R4);
     - `-MaximumDuration` set to the per-VM limit.
  2. `Invoke-AzVMPatchAssessment` to verify (R3).
  3. If the assessment reports a pending reboot, run the session check (R5).
  4. Then either a controlled `Restart-AzVM` or a held reboot.
- **Rationale**:
  - Update Manager does the per-distro package work, which keeps us Azure-native (VIII).
  - With `NeverReboot` the runbook owns the reboot decision. That allows a session check
    immediately before the reboot, at most one reboot per run (FR-011), and our own
    verification.
  - With `IfRequired`, Update Manager reboots at the end of a long install. The session check
    would then be stale by up to the full install duration, and the hold could not be honored.
- **Custom code justification (VIII)**: Maintenance configurations alone do not implement our
  session-aware reboot hold, runtime plan verification, exact eligibility rules and result
  contract. A hook-based design could add those behaviors, but would still need custom
  coordination across schedules, events and handlers. The custom part here is orchestration
  only; patching stays native.
- **Alternatives**:
  - `IfRequired` reboot setting. Rejected because of the stale session check.
  - Run Command `apt-get`/`tdnf`. Per-distro custom code, and it duplicates Update Manager.
  - Maintenance configurations with pre and post events. More moving parts (Event Grid), and
    still no session-aware hold.

## R3. Verification of results (FR-014, SC-001)

- **Decision**: After installing, the runbook calls `AssessPatches` on the VM. A result is
  `succeeded` only if all of these hold:
  1. the assessment completed;
  2. zero available patches remain in the plan's classes, excluding kernel patches;
  3. `rebootPending` is false;
  4. the VM power state is `running`.

  If the assessment fails or times out, the result is `unverified`. An install error is
  `failed` with stage `install`.
- **Rationale**: The assessment is an on-VM check of the package manager's state, so it meets the
  rule that "a command return code alone is not enough". Resource Graph patch data is too slow
  and keeps assessment data for only 7 days, so it is not used for verification.
- **Alternatives**:
  - Trusting the install result status. Rejected under FR-014.
  - A Run Command that lists upgradable packages. Per-distro parsing, which duplicates the
    assessment.

## R4. Kernel exclusion and withheld count (FR-012, SC-009)

- **Decision**: The service always excludes kernels with a fixed, built-in list of package-name
  masks. The plan cannot override it.
  - Debian/Ubuntu: `linux-image-*`, `linux-headers-*`, `linux-modules-*`, `linux-generic*`,
    `linux-azure*`, `linux-virtual*`, `linux-tools-*`, `linux-cloud-tools-*`, `linux-signed-*`.
  - RPM (Azure Linux): `kernel`, `kernel-*`.

  The withheld count is the number of available patches in the post-install assessment whose
  names match these masks.
- **Rationale**: FR-012 applies "even if the plan's declared update classes would include them".
  Keeping the masks in code makes that hold even against a trusted-but-wrong plan.
- **Risk**: Metapackages such as `linux-azure` pull kernels in through dependencies, which is why
  they are masked. Live runs must confirm that no kernel package changes (SC-009) by comparing
  `uname -r` and the installed kernel package list before and after. That comparison runs in the
  live test harness only, not in the product, to avoid collecting VM content.
- **Alternatives**:
  - Plan-supplied masks. Rejected because the plan could re-enable kernels.
  - `apt-mark hold`. Changes VM state outside our scope.

## R5. Session detection (FR-010)

- **Decision**: Use `Invoke-AzVMRunCommand -CommandId RunShellScript` with
  `get-ssh-session-count.sh`.
  - The script counts interactive SSH sessions: login sessions on a `pts/*` terminal whose
    parent process is `sshd`, taken from `who` cross-checked with `loginctl list-sessions`.
  - It prints only `{"sshSessions": <n>}`.
  - A Run Command failure, a timeout (60 s) or unparseable output gives `unknown`, which holds
    the reboot.
- **Rationale**:
  - The output is a single count, with no usernames or commands, which meets the "no VM
    content" constraint.
  - Run Command uses the VM agent, so no inbound network access is needed.
- **Known limits (spec gaps already accepted)**:
  - Non-pty SSH sessions are not detected. That includes VS Code Remote-SSH server processes
    without a pty, `tmux` or `screen` detached sessions, and agents.
  - The check and the reboot are separated by about 2 Run Command latencies, typically under 60
    seconds. A session opened in that window is interrupted. This is recorded as a residual risk.
- **Alternatives**:
  - Install a VM extension or daemon that reports sessions. Adds a resource on the VM and a new
    component.
  - `IfRequired` reboot. See R2.

## R6. Plan trust (FR-004–FR-006)

- **Decision**: Plans are fetched as follows.
  1. **Pin.** The pin is stored as Automation variables `PlanRepo` (`owner/repo`), `PlanTag`,
     `PlanPath` and `DigestIndexPath`. The template sets them at deployment, and only an
     administrator changes them.
  2. **Resolve.** Read the tag from git's smart-HTTP ref advertisement:
     `GET https://github.com/{repo}.git/info/refs?service=git-upload-pack`. Parse the pkt-line
     response for `refs/tags/{tag}`. For an annotated tag, the peeled line
     `refs/tags/{tag}^{}` gives the commit SHA, so no second request is needed. A tag missing
     from the advertisement is `untrusted` / `tag not found`.
  3. **Fetch.** Get `https://raw.githubusercontent.com/{repo}/{commitSha}/{PlanPath}` and
     `{DigestIndexPath}` at the same SHA.
  4. **Verify.** Compute SHA-256 over the plan file's raw bytes. The plan is trusted only if
     the index contains an entry with `path == PlanPath` and `sha256 ==` the computed value.
  5. **Validate.** Parse the plan and validate it against
     [maintenance-plan.schema.json](contracts/maintenance-plan.schema.json). A failure here is
     `invalid`.
  6. **Classify failures.** Failures map to these reasons:
     - `untrusted`: no pin, wrong repo, tag not found, digest mismatch or entry missing.
     - `invalid`: schema or parse failure.
     - `unavailable`: network failure, 5xx, or throttling (HTTP 429, or 403 with rate-limit
       headers).
  7. **No fallback.** Nothing is cached between runs.
- **Rationale**:
  - Only public GitHub endpoints are used, unauthenticated, so there is no secret (constitution
    I and II).
  - Trust is evaluated on every hourly tick (see data-model "Trust is evaluated first"). The
    REST API's unauthenticated limit is 60 requests per hour **per source IP**, and Automation
    cloud sandboxes share egress IPs with other tenants. Throttling there would show up as
    `unavailable` and block patching for reasons unrelated to this subscription. Ref discovery
    and raw content are not counted against the REST API quota. That is three requests per
    tick: refs, plan and index.
  - *Unverified*: GitHub's general limits on git smart-HTTP and raw content at this volume.
    Recorded in speedrun-notes.md for the live run.
- **Publisher obligations**: protect the release tag with a GitHub tag ruleset, and update the
  digest index in the same commit as the plan. These are documented in the operating record.
- **Alternatives**:
  - Pinning a commit SHA. Rejected at clarify (Q1).
  - Sigstore or GPG signing. Deferred to M2 (CR-15 gap).

## R7. State and audit store (FR-002, FR-015, FR-016)

- **Decision**: Use Azure Table storage in a dedicated storage account in the hosting
  subscription.
  - **Settings.** `allowSharedKeyAccess: false`, minimum TLS 1.2, public network access
    enabled for the Automation cloud sandbox (see the note below).
  - **Tables.**
    - `runs` holds run records, trust, missed and skipped records, the lock row, the health
      row and per-VM progress markers. These are the operator's working state.
    - `vmresults` holds only the audit entries: one per VM per run, insert-only.
  - **Keys.** PartitionKey is the run ID. In `vmresults`, RowKey is the VM resource ID hashed
    to be key-safe. In `runs`, RowKey is a fixed record kind (`run`, `trust`, `missed`,
    `skipped`) or `progress:<hash>`.
  - **Writes.** Audit writes use REST `Insert Entity`. A 409 Conflict means the entry already
    exists and counts as idempotent success.
  - **Access.** A custom data-plane role, *Tuxlet Maintenance Records Writer*, is assigned per
    table, with no `delete` anywhere:
    - on `vmresults`: `entities/read` and `entities/add/action` only, so it can insert but not
      update or delete;
    - on `runs`: `entities/read`, `entities/add/action` and `entities/update/action`.

    Administrators get *Storage Table Data Reader*. Support gets a reader grant only through a
    time-bound PIM-eligible assignment. *Unverified*: that Insert Entity needs only
    `add/action` when assigned at table scope. Checked in the live run.
- **Rationale**:
  - Table storage is cheap, queryable from the portal, `az` CLI and PowerShell, and in the
    subscription.
  - Deterministic keys deduplicate inserted records without a separate deduplication store.
- **Residual risk**:
  - The intended VM audit role permits read and insert, not update or delete. Actual
    table-scoped enforcement remains unverified live; this is not immutable storage.
  - Run-level records in `runs` (including rejected, missed and skipped records) can still be
    updated by the operator, though not deleted, because the lock, health and progress rows
    share that table.
  - A subscription Owner can delete anything. M2 could add immutable blob export. This is
    recorded in the operating record.
- **Network note**: Automation cloud jobs have no VNet integration. Private endpoints would
  require a Hybrid Runbook Worker, which is out of scope for the experiment. Access is
  identity-only, with shared key disabled.
- **Alternatives**:
  - Log Analytics custom table. Append-only and queryable with KQL, but it can't deduplicate on
    write, so it fails SC-006 without a second store.
  - Automation variables. Size limits and no queries.
  - Cosmos DB. Cost and overkill.

## R8. Single active run (FR-003)

- **Decision**: A lock row lives in `runs` (`PK=lock`, `RK=subscription`), with fields `runId`,
  `holderId`, `acquiredAt`, `heartbeatAt` and `expiresAt`.
  - **Holder.** Each job invocation generates a random `holderId` (a GUID) at start. The holder
    is the job, not the run, so two jobs working on the same run ID can tell each other apart.
  - **Lease.** `expiresAt` = now + `perVmTimeoutMinutes` + 15 minutes (60 minutes by default).
    The holder renews the lease with `If-Match` after each VM finishes, and before starting
    each VM. A hung Azure call can outlive this interval; lease expiry does not prove that the
    earlier job or its Azure operation has stopped.
  - **Acquire.** Insert the row, or replace it with `If-Match: <etag>` when the lease has
    expired. A 412 Precondition Failed means another job won the race.
  - **Results:**
    - `Acquired`: no lock, or an expired lock for a different run ID. Start a new run.
    - `TakenOver`: an expired lock for the **same** run ID. Attempt application-level
      resumption (R9); expiry alone does not establish that the earlier Azure work ended.
    - `ActiveElsewhere`: an unexpired lock for the **same** run ID held by another job. This
      tick exits without writing anything, because the run is already being worked on. This is
      the normal case for the hourly ticks during a long run.
    - `HeldByOther`: an unexpired lock for a **different** run ID. The new run is recorded as
      `skipped` with reason `previous run active` (spec edge "Overlapping runs").
  - **Lost lease.** If a renewal returns 412 or finds another `holderId`, the job stops
    starting new VMs, finishes the VM it is on, and exits. The new holder resumes from the
    markers.
  - **Release.** On completion the holder sets `expiresAt` = now.
- **Rationale**: ETag conditional writes arbitrate acquisition of the lock row. Per-job holder
  IDs keep another tick from joining a run with a live lease. They do not fence Azure side
  effects after expiry, so the trial requires inspection of interrupted or hung jobs before
  another job acts.
- **Alternatives**:
  - A blob lease. Maximum 60 seconds, so it needs renewal from parallel runspaces.
  - Automation job metadata. Microsoft documents a
    [job-list overlap guard](https://learn.microsoft.com/en-us/azure/automation/manage-runbooks#prevent-concurrent-jobs).
    This is not the conditional-write and per-VM progress model used here; equivalent race
    handling and recovery would need validation.

## R9. Run identity and resumption (FR-021, SC-006)

- **Decision**: The run ID is
  `{subscriptionId}:{windowStartUtc:yyyyMMddTHHmmZ}`, the occurrence of the effective window.
  - Every tick inside the same window computes the same run ID.
  - Before taking the lock, a tick reads the `run` record. If its status is `completed`, the
    tick does nothing. The run is never reopened or recounted.
  - A resumed run (`TakenOver`) uses the plan revision already in its `run` record. It
    re-verifies that revision against its digest index, without resolving the tag again. A
    revision published mid-window takes effect at the next window, so one run never mixes
    revisions (FR-004, FR-017).
  - Run counts are computed from the `vmresults` rows in the run's partition, not from memory,
    so a resumed run reports the whole run.
  - A VM with a final result row for this run ID is skipped on resume.
  - A VM with an `inProgress` marker row is *re-observed*: assess it, then classify it. It is
    never re-installed blindly.
  - A reboot is recorded with a `rebootIssuedAt` marker *before* `Restart-AzVM`. On resume, a
    marker that is present means the service verifies the reboot and does not issue another.
- **Rationale**: Deterministic keys and markers reduce duplicate records and blind replay;
  they do not establish complete idempotency. A restart marker can be recorded before a
  request that is never issued. Changed windows can prevent locating the interrupted run.
  Missed runs are not replayed because past window occurrences are not enumerated.
- **Note**: Re-observation reduces unnecessary installation, but does not prove an earlier
  asynchronous installation has ended. The initial trial excludes recovery and takeover
  testing; use its stop-and-inspect controls instead.

## R10. Scale and time (FR-023, SC-010)

- **Decision**: VMs are processed with `ForEach-Object -Parallel -ThrottleLimit 10`.
  - PowerShell 7 rejects script blocks passed through `$using:`, and script methods keep
    affinity to the runspace that created them. So the adapter is never passed into a parallel
    runspace. Instead, `Invoke-MaintenanceRun` takes an **adapter factory**, a plain hashtable
    `@{ ModulePath; Command; Arguments }`. Each runspace imports `ModulePath` and calls
    `Command @Arguments` to build its own adapter.
  - Shared state crosses runspaces only as .NET reference types, for example the fake
    adapter's `ConcurrentDictionary` and `ConcurrentQueue` state object.
  - Each runspace of the real adapter signs in with
    `Connect-AzAccount -Identity -AccountId <uamiClientId>`.
  - No new VM is started once `now > windowEnd - perVmTimeout`. VMs not started get
    `notReached` with reason `window ended`.
  - `-MaximumDuration` for each VM is `PT45M`, taken from the plan's `perVmTimeoutMinutes`
    (default 45).
- **Capacity**: 50 VMs at 10 in parallel gives five 45-minute installation waves, or 3.75 hours
  before assessment and reboot overhead. This is not a demonstrated capacity bound and
  exceeds the Automation cloud-job limit. The initial trial uses only a few VMs.
- **Fair share**: Microsoft documents that
  [PowerShell cloud jobs are stopped and not restarted after three hours](https://learn.microsoft.com/en-us/azure/automation/automation-runbook-execution#shared-resources).
  A later hourly tick is a new job, not a platform checkpoint or automatic continuation.
  Application-level resumption is possible only when the run can still be located and its
  recorded revision verified; R9's gaps remain. Forced-interruption testing belongs to the
  broader M1 acceptance work, not the initial trial.
- **Alternatives**:
  - Child runbooks per VM. More jobs to correlate, and no benefit at 50 VMs.
  - Hybrid worker. Adds a VM.

## R11. Administrator settings (FR-001, FR-009)

- **Decision**: Settings are Azure resource tags read through Resource Graph. The full contract is
  in [admin-settings.md](contracts/admin-settings.md).
  - Subscription tag `tuxlet-maintenance` = `enabled` | `disabled`. Absent means enabled.
  - Subscription tag `tuxlet-maintenance-window` sets the administrator's window, for example
    `Sat 02:00 4h UTC`.
  - VM tag `tuxlet-maintenance` = `enabled` | `disabled`.
  - Any other tag value is invalid. An invalid setting fails closed, is treated as disabled and
    is reported.
- **Rationale**:
  - Tags are Azure-native and visible in the portal.
  - They are already the attribution mechanism provisioning uses.
  - Administrators can set them with standard RBAC (Tag Contributor).
- **Alternatives**:
  - Automation variables. Need Automation access and are less visible.
  - A settings table. Custom UI.

## R12. Health signal and missed runs (FR-020, SC-007)

- **Decision**: A health row in `runs` (`PK=health`, `RK=subscription`) is upserted at the end of
  every run and every rejected tick. It contains:
  - `lastRunId`, `lastRunStatus`, `lastRunEndedAt`;
  - `lastSuccessfulRunEndedAt`;
  - `planTrustStatus`, `planRevision`;
  - `nextDueBy`, computed as last success + the plan's maximum interval.

  Readers treat `now > nextDueBy` as **missed**, so a missed run is visible even if the service
  is dead. When the service runs again, it writes one `missed` run record that covers the gap,
  not a backlog. The record is passive and there are no alerts (clarify Q5).
- **Rationale**: Honest state (IV) does not depend on the failing component reporting its own
  failure.
- **Alternatives**: An Azure Monitor alert rule on Automation job failures. Deferred to M2 by
  clarify Q5.

## R13. Conflicting auto-update on VMs

- **Risk**: Ubuntu's `unattended-upgrades` and the Azure `AutomaticByPlatform` patch mode both
  patch VMs outside our control. That includes disabled VMs and kernels, which would break
  FR-008, FR-012 and SC-002.
- **Decision**:
  - The operator reads `osProfile.linuxConfiguration.patchSettings.patchMode`. A VM in
    `AutomaticByPlatform` mode is `skipped` with reason `ineligible: platform auto-patching`.
  - Disabling `unattended-upgrades` is a **provisioning dependency**. It is recorded in the
    operating record and in the spec's Dependencies section.
  - The operator does not change it, because that is outside FR-008 scope.
- **Live test**: Checks `systemctl is-enabled unattended-upgrades` on the test VMs before the run.

## R14. Distribution support

- **Decision**: The initial trial targets Ubuntu 22.04 and 24.04; live behavior is unverified.
  - Azure Linux 3 is treated as supported only if the plan lists it *and* the live run
    confirms that `InstallPatches` works.
  - Until then, the sample plan does not list it.
  - An `InstallPatches` "OS not supported" error maps to `failed` with stage `install` and the
    service error.
- **Rationale**: The Update Manager support matrix lists CBL-Mariner 1 and 2 but not Azure Linux
  3 explicitly, so the evidence is missing and the distribution is not assumed.

## R15. Retention

- **Decision**: Table rows have no TTL. Retention follows the M1 §6.6 diagnostics decision, which
  is a dependency. Resource Graph patch history (30 days for installs, 7 for assessments) is not
  relied on.

## R16. Infrastructure as code

- **Decision**: `infra/main.bicep` deploys these resources:
  - the UAMI;
  - the custom role definitions: the control-plane operator role at subscription scope, and the
    data-plane records role assigned per table (R7);
  - the storage account and tables, with role assignments for the operator and readers;
  - the Automation account (PowerShell 7.4 runtime environment) with the runbook, the module,
    the variables, and an hourly schedule. Attachment to the runbook defaults off until a
    controlled manual run succeeds. Redeploying with attachment disabled does not remove an
    existing attachment; disable the schedule explicitly.

  Every taggable resource is tagged with:
  - `tuxlet-owner=<ownerId>`, the administrator principal responsible for the deployment;
  - `tuxlet-deployment=<id>`, the originating operation;
  - `tuxlet-component=insub-maintenance`.

  This meets constitution VII, which requires owner and originating operation on every created
  resource.
- **Local validation**: `bicep build` and `bicep lint`. `az bicep` failed locally with a
  CoreLib load error, so the standalone Bicep CLI is used. `what-if` needs a subscription and
  is not run.

## R17. Testing approach

- **Decision**:
  - **Pester 5.** The installed 5.2.2 is enough; 5.5 or later is recommended.
  - **Adapter.** All external calls go through one adapter object with script-method members,
    such as `GetVms`, `InstallPatches`, `AssessPatches`, `RunSessionCheck`, `RestartVm`,
    `GetPowerState`, `HttpGet`, `TableInsert`, `TableGet` and `TableReplace`.
  - **Fake.** The fake adapter keeps an in-memory model of VMs and tables, can inject faults
    (timeouts, 409, 412, lost responses), and records every mutating call so that "zero
    changes" can be asserted.
  - **Test layers.**
    - Unit tests: pure functions.
    - Contract tests: samples and records validate against the schemas.
    - Scenario tests: one `Describe` per user story and one `It` per acceptance scenario and edge
      case.
  - **Lint.** PSScriptAnalyzer with default rules.
- **Rationale**: Scenario tests against the fake cover every acceptance scenario (IX, unit
  level). Live runs cover the rest.

## R18. Operating record draft (FR-022)

| Field | Value |
|---|---|
| Owner | TODO: a named Tuxlet team owner. A human must set this; it is not invented here. |
| Hosting | Azure Automation account (PowerShell 7.4) in the hosting subscription, hourly schedule |
| Identity | UAMI `tuxlet-maint-operator`, custom role [operator-role.md](contracts/operator-role.md), plus the *Tuxlet Maintenance Records Writer* data role, implemented as two table-scoped definitions (no delete anywhere; `vmresults` read + add; `runs` read + add + update). Role names carry the deployment ID because custom role names are tenant-unique. |
| Data boundary | Reads VM metadata and tags, update metadata and an SSH session count. Writes run and VM records to the subscription's storage account. Outbound: public GitHub (plan fetch only). No VM content, no secrets. |
| Health signal | Health row (R12). `nextDueBy` overdue means missed. `lastRunStatus` shows the outcome. |
| Failure modes | Plan untrusted, invalid or unavailable: no VM changes. An active lease blocks another holder. Azure work can outlive an expired lease. Storage failure blocks work that cannot establish coordination and records; it does not undo submitted actions. PowerShell cloud jobs stop at three hours without automatic restart. VM outcomes can be failed, unverified or not reached. Error text is redacted before records or job output. See the trial procedure for interrupted-run, stale-health and unissued-restart-marker gaps. |
| Recovery | For the trial, disable scheduling and inspect both jobs and Azure operations after interruption or a hung call. Do not start a replacement while work may still be active. A later tick can attempt R9 resumption only within the applicable window and with verifiable recorded inputs. No backlog replay or proven recovery-time objective. |
| Dependencies | Provisioning writes attribution/setup tags and prevents independent guest patching. The publisher protects the tag and maintains the digest index. Retention remains an M1 §6.6 decision. The template explicitly imports Az.Accounts 5.5.3, Az.Compute 11.9.0, Az.ResourceGraph 1.3.0 and Az.Resources 10.2.0; validate actual import completion. Outbound plan endpoints: `github.com` (git smart-HTTP `info/refs`) and `raw.githubusercontent.com`. |
