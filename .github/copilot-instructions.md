# Repository guidance

Tuxlet is an open-source service for orchestrating Linux developer environments.
This checkout contains architecture proposals, ADR guidance, and a client design
mock. Base implementation decisions on the files present, not assumptions about
the repository name or proposed features.

## Design and implementation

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
or IDs. Reference requirements and work slices by descriptive headings and links.
Preserve reviewed edits and update affected links when reconciling source changes.

Implementation should follow the approved scope and applicable decisions; stop
for clarification when a conflict affects the assigned work. Routine fixes do
not require a new ADR or spec. Keep dependencies and committed information
public-ready as required by `CONTRIBUTING.md`.

## Security reporting

Follow `SECURITY.md`: do not report vulnerabilities through public GitHub
issues. Use Microsoft's reporting guidance at https://aka.ms/SECURITY.md.
Preserve the marked Microsoft security-policy block when editing that file.
