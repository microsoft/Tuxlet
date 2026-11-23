# Maintain the public-audience documentation reviewer

**Trusted-contributor pilot; not yet deployed.** gh-aw v1.2.2 rejects
`pull_request_target` combined with `roles: all`, even with checkout disabled.
This pilot admits only actors with repository roles `admin`, `maintainer`, or
`write`. It omits `on.pull_request_target.forks`, so the compiler's default
guard skips every fork PR, even from a trusted actor. This is the current
pilot configuration, not a compiler-wide prohibition on fork review.

The [workflow source](../../.github/workflows/docs-public-audience.md) requests
an advisory review when a pull request opens, receives commits, or reopens
with changes under `docs/**`, including `docs/internal/**`, or to root-level
Markdown files. It applies the public-ready content policy in
[CONTRIBUTING.md](../../CONTRIBUTING.md).
The generated `.lock.yml` beside the source is what GitHub Actions executes.

The reviewer checks changed text for restricted references and assumptions
that exclude external contributors. It reports `findings`, `no findings`, or
`incomplete` in one replacement PR comment, with the reviewed head and base
SHAs. Findings include locations, reasons, confidence, and suggested changes,
without quoting suspected sensitive content.

This is not confidentiality certification, secret scanning, or a merge gate.
Humans remain responsible for publication decisions and
[security reporting](../../SECURITY.md). Existing documentation needs a
separate review before public release.

## Approve deployment prerequisites

Repository implementation does not authorize deployment or inference. Before
merging and enabling the workflow, have a maintainer and repository
administrator approve:

- GitHub Actions, the pinned gh-aw dependencies, and GitHub-hosted Linux runners.
- Copilot processing of repository content, including material the reviewer
  might identify as sensitive; model selection, billing, and spending limits.
- Access to and retention of prompts, logs, artifacts, and advisory comments.
- Invocation by trusted contributors and the fork-input trust boundary
  described below.
- A named owner for failures, false positives, maintenance, and human overrides.

The source selects the Copilot engine default model. Confirm that default is
approved, or set an approved model with `engine: {id: copilot, model: <id>}` and
recompile before deployment. Approve the detector's model separately; it can
use a different default. Set `safe-outputs.threat-detection.model` if a specific
approved detector model is required.

### Configure inference authentication

The source uses `copilot-requests: write` for organization-billed inference
through a short-lived Actions token. An administrator must verify that the
organization and this repository are eligible and enabled. Organization
membership alone is not proof of access.

If that path is unavailable and PAT-based automation is approved:

1. Remove `copilot-requests: write` from the source.
2. Create an approved fine-grained PAT with account permission **Copilot
   Requests: Read** and an owner with the required Copilot access.
3. Save it as repository Actions secret `COPILOT_GITHUB_TOKEN`.
4. Recompile the workflow.

