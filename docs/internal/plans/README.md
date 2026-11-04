# Implementation plans

A plan describes how to deliver an approved [spec](../../specs/README.md):
approach, affected components, sequencing, dependencies, and completion evidence.
It does not replace the spec or make architectural decisions.

Use `spec-to-work` to draft a plan when sequencing, rollout, or cross-component
work benefits from a durable document. For a small change, the work item itself
can contain the plan. Human review of a plan does not authorize cloud operations
or implementation outside the agreed scope.

## Conventions

- Use a descriptive title summarizing the work, such as "Deliver service notices",
  and a matching descriptive filename such as `service-notices.md`. Do not assign
  plan numbers, IDs, or numbered filename prefixes.
- Reference the approved spec revision, or the explicit human approval of the
  current draft when it is not yet committed.
- Keep slices independently reviewable, with descriptive titles, links to the
  relevant spec headings, explicit dependencies, scope/non-goals, and observable
  completion evidence.
- Put draft Issues in the conversation for review, not a second `tasks.md`.
  Publish only when authorized; use GitHub Issues for assignments and live status.
- Update existing work slices and Issue links when revising a plan; do not
  duplicate the backlog or introduce separate slice IDs. Update affected links
  when renaming a file or heading. A plan becomes historical after delivery.
- A different implementation approach can still satisfy the same spec. If a
  change affects promised behavior or a durable architectural choice, return it
  to spec/ADR review instead of hiding it in the plan.

For example: "Use spec-to-work on the approved service-notices spec. Draft
reviewable work slices and their dependencies; do not publish or implement them."

## GitHub label

Label Issues derived from approved specs with `spec-work`. This identifies
implementation work, not an incoming bug report or user feature request. Keep
those intake Issues separate and link them when relevant; do not automatically
add bug or feature-request labels to implementation slices.

Include `spec-work` in every Issue draft. Before authorized publication, verify
the repository label exists and apply it. Report missing-label or permission
errors rather than silently dropping the label.

A maintainer can create the label once if it does not already exist:

```shell
gh label create spec-work --repo microsoft/Tuxlet --color 5319E7 --description "Implementation work derived from approved specifications."
```

## Template

Copy this into `<capability>.md` when a separate plan is useful.

```markdown
# <Work to deliver>

Spec: <link to ../../specs/<capability>.md>.
Approval: <reviewed commit or reference to human approval of the current draft>.

## Approach and scope

<Proposed approach, affected components, and non-goals.>

## Work slices

### <Descriptive outcome>

- Requirements: <links to relevant spec headings>.
- Labels: `spec-work`.
- Deliverable and boundaries: <included work and exclusions>.
- Dependencies: <work-slice titles/heading links or existing Issue links, or none>.
- Completion evidence: <observable checks, tests, or review evidence>.
- Issue: Not published. <Replace with the Issue link after publication.>

## Rollout and rollback

<If applicable; otherwise N/A.>

## Open questions

<Blocking questions and affected slices, or none.>
```
