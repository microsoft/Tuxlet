# Technical Documentation Clarity Reference

Use this reference during a technical-documentation review after preserving the
document's technical contract, commands, links, anchors, and front matter.

## Make the environment clear

When a procedure crosses platforms or workspaces:

- Identify where a step occurs when readers could otherwise choose the wrong
  interface, such as GitHub UI, ADO Boards, or a local terminal.
- State necessary environment or working-directory assumptions.
- Prefer paths relative to the repository root (`./config/pipeline.yml`) when
  the procedure applies across machines.

## Clear responsibility

**Passive:** "The file is created by the build process."  
**Active:** "The build process creates the file."

Use active voice when it clarifies who performs an action. Keep passive voice
when the actor is unknown or does not matter.

## Direct and Concise Writing

**Before:** "In order to be able to debug, you will need to have access to logs."  
**After:** "Debugging requires access to the logs."

Remove filler only when doing so preserves prerequisites, obligations, and
uncertainty. For example, shorten "in order to" to "to"; do not remove a
requirement merely because it uses "need" or "necessary."

## Clear Procedural Steps

Use numbered lists with action verbs:

1. Navigate to the folder.
2. Run the command.
3. Review the logs.

## Strong Verbs

- "Make changes to" -> "Change"
- "Perform an update" -> "Update"
- "Make use of" -> "Use"
- "Execute the script execution" -> "Run the script"

## Eliminate Redundancy

- "At this point in time" -> "Now"
- "End result" -> "Result"
- "Future plans" -> "Plans"

## Put the action first when useful

**Before:** "After reviewing logs, checking config, and ensuring dependencies, you can start the build."  
**After:** "You can start the build after reviewing logs, checking configuration, and ensuring dependencies."

## Clear Headings

- Use sentence case
- Start with action verbs for procedural steps when they name the task clearly
- Be specific

## Review workflow

Read enough of the document to understand the procedure and its technical
contract. Fix the highest-impact clarity issues, then verify that commands,
links, prerequisites, and the order of steps still work.

## Examples

**Before:** "Component Releases makes use of a new build process."  
**After:** "Component Releases uses a new build process."

If the source says only "creation is limited to admins," clarify what can be
created and which role is required before rewriting it. Do not infer a pipeline
permission or administrative requirement from ambiguous prose.

**Before:** "Files are copied by the build process."  
**After:** "The build process copies files."
