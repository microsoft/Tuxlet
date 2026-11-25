# Speedrun experiment notes (not for merge)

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
