# Repository guidance

Tuxlet is an open-source service for orchestrating Linux developer environments.
This checkout contains architecture proposals, ADR guidance, and a client design
mock. Base implementation decisions on the files present, not assumptions about
the repository name or proposed features.

## Design and implementation

- For Rust changes, follow the conventions in [`src/crates/tux/README.md`](../src/crates/tux/README.md).
- `docs/adr` holds human-owned architectural decisions and their rationale.
- `docs/internal` holds human-oriented designs, exploration, and informal notes.
- `docs/specs` holds AI-maintained, human-reviewed behavioral contracts.
- `docs/internal/plans` holds optional AI-maintained implementation plans.
- `demos` holds independent experiments. Mock behavior is supporting evidence,
  not an accepted decision or proof of production behavior.

Follow the [spec workflow](../docs/specs/README.md). Use `design-to-spec` to draft
or reconcile a spec and `spec-to-work` to draft an implementation plan and work
items. Drafting does not authorize implementation, publishing Issues or PRs, or
cloud operations.

Use the `spec-work` GitHub label for Issues implementing approved specs, distinct
from incoming bug reports or feature requests. Include it in drafts and verify
it is applied when publication is authorized; do not silently omit it.

Distinguish accepted decisions and repository policy from proposals and open
questions. Do not silently choose between conflicting sources, invent human
approval, or rewrite an accepted ADR. Return material decisions to the human.
Use descriptive titles and filenames for specs and plans, not tracking numbers
or IDs, except in the Spec Kit pilot below. Reference requirements and work slices by descriptive headings and links.
Preserve reviewed edits and update affected links when reconciling source changes.

Implementation should follow the approved scope and applicable decisions; stop
for clarification when a conflict affects the assigned work. Routine fixes do
not require a new ADR or spec. Keep dependencies and committed information
public-ready as required by `CONTRIBUTING.md`.

### Spec Kit pilot (Milestone 1 In-sub Service only)

The Milestone 1 In-sub Service (maintenance operator) is a scoped trial of GitHub
Spec Kit, governed by the [Spec Kit constitution](../.specify/memory/constitution.md).
For that capability only:

- `specs/NNN-<name>/` (spec, plan, tasks and related artifacts) is authoritative;
  sequential numbering is permitted there.
- Do not draft a parallel `docs/specs` spec, run `design-to-spec` or `spec-to-work`
  on it, or rename, renumber or move pilot artifacts.
- Do not use `/speckit-*` commands for any other capability.
- Change `.specify/` and pilot artifacts only through the pilot's human review gates.
- `tasks.md` owns task breakdown and status. Track each user story or phase with
  one `spec-work` GitHub Issue that links to its `tasks.md` section; do not mirror
  individual tasks into Issues.

The pilot ends at the Milestone 1 exit decision.

## Security reporting

Follow `SECURITY.md`: do not report vulnerabilities through public GitHub
issues. Use Microsoft's reporting guidance at https://aka.ms/SECURITY.md.
Preserve the marked Microsoft security-policy block when editing that file.
