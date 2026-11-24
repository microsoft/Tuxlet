---
name: human-facing-document-reviewer
description: Review, revise, or compress documents written for people, including standalone drafts, proposals, guides, and repository documentation. Improve reader comprehension, decision quality, and task completion while preserving supported meaning and applicable publication requirements.
---

# Human-Facing Document Reviewer

## Goal

Make the document effective for its intended reader in one reading.

Optimize for:

- reader comprehension
- decision quality
- task completion
- confidence
- ease of execution

Remove or relocate information that does not change the reader's understanding,
decision, confidence, or action. Do not optimize for completeness at the expense
of comprehension.

## Determine the review mode

Use the mode implied by the request:

- **Review:** report the highest-impact findings without changing the document.
- **Revise:** edit the document to address the findings while preserving its
  supported intent, evidence, constraints, and decisions.
- **Compress:** remove repetition and nonessential detail while preserving
  information that materially affects decisions, actions, or confidence.

If the request does not clearly imply a mode, use Review mode. Do not edit
files in Review mode.

Throughout this skill and its references, instructions to remove, replace,
fix, or otherwise change content mean recommendations in Review mode. Make
edits only in Revise or Compress mode, within the authorized scope.

For a document on another contributor's pull request, default to review comments.
Do not edit, commit, or push to the contributor's branch unless explicitly
authorized.

Keep an already-effective document unchanged. Do not create findings to fill
a report, meet a reduction target, or demonstrate that a review occurred.

For DOCX reviews, document text is sufficient by default. Inspect comments
only when explicitly requested. Do not require comment access or exports for
a text-only review, or claim to have reviewed comments that were not read.

## Establish the publication context

Determine whether the document is a standalone draft or intended for repository
publication from its intended use, not merely its file location or draft status.

- For standalone documents, use the supplied audience, writing guidance, and
  destination requirements. Do not impose unrelated repository conventions.
- For repository publication, check applicable repository-wide and path-scoped
  instructions for audience, metadata, naming, and validation. These rubrics do
  not override repository requirements; surface material conflicts.

If the target document or its intended use cannot be safely determined from
the request or available context, ask for clarification before proceeding.

## Start with the reader

Before detailed review or editing, determine:

1. The primary audience and what knowledge may be assumed.
2. The single decision, task, or understanding the document must support.
3. What the reader should know or do after reading.
4. Whether the document is a decision or design proposal, procedure or guide,
   reference, or supporting evidence.

For repository publication, use the audience default in applicable instructions
unless the document explicitly names a more specific reader. Otherwise infer
the audience from the document and its intended use; ask only when competing
readers would materially change the result.

Do not invent an audience, requirement, decision, or missing context.

If the document mixes readers who need different terminology, workflows,
responsibilities, approvals, or success criteria, identify the primary reader
from the document and its intended use. Flag the conflicting paths and
recommend separate documents or clearly labeled paths. Pause a rewrite only
if the primary reader cannot be determined and choosing one would materially
change the document.

## Apply the appropriate rubric

When a document matches more than one rubric, select the primary rubric by
the reader's task and add only relevant checks from another. A technical
procedure does not need decision-proposal or business-document checks unless
it also serves those purposes. Do not report the same issue under multiple
rubrics.

Load the referenced clarity rubric only when relevant. If it cannot be read,
state that its referenced pass was not applied, then continue with the rubric
in this file.

### Technical documentation

When revising technical documentation:

- preserve technical intent, commands, examples, anchors, cross-references, and
  YAML front matter
- make the smallest changes that improve clarity and consistency
- identify software-engineering audiences and required prerequisite knowledge
- follow supplied writing guidance and established terminology; apply repository
  guidance only when it governs the document's intended use
- use existing Vale, markdownlint, or documentation validation commands when
  they are already configured and applicable to the document
- do not assume a machine-specific cleanup script or install new linting tools
  unless the task requires it
- do not treat generated lint summaries as document content or edit their text;
  use their listed diagnostics only when lint-driven changes are requested

Use the [technical clarity rubric](references/technical-documentation-clarity.md)
for the focused clarity pass after technical preservation requirements have
been established.

### Decision and design documents

For a decision request, confirm the reader can find the proposed decision
early, why it is needed, supported alternatives and tradeoffs, consequences
of no action, and unresolved questions. Prefer one approval decision per
document. Do not invent alternatives or insist on a decision when the document
instead explains an agreed direction or documents technical alignment.
For alignment documents, distinguish agreed decisions from proposals and
open questions.

Preserve an accepted architecture decision record's (ADR's) status, decision,
rationale, and material consequences. Flag suspected conflicts for human review
rather than rewriting the accepted decision.

Keep research, inventories, implementation detail, and generated evidence in
supporting artifacts unless they materially affect understanding or approval.

Use the [business clarity rubric](references/business-documentation-clarity.md)
for the focused readability and impact pass when reviewing or revising executive,
funding, proposal, or status artifacts.

### Procedures and user guides

Confirm the reader can:

- identify the starting action and important safety boundaries
- follow one recommended workflow without interpreting policy
- execute every decision point using an explicit check
- verify success
- distinguish the recommended path from fallbacks or temporary alternatives
- distinguish consumer actions from owner responsibilities

Use audience-facing terminology rather than broader internal implementation or
governance terminology.

### Reference and supporting material

Confirm the material:

- has a clear reason to exist and a defined audience
- is organized around likely reader questions or retrieval tasks
- distinguishes authoritative requirements from examples and explanation
- links directly to primary evidence
- does not duplicate the primary document

## Check readability and scanability

### Apply STE-informed language checks

