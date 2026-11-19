# Behavioral specifications

A spec defines what must be true; an [ADR](../adr/README.md) records a durable
choice and its rationale; a [plan](../internal/plans/README.md) describes how to
deliver the work.

Humans own intent and decisions in ADRs and design documents. AI maintains the
translation into specs and plans, but does not approve it. Keep specs readable,
versioned, and reviewable. One spec can depend on several ADRs, and an ADR can
constrain several specs. A feature does not automatically need a new ADR.

**Exception:** the Milestone 1 In-sub Service is a scoped Spec Kit pilot. Its
spec, plan, and tasks live in numbered `specs/NNN-<name>/` folders under the
[Spec Kit constitution](../../.specify/memory/constitution.md), not here. Do not
draft a parallel spec in this folder for it. See the
[repository guidance](../../.github/copilot-instructions.md#spec-kit-pilot-milestone-1-in-sub-service-only).

## Workflow

1. Write or reuse a human-oriented design or ADR. Identify the capability to
   specify; there is no need to reformat the source document.
2. Ask `design-to-spec` to draft `docs/specs/<capability>.md` using the template
   below. The skill extracts requirements, cites sources, and lists questions
   instead of inventing decisions. Mock behavior is evidence, not authority.
3. Review the draft, answer questions, and resolve decisions blocking the scope
   being approved. Record human approval in the Review section and set the status
   to `approved`. An agent may record explicit human approval, not manufacture it.
4. Ask `spec-to-work` to draft implementation slices from that approved revision.
   Include the `spec-work` GitHub label on these Issue drafts and their published
   Issues. Review the approach, scope, and dependencies before authorizing
   publication or starting selected work.
5. Implement against the approved spec and assigned requirements. PRs link to
   the relevant requirement headings and report supporting evidence and remaining
   gaps. GitHub Issues track execution; a closed Issue does not prove every
   requirement is met.

For example: "Use design-to-spec on the service-notices sections of the client
proposal. Draft the spec and list open questions; do not implement anything."

For small, already understood changes, the Issue may carry the behavioral scope
and plan; do not create documents solely to satisfy this workflow.

## Maintenance

- Use a descriptive title and filename summarizing the behavior, such as
  "Service notice behavior" in `service-notices.md`. Do not assign spec numbers,
  IDs, or numbered filename prefixes.
- Name requirements with descriptive headings, such as "Preserve cached notices
  when refresh fails", and link to those headings instead of maintaining
  requirement IDs. Update affected links when renaming a file or heading.
- Cite source sections and the Git revisions reviewed. Label uncommitted source
  edits as working-tree drafts rather than claiming they match a committed revision.
- Distinguish accepted decisions, existing policy, proposals, and open questions.
  An outdated ADR status does not invalidate repository policy already in force.
- When a source changes, propose a reconciliation diff. Preserve reviewed edits
  and surface conflicts. Behavioral changes return the spec to `draft` until
  reviewed again; do not silently overwrite an approved contract.
- Use `superseded` when another spec replaces this one and link its replacement.
  Review approval is not delivery status; keep task progress in Issues.

## Template

Copy this into `<capability>.md`. Keep each section concise; use "None" or "N/A"
where appropriate. Status is `draft`, `approved`, or `superseded`.

```markdown
---
status: draft
owner: <person or team>
---

# <Behavior this spec defines>

## Sources and decisions

- <Source document and heading link>, revision: <commit or working-tree draft>.
  Authority: <accepted decision, existing policy, or proposal>.
- <Relevant ADR links and status, or none>.

## Outcome and scope

<User outcome, included behavior, and explicit non-goals.>

## Requirements

### <Descriptive behavior heading>

<Observable requirement.>

Origin: <source section link, or proposed clarification requiring review>.

## Contracts and constraints

<Applicable interfaces, output/error behavior, resource scope, permissions,
compatibility, retries/idempotency, and other constraints. Use N/A where absent.>

## Acceptance scenarios

- <Link to the relevant requirement heading>: Given <context>, when <action>,
  then <observable result>.
  Evidence: <proposed automated check or review; do not claim it has run>.

## Open questions

- <Question and who must decide>; blocks: <requirement heading links or none>.

## Review

- Approved by: Pending.
- Approval reference: Pending. <Link or identify the explicit human review;
  include the reviewed revision when available.>
```
