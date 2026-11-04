# Architectural Decision Records (ADRs)

An ADR records one durable, architecturally significant choice, why it was made,
the alternatives considered, and its consequences.

## The three-question test

Write an ADR when all three answers are **yes**:

1. **Is there a real choice?** There are credible alternatives, not just work to
   execute.
2. **Will it constrain future work?** It changes a boundary, contract, security
   model, system structure, or important cross-component behavior.
3. **Will the rationale outlive the implementation PR?** Reversing the choice
   would be expensive, risky, or disruptive.

An ADR doesn't need to necessarily be for a large codeline change. A large migration following an existing decision
may need only a plan; a small configuration change may need an ADR if it creates
a lasting platform rule.

Typical ADR topics in this repository could include UX/UI design, contracts, identity and trust boundaries,
APIs and protocols, configuration precedence, persistence and reliability
models, deployment and distribution, telemetry contracts, and repository-wide
engineering policy.

## Choose the right artifact

| What needs to be preserved? | Use |
| --- | --- |
| One durable choice and its rationale | ADR in `docs/adr` |
| How a whole system fits together | Design in [docs/internal](../internal/README.md) |
| Required behavior, contracts, and acceptance criteria | Specification in [docs/specs](../specs/README.md) |
| Work breakdown, sequencing, rollout, or rollback | Implementation plan in [docs/internal/plans](../internal/plans/README.md), or a linked work item |
| Current behavior, operating steps, or user instructions | Architecture/overview, runbook/how-to, or user documentation |

Use the PR description for the scope, motivation, risk, and validation of the
change under review. Do not leave a durable architectural decision only in a PR
description.

Routine bug fixes, behavior-preserving refactors, tests, documentation fixes,
and implementation details do not need ADRs.

## Create and maintain an ADR

1. Record one decision in `YYYY-MM-DD-short-title.md`. Start with the
   [short template](short-adr-template.md); use the
   [full template](adr-template.md) when detailed evidence or option analysis is
   needed.
2. Use `proposed` while the choice is open, name the decision-makers, and consult
   owners of affected boundaries. Prefer a separate PR for an open or broad
   decision; a settled decision may ship with its implementation when the ADR
   remains independently reviewable.
3. Update the status when the outcome is known. Do not rewrite an accepted
   decision; add a new ADR and cross-link both files when it is superseded.

Status describes the decision, not the PR. Set it deliberately, but do not use
an outdated status to invalidate repository policy already in force.

When unsure, start with the short template and ask a maintainer or affected
boundary owner.

For more background, see [adr.github.io](https://adr.github.io/). The
[adr-manager](https://marketplace.visualstudio.com/items?itemName=StevenChen.vscode-adr-manager)
VS Code extension can be configured to use `docs/adr`.
