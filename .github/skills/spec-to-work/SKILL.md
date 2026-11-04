---
name: spec-to-work
description: >-
  Turn an approved Tuxlet spec into a small implementation plan and
  dependency-linked Issue drafts. Use when breaking reviewed requirements into
  agent-sized work or reconciling a plan with a revised spec.
---

# Spec to work

Draft bounded work from an approved contract. This skill does not publish the
backlog or start implementation.

## Inputs

- The spec path and the requirements to deliver, or the whole approved spec.
- Existing plan and work-item references, when available.

## Procedure

1. Read the spec, relevant source decisions and repository instructions, and the
   [plan conventions and template](../../../docs/internal/plans/README.md).
   Confirm the spec's human approval applies to the current content, not just
   its status label. Use a reviewed revision or explicit approval of the current
   uncommitted draft. If approval is missing, sources conflict, or a change has
   invalidated approval for this scope, report the blocker instead of treating
   it as ready.
2. Inspect the current repository boundaries and any existing plan/work-item
   references. Do not assume the demo is production code or that proposed
   packages already exist.
3. Propose the simplest approach satisfying the selected requirements. Identify
   material new decisions and affected slices for human review; do not settle
   them inside task descriptions.
4. Draft independently reviewable slices with descriptive titles and explicit
   dependencies. Map every selected requirement to one or more slices by heading
   and link, without expanding the approved scope or omitting applicable
   acceptance scenarios.
   Order dependent work and identify which slices are ready to start.
5. When a durable plan is useful, create or update
   `docs/internal/plans/<capability>.md` using the shared template. Use a title
   and filename summarizing the work, without tracking numbers or IDs. Otherwise
   keep the short approach with the Issue drafts in the conversation.
6. Return Issue drafts in the conversation with:
   - Outcome-oriented title.
   - Labels: `spec-work` (specification-driven implementation work).
   - Spec link, approval reference/revision, and links to relevant requirements.
   - Deliverable, boundaries/non-goals, and dependencies.
   - Completion evidence tied to the spec's acceptance scenarios.
   Update existing work slices and Issue links rather than creating a duplicate
   backlog. Reference unpublished dependencies by their titles and published
   dependencies by Issue links. Do not invent slice IDs or Issue numbers.
7. Check coverage and dependency ordering. Report unresolved decisions, the
   proposed first ready slice, and what needs approval before publication or
   execution. Proposed checks are not evidence that checks have passed.

## Boundaries

- GitHub Issues own execution status; do not create a parallel `tasks.md`.
- Carry the `spec-work` label into any separately authorized publication.
  Verify that the repository label exists and is applied; report a missing label
  or labeling failure instead of silently publishing unlabeled work. Do not
  classify these implementation slices as bug reports or feature requests.
- Do not change approved requirements or accept architectural decisions.
- Do not publish Issues or PRs, implement product code, or perform cloud
  operations as part of this skill. Those require a separate user instruction.