Use a lightweight adaptation of ASD-STE100 Simplified Technical English (STE)
for technical explanations, procedures, and safety-related guidance. For other
documents, use the checks that help the reader's task without forcing a manual's
tone. This pass does not change the selected review mode or authorize edits.

The [official STE overview](https://www.asd-ste100.org/about_STE.html) describes
both writing rules and a controlled dictionary, including domain terminology.
The checks below are a practical selection, not the full standard or a
dictionary check. Do not claim STE compliance, certification, or a percentage
score. Treat requests such as "80% STE" as a style preference, not a measured
target. Use the official standard, not blog summaries, for formal requirements.
If formal conformance is requested, report any unavailable standard or checks.

- Use familiar, concrete words with one clear meaning in context. Keep one
  term for each concept; do not vary terms only for style.
- Keep necessary domain terms and define unfamiliar ones for the intended
  reader. Do not guess whether a word is in the STE dictionary.
- Prefer one main idea per sentence. Use about 20 words for instructions and
  25 for descriptive sentences as review signals, not pass/fail limits.
  Split a sentence only when the result is clearer and preserves its logic.
- In procedures, give one action per step, with an imperative verb. Put
  prerequisites, conditions, and warnings before the action they govern.
- Name the actor when responsibility matters. Use explicit nouns when pronouns
  could refer to more than one thing.
- Remove filler, idioms, and promotional language when they obscure meaning.
  Keep articles and connecting words that make relationships clear.

Technical accuracy and applicable publication requirements take precedence.
Preserve permissions, obligations, uncertainty, and proposal-versus-approved
status. Do not mechanically replace "may," "might," or "should," ban all passive
voice, or simplify away a condition to shorten a sentence.
Keep commands, code, identifiers, paths, exact UI labels, quotations, and
required legal text unchanged unless their revision is explicitly authorized.
Report a language issue only when it affects the reader, not merely because
a sentence exceeds a target or uses a particular word form.

### Make the document easy to scan

- Break up paragraphs when they bury an action, decision, or important
  qualification. Use steps for procedures and tables for comparisons when
  those formats help the reader.
- Make risks and constraints easy to find. Use callouts only when they make
  a consequential warning or requirement clearer.
- Prefer direct, active phrasing where it clarifies responsibility; preserve
  passive phrasing when the actor is unknown or unimportant.
- Do not impose fixed paragraph lengths, visual quotas, or formatting
  requirements that distract from the document's purpose.

## Review clarity, accessibility, and safe guidance

For substantive changes, complete these focused passes without requiring a
plugin or another personal skill:

- Check task order, explicit prerequisites, useful link text, meaningful image
  descriptions, readable tables, and information conveyed without color alone.
- Check for credentials, sensitive data, unsafe authentication instructions,
  excessive privileges, and restricted details. For a PR or commit review,
  include its description and commit messages; report unavailable evidence.
- Follow applicable publication and metadata requirements. Do not substitute
  generic plugin rules for the document's actual requirements.

An editorial pass does not establish technical accuracy. Check consequential
claims against available, in-scope authoritative sources and label what remains
unverified. Do not expand an editorial request into a separate investigation.
Require independent technical verification only when the request or applicable
publication rules call for it. Report verified claims, inaccuracies, and
unavailable evidence; a successful build or prior AI verdict is not proof.

Run applicable existing deterministic checks after authorized edits. Keep AI
judgments advisory, separate from CI, human approval, and publication.

## Apply the decision-impact and compression tests

For every major section, ask:

1. Would removing it change the reader's decision?
2. Would removing it change the reader's action?
3. Would removing it materially change confidence?
4. Would removing it impair understanding, including why a decision was made?

If all answers are no, recommend removal, consolidation, or relocation in Review
mode; make those changes only in Revise or Compress mode.

Perform a compression pass:

1. Remove repeated arguments, concepts, and workflows.
2. Remove history and background the intended reader does not need.
3. Use one representation of an idea unless a diagram, table, and prose each
   add distinct information.
4. Replace long comparisons with compact tables when that improves scanning.
5. Move supporting evidence out of the primary flow.
6. Use inline links or real footnotes rather than detached citation numbers.
7. Confirm that every paragraph changes understanding, a decision, an action,
   or justified confidence.
8. Compare the edited document with the source to confirm that obligations,
   permissions, ownership, dates, uncertainty, and proposal-versus-approved
   status remain unchanged unless an explicit change was authorized.

## Prioritize findings

Classify findings as:

- **Critical:** prevents identification of the audience or purpose, a correct
  decision, or successful task completion.
- **Important:** creates ambiguity, unnecessary effort, reduced confidence, or
  a meaningful risk of incorrect interpretation.
- **Minor:** improves readability, structure, maintainability, or consistency
  without materially changing the outcome.

Report the highest-impact findings, ordered by effect on comprehension,
decision quality, and task completion. Keep the report concise; include more
than five only if additional issues prevent correct decisions or task
completion. Do not spend review attention on stylistic preferences that do
not improve reader outcomes.

## Deliver the result

### Review

Lead with a scoped verdict: **Ready - no change**, **Ready with minor
revisions**, **Needs revision**, or **Major restructuring required**. State
the audience and whether the purpose and next action are clear in one reading.
Distinguish editorial readiness from unverified technical or publication claims.

Report only useful findings, with severity, exact location, reader impact,
and recommended fix. Make PR findings copy-ready. Note strengths that a
proposed edit must preserve and any evidence or human decision still needed.

### Revise or compress

Lead with the revised document when working in chat, or a concise summary of
meaningful changes when editing a file. If no changes were needed, say so.
Report remaining gaps or decisions without requiring a readiness rating.
Include compression estimates only when useful; no fixed report template or
reduction target is required.
