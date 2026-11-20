# Tuxlet Constitution

## Core Principles

### I. Open Source and Public-Ready

- Tuxlet MUST be buildable and runnable with public tooling, public images and public artifacts.
- The product path MUST NOT depend on internal-only services, package feeds, image galleries or
  corporate-only endpoints.
- Commits MUST NOT contain confidential, customer-identifying or private-company information.
- Private assets (images, scripts, dependencies) MAY be referenced through configuration; they
  MUST NOT be vendored into the repository.

Rationale: the repository is intended to become public; anything committed must be safe to
publish, and anyone with a public account and an Azure subscription must be able to run it.

### II. Subscription Boundary and Least Privilege

- Compute, state and orchestration MUST run in the hosting Azure subscription.
- Each actor (administrator, developer, operator, setup, support) MUST use a separate,
  minimally scoped identity. Shared service principals, user secrets and platform standing
  access are prohibited.
- The platform-hosted path MUST use the same role model and permissions as
  bring-your-own-subscription; no platform-only permissions on the product path.
- Diagnostics MUST stay in the hosting subscription by default. Cross-boundary telemetry
  requires an approved, privacy-reviewed, documented path that names its fields, purpose,
  retention and access.

Rationale: a single role model avoids redesign when customers bring their own subscriptions,
and keeps blast radius and data exposure bounded per subscription.

### III. The CLI and Shared Core Are the Product

- All behavior MUST live in the shared core and be exposed through the CLI.
- The VS Code extension MUST NOT contain business logic; it invokes core behavior and renders
  results.
- Machine-readable output and exit codes are versioned contracts; breaking changes MUST bump
  the contract version.

Rationale: one implementation keeps terminal, automation and editor behavior consistent and
testable.

### IV. Honest State and Safe Failure

- Reported status MUST reflect observed reality. Missing data MUST be shown as missing, never
  as success.
- Ready MUST be composed from verified checks, not inferred from resource creation.
- Failures MUST name the failing stage and any leftover resources.
- Requested assets MUST NOT be silently substituted; missing, unauthorised or mismatched
  inputs block the operation.
- A failed customization MUST leave the VM and its logs available for inspection.

Rationale: developers and operators act on status; false success costs more than an honest
failure.

### V. Durable, Idempotent Operations

- Operations MUST survive client disconnect and be recoverable by any authorised client.
- Retries, restarts, lost responses and concurrent actors MUST NOT create duplicate resources
  or replay steps that are unsafe to repeat.
- Background and scheduled work MUST NOT require the developer's machine.

Rationale: laptops sleep, networks drop and multiple clients act at once; correctness cannot
depend on one client staying connected.

### VI. Trusted Runtime Configuration

- Catalogs and maintenance plans loaded at runtime MUST come from a pinned source and be
  integrity-verified before use.
- Tampered, untrusted or unpinned content MUST be rejected and the rejection reported.
- Automated actions MUST be scoped to eligible, owned and enabled resources; all other
  resources MUST remain unchanged.

Rationale: runtime-loaded configuration lets fixes reach every install without upgrades, which
also makes its source a high-value attack target.

### VII. Attributable and Auditable

- Every created resource MUST be tagged with its owner and originating operation.
- Every mutating automated action MUST record an audit entry in the hosting subscription.
- Logs and diagnostics MUST redact secrets and be readable only by authorised identities.
- Support access MUST be explicit, time-bound and revocable.

Rationale: responsibility for every VM and action must be resolvable after the fact, without a
central database.

### VIII. Azure-Native First, Simple by Default

- An Azure-native capability MUST be evaluated before custom service code; custom code requires
  a documented reason.
- Every background function MUST document its owner, hosting, data boundary, health signal,
  failure mode and recovery approach.

Rationale: every custom component is something users run, pay for and cannot be forced to
upgrade; fewer moving parts means fewer unsupported outcomes.

### IX. Evidence Over Assertion

- Every behavior change MUST ship with automated tests covering its acceptance scenarios.
  Test-first is encouraged but not mandated.
- Milestone gates additionally MUST be proven by controlled live runs from recorded inputs,
  with full cleanup of test resources and grants.
- Mocks, demos, merged code or resource creation alone are not evidence of done.

Rationale: acceptance is a claim about real behavior in a real subscription, and needs proof
that can be reproduced.

## Security and Privacy Constraints

- Provisioning MUST NOT create a public IP by default.
- All identities and role assignments MUST follow least privilege, scoped to the narrowest
  resource that works.
- Exceptions to any control MUST be time-bound and record approver, reason, scope and expiry.
- Telemetry fields, purpose, retention and access MUST be approved before broad rollout.
- VM content MUST NOT be collected by default.
- The threat model MUST be refreshed before broad rollout and after changes to identity,
  network or runtime-configuration trust.

## Development Workflow

- **Decisions.** ADRs in `docs/adr` are human-owned; agents MUST NOT accept or rewrite them.
  Designs in `docs/internal` are input, not approved requirements. Critical-path build work
  starts only after its governing decision is recorded.
- **Specs.** Behavioral specs are AI-drafted and human-approved. Approval MUST be recorded from
  an identifiable human review and never invented.
- **Spec Kit pilot (scoped exception).** For the Milestone 1 In-sub Service (maintenance
  operator) only, the native Spec Kit layout is authoritative: `specs/NNN-<name>/` with
  `spec.md`, `plan.md` and `tasks.md`; sequential numbering is permitted there. Each
  `/speckit-*` step ends at a human review gate. All other work follows
  `docs/specs/README.md` (unnumbered `docs/specs/<capability>.md` via `design-to-spec` and
  `spec-to-work`). The pilot ends at the Milestone 1 exit decision, when the team records
  whether to adopt, adapt or drop Spec Kit.
- **Confidential inputs.** Internal documents such as customer requirements MAY inform specs
  and MAY be cited by requirement ID for traceability. Their text, people's names and customer
  identities are never committed, and every spec MUST state the required behavior in full
  without requiring readers to access the confidential source.
- **Work items.** Objectives, epics, features and PBIs are tracked in Azure DevOps per
  `docs/internal/work-tracking.md`. Within the Spec Kit pilot, `tasks.md` is authoritative for
  task breakdown and task status; `/speckit-implement` marks tasks complete there. Each user
  story or phase in `tasks.md` has one GitHub Issue, labelled `spec-work`, that links to its
  `tasks.md` section without copying it and closes through its PRs; PBIs link those Issues.
  Individual tasks are not mirrored into Issues. Drafting does not authorize publishing
  Issues or PRs, implementation, or cloud operations.
- **Pull requests.** PRs MUST link the requirement headings they satisfy and report supporting
  evidence and remaining gaps.
- **Conflicts.** Conflicts between sources MUST be surfaced to a human, never silently resolved.

## Governance

- This constitution supersedes conflicting practice documents but not accepted ADRs; a conflict
  with an accepted ADR is raised to a human for resolution.
- Amendments are made by pull request and require named human approval from the Tuxlet Team.
- Versioning follows semantic versioning: MAJOR for removing or redefining a principle or
  governance rule; MINOR for a new principle or section or materially expanded guidance; PATCH
  for clarifications and wording.
- Every `/speckit-plan` Constitution Check MUST gate against these principles. Violations
  require a justified entry in the plan's Complexity Tracking table, or the plan does not
  proceed.
- Reviewers verify compliance on every PR within the Spec Kit pilot scope.
- Runtime development guidance lives in `.github/copilot-instructions.md`.

**Version**: 1.0.0 | **Ratified**: TODO(RATIFICATION_DATE): set when the Tuxlet Team approves the constitution PR | **Last Amended**: 2026-11-18
