---
name: design-to-spec
description: >-
  Draft or reconcile a Tuxlet behavioral spec from human-written designs and
  ADRs. Use when translating a design into testable requirements, clarifying
  implementation scope, or updating a spec after its sources change.
---

# Design to spec

Produce a reviewable specification, not implementation code or an accepted
architectural decision.

## Inputs

- Source design/ADR paths and the capability to specify.
- An existing spec, if this revises previously specified behavior.

Infer the capability only when the request is unambiguous. Otherwise ask which
behavior is in scope before drafting.

## Procedure

1. Read the [spec workflow and template](../../../docs/specs/README.md), the
   supplied sources, and relevant repository instructions and ADRs. Inspect
   only the demos or implementation needed to understand this capability.
2. Separate existing policy and accepted decisions from proposals, open
   questions, and mock-only behavior. Record source headings and revisions;
   identify uncommitted sources as working-tree drafts. Do not treat every
   sentence in a design as a settled requirement.
3. Create or update `docs/specs/<capability>.md` using the shared template.
   Give it a descriptive title and filename summarizing the behavior. Use
   descriptive requirement headings, not spec numbers or requirement IDs.
   Extract observable requirements, non-goals, applicable contracts, and
   acceptance scenarios. Map each requirement to its source, or label it as a
   proposed clarification. Include relevant failure and boundary cases without
   inventing thresholds, permissions, or compatibility promises.
4. List unresolved questions and the requirements they block. For a durable
   architectural choice, apply the [ADR test](../../../docs/adr/README.md) and
   ask for a human decision; do not pick an alternative or accept an ADR.
5. On revisions, reconcile rather than regenerate: preserve reviewed edits and
   unaffected behavior. If a filename or heading changes, update affected links.
   Explain conflicts and proposed changes. Return behavioral changes to `draft`
   pending renewed human review.
6. Check that each requirement has an origin and acceptance scenario, source
   links resolve, and open questions are not disguised as implementation facts.
   Report the spec path, material changes, and questions needing human review.

## Boundaries

- Default to `draft`. Record approval only when explicitly supplied by a human
  or supported by an identifiable human review; drafting is not approval.
- Do not rewrite accepted ADRs or silently modify the human-written source
  designs. Surface proposed source corrections for separate review.
- Do not implement product code, publish Issues or PRs, or perform cloud
  operations as part of this skill.