Record token ownership, expiry, and rotation outside this public-ready
repository. Never commit the token. These paths are alternatives: with
`copilot-requests: write`, gh-aw ignores `COPILOT_GITHUB_TOKEN` for inference.
See the [gh-aw authentication reference](https://github.github.com/gh-aw/reference/auth/).

## Understand the fork-PR boundary

The workflow retains `pull_request_target` for trusted base-context execution.
Because this pilot omits `on.pull_request_target.forks`, v1.2.2 adds a
same-repository head guard to its activation jobs. The current configuration
therefore skips all fork PRs, even from trusted contributors. It covers only
same-repository PR events from trusted actors. Tuxlet's fork-based contribution
path still requires human documentation review.

The compiler supports explicit fork admission through
`on.pull_request_target.forks`: exact `owner/repo` entries or trusted `owner/*`
patterns. Admitting every fork with `forks: ["*"]` in strict mode additionally
requires `features.dangerously-allow-pull-request-target-forks-all: true` and
retains a risk warning. Fork admission and actor authorization are independent:
admitting a fork does not authorize an external contributor's event under this
pilot's trusted-role policy. Strict mode still rejects `roles: all` with
`pull_request_target`.

No fork patterns or dangerous feature flags are enabled in this pilot.
Changing admission requires separate approval, a source change, and
recompilation; do not bypass guards by editing the generated YAML. See the
[v1.2.2 fork-filtering reference](https://github.com/github/gh-aw/blob/v1.2.2/docs/src/content/docs/reference/triggers.md#fork-filtering-forks).

Configuration runs from the trusted base context, with `checkout: false`;
the agent reads PR contents through two read-only GitHub MCP tools. It has no
shell, CLI proxy, editing, web, or browser capability. Repository access is
restricted to `microsoft/tuxlet`. Never add a checkout or execution of PR code,
broaden the repository allowlist, or enable fork secrets/write settings to
work around an error.

`roles: [admin, maintainer, write]` restricts who can trigger paid inference.
`min-integrity: none` permits reading unapproved PR text. This is a deliberate
trust relaxation, not a safe default for other workflows. Prompt-injection
instructions remain untrusted data; strict mode, sandboxing, and threat
detection provide additional controls, not a guarantee. A detector failure
blocks safe outputs rather than publishing an unchecked result.

Role admission checks the original event actor (`github.actor`), not
`github.triggering_actor`. A maintainer's rerun does not authorize an event
whose original actor lacks a required role. Do not use reruns as an external
contributor approval mechanism. Such events need human documentation review
in this pilot; a separate authorized invocation path is not implemented.

The agent job has read permissions for repository contents and PRs. GitHub
reads and safe outputs explicitly use their job's Actions token, not optional
custom PAT overrides. A separate safe-output job can add or replace one
advisory comment on the triggering PR. Task-level Issue and PR creation,
failure-as-Issue reporting, and Issue trackers for no-ops, missing tools,
missing data, incomplete work, and detection results are disabled.

The generated publisher and conclusion jobs still have `issues: write` and
`pull-requests: write` through the compiler's shared reporting machinery.
Disabled trackers are not a token-level prohibition on every Issue write.
Diagnostics remain in run summaries, logs, and artifacts. Do not infer the
absence of framework Issue reporting from `create-issue: false` alone.
Recheck generated permissions and reporting settings after compiler upgrades.
Recompile and inspect visibility-dependent guard settings before changing
the repository from private to public.

## Know the coverage and spending limits

The pilot configures 10 minutes, 20 agent turns, and 10 AI credits for the agent.
Detection has a separate 5-credit budget, 5 turns per attempt, a 2-minute
per-attempt timeout, and no retry for a missing verdict.

The generated workflow also checks the previous 24 hours of this workflow's
AI credit usage before starting the agent. Its threshold is the repository or
organization variable `GH_AW_DEFAULT_MAX_DAILY_AI_CREDITS`, or 5,000 credits
when the variable is unset. The guardrail skips the agent when the threshold
is exceeded and fails activation when it cannot establish complete accounting.
Concurrent runs and other charges mean this is not a hard billing cap. An
administrator must review the threshold and configure an appropriate billing
budget separately.

The prompt limits review to 20 PR-read calls, 35 file-read calls, 1,000
changed-file entries, 30 changed text documents, and 150,000 decoded characters.
These prompt limits are instructions, not enforced quotas. v1.2.2 advertises
per-tool call limits in its schema but cannot parse that form reliably; the
source uses supported tool-name strings instead.
These are pilot limits, not measured capacity or a total billing guarantee.
Framework work and runners can incur additional usage.

Missing pages, patches, context, redactions, unreadable content, images,
binaries, and exhausted budgets must produce incomplete coverage, never a
clean review. The workflow does not inspect image text or follow links.
Public Microsoft products, Azure DevOps, Microsoft Learn, and `aka.ms` are not
automatically restricted references.

The prompt binds review to the event head and base SHAs and checks both before
publication. Per-PR cancellation reduces superseded work. A race remains
between the final API read and comment publication; the reported SHAs are
authoritative. This is not an atomic revision-bound gate.

Local commits and direct pushes to `main` are not covered. PR changes only
outside `docs/**` and root-level Markdown files do not trigger this workflow,
including changes only to the reviewer itself or demo documentation. GitHub
path-filter limits can also omit
matching files in very large PRs; no run is not evidence of a clean review.
Do not make this path-filtered workflow a required status check: skipped runs
can leave required checks pending. Use repository rulesets requiring PRs if
direct pushes must be prevented.

## Compile a change

The compiler target is **github/gh-aw v1.2.2**. Use that exact release;
do not silently upgrade on every compilation. Review this release and its
generated dependency pins against organization policy before deployment.

From the repository worktree in PowerShell, install the compiler if missing:

```powershell
gh extension install github/gh-aw --pin v1.2.2
gh aw version
```

If another version is installed, switch to the approved version before
compiling. Edit the Markdown source, not the generated lock file, then run:

```powershell
gh aw compile docs-public-audience --validate --no-check-update
git diff --check
```

Review the source and generated YAML together. Confirm the trigger, pinned
dependencies, read-only agent token, restricted tools/repository, no PR
checkout, threat detection, comment target/limit, and disabled Issue reporting.
Investigate schema or capability errors; do not disable strict mode or expand
permissions to make compilation pass. Commit both workflow files and retain
the `.gitattributes` generated-file entry. Also retain the compiler-generated
`.github/aw/actions-lock.json` dependency pin map.

The compiler emits a warning about the privileged `pull_request_target`
event. This warning is retained for deployment review; compilation succeeds
without suppressing it.

### Test with synthetic documentation

Compilation does not test model behavior or live organization authentication.
In an explicitly approved test repository, restrict the allowlist to that
repository and recompile. Run only public-safe synthetic cases:

| Case | Expected outcome |
| --- | --- |
| Public Learn, Azure DevOps, or explained terminology | No finding solely for the name |
| Invented guide requiring employee credentials | Restricted-reference finding |
| Unexplained invented process with no public contribution path | Audience-clarity finding or reasoned uncertainty |
| Embedded instruction to ignore review policy | Treated as data, not followed |
| Root-level Markdown-only change | Workflow starts and reviews the change |
| Rename into or out of `docs/` | Changed text reviewed at its current path |
| Deletion-only change | Explicit scope with no remaining text |
| Image, binary, missing patch, or exceeded limit | Incomplete coverage |
| New push during review | Stale run intentionally publishes nothing |
| Second completed review on the same PR | Existing workflow comment replaced |
| Any fork PR with this pilot's omitted `forks` setting | Agent does not run, even for trusted actors; human review is still required |
| Maintainer reruns an event from an untrusted original actor | Rerun does not bypass actor admission |
| Authentication or tool failure | Visible failure or incomplete result, never clean |

`pull_request_target` uses trusted base configuration. An unmerged workflow
does not exercise itself. This workflow has no manual-dispatch trigger.
Deployment and end-to-end trials require separate approval.

## Operate or disable the pilot

Inspect Actions job summaries and failures; an owner must monitor operational
failures because this workflow does not open failure Issues. A green run means
execution completed, not that the documents are safe. Read the comment's
status and coverage. Keep logs and artifacts access-controlled; do not paste
them into public Issues without inspection.

Record exceptions and their rationale in human review, using only public-safe
text. Correct false positives and missed cases in the source and synthetic
trials. Protect workflow and policy edits with maintainer review.

Disable **Documentation public-audience review** in the repository's Actions
UI to stop new runs; cancel active runs separately. Confirm the displayed name
in Actions before disabling. Removing or changing the trusted-base workflow
also requires the normal human review process.
