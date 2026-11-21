# Tuxlet work tracking

**Status:** Draft for maintainer review

## Purpose

Tuxlet uses Azure DevOps and GitHub for different parts of project tracking:

- Azure DevOps holds planning and reporting information, such as objectives,
  milestones, priorities, and delivery status.
- GitHub holds contributor-facing designs, decisions, tasks, bugs, feature
  requests, implementation discussion, and pull requests.

Each artifact remains authoritative for its purpose. Approved specifications
define required behavior, implementation plans define the delivery approach,
and GitHub Issues track assigned execution details and live status. Azure DevOps
work items link to these repository artifacts instead of copying their content.

This model lets maintainers report progress through an existing planning system
while keeping the information needed to contribute in the repository.

## Principles

1. Put contributor-facing information in GitHub.
2. Put internal prioritization, schedules, and reporting in Azure DevOps.
3. Keep each type of information in its authoritative artifact. Do not copy
   reviewed specifications or plans into GitHub Issues or Azure DevOps.
4. Create Azure DevOps work items when the team schedules the work. Do not
   create a large speculative backlog in both systems.
5. Keep committed documentation and Issues suitable for a future public
   repository.

## System responsibilities

### Azure DevOps

Azure DevOps answers: "When will the team do this work, in what order, and how
far has it progressed?"

Use it for:

- objectives and leadership reporting;
- epics and features for milestones;
- Product Backlog Items (PBIs) for scheduled units of work;
- target dates, priorities, and milestone status.

Create epics and features when the team defines a milestone. Create a PBI when
the team commits to a unit of work. A PBI can link to one or more GitHub Issues.
Do not create Azure DevOps Tasks under the PBI because GitHub Issues cover that
level of detail.

### Repository documents

Repository documents answer: "What are we building, and why?"

Use pull requests to review and update:

- roadmap and milestone definitions;
- human-oriented designs and exploration in [`docs/internal`](./README.md);
- architectural decisions in [`docs/adr`](../adr/README.md);
- behavioral specifications in [`docs/specs`](../specs/README.md);
- optional implementation plans in
  [`docs/internal/plans`](plans/README.md).

Follow the [spec workflow](../specs/README.md) when a design must become an
approved behavioral contract and implementation work.

### GitHub Issues

GitHub Issues answer: "What work must a contributor complete?"

Use them for:

- planned implementation tasks;
- bugs;
- feature requests;
- task-level scope, acceptance criteria, and implementation discussion;
- dependencies and links to relevant designs, ADRs, and specifications.

Use the `spec-work` label for implementation Issues derived from approved
specifications. Keep those Issues distinct from incoming bug reports and feature
requests.

For specification-driven work, the Issue links to the approved specification
and implementation plan without replacing or overriding them. For a small,
well-understood change that does not need separate artifacts, the Issue can
contain its behavioral scope and delivery plan.

During the Milestone 1 Spec Kit pilot, `tasks.md` holds task-level breakdown and
status for the pilot capability, and each user story or phase has one Issue. See
the [pilot scope](../../.github/copilot-instructions.md#spec-kit-pilot-milestone-1-in-sub-service-only).

## Work item hierarchy

```text
Objective or key result       (Azure DevOps)
└─ Epic                       (Azure DevOps)
   └─ Feature                 (Azure DevOps)
      └─ PBI                  (Azure DevOps)
         └─ GitHub Issue(s)   (execution tracking)
```

The Azure DevOps process uses PBIs at approximately the same level as user
stories. GitHub Issues provide the task and bug detail below a PBI.

## Track releases in GitHub

Use GitHub to show contributors and users what a release contains:

- Use a GitHub milestone to group the public Issues and pull requests planned
  for a release and to show their completion progress.
- Use labels on pull requests to categorize user-visible changes, such as
  features, fixes, and breaking changes.
- Publish a GitHub Release for each shipped version. Use GitHub-generated
  release notes to list merged pull requests, contributors, and the full
  changelog.

Azure DevOps remains authoritative for internal schedules, priorities, and
reporting. A GitHub milestone shows public release scope; it must not expose
internal dates or planning information. The team can add a GitHub Project later
if contributors need a public roadmap or richer release views.

## Link Azure DevOps and GitHub

The proposed integration would use the
[Azure Boards app for GitHub](https://learn.microsoft.com/en-us/azure/devops/boards/github/install-github-app?view=azure-devops).
The documentation does not explain whether a private Azure DevOps project can
connect to a public repository. Repository, Azure DevOps, and security owners
must check and approve this configuration before setup. If they approve it,
limit the app to this repository and the Azure DevOps project that owns the
planning backlog.

After approval and setup:

- Put `AB#<PBI-id>` in a GitHub Issue description to link the Issue to its PBI.
- Put `AB#<PBI-id>` in a pull request description to link the pull request.
- Use `Fixes AB#<PBI-id>` only when merging the pull request must resolve the
  PBI.
- Use `Fixes #<issue-number>` to close GitHub Issues through a pull request.

An `AB#` reference in a comment or pull request title does not create the link.
Put it in the Issue description, pull request description, or a commit message.

A GitHub repository can connect to only one Azure DevOps organization and
project through this integration. Contributors who create links need access to
both systems.

Until the integration is verified and approved, record public GitHub URLs only
in private Azure DevOps work items. Do not put `AB#` references in public GitHub
Issues, pull requests, or commits.

Automatic creation of an Azure DevOps item for every GitHub Issue is out of
scope. Most tasks and bugs do not need a separate Azure DevOps item, and
automatic creation would add duplicate backlog entries.

## Workflow

1. Review the roadmap and milestone definitions through a pull request.
2. Create the milestone epics and features in Azure DevOps.
3. Record durable decisions in ADRs. Translate approved designs into specs and
   implementation Issues when the [spec workflow](../specs/README.md) applies.
4. When the team schedules work, create a PBI in Azure DevOps.
5. Before integration approval, add the public GitHub URLs to the private PBI.
   After approval and setup, use `AB#<PBI-id>` as described above.
6. Complete design discussion, implementation, review, and bug tracking in
   GitHub.
7. Close Issues through their pull requests. Close the PBI when its linked
   Issues are complete.
8. Use Azure DevOps rollups for milestone and objective reporting.

## Proposed GitHub Issue templates

Add public-ready Issue templates in a follow-up change after maintainers approve
this tracking model:

| Template | Purpose | Default label |
|---|---|---|
| Bug report | Report incorrect or unexpected behavior | `bug` |
| Feature request | Propose a new capability or improvement | `enhancement` |
| Task | Describe planned contributor work | `task` or `spec-work`, as applicable |

The task template should include:

- a tracking reference that follows the approved integration policy;
- a description and reason for the work;
- in-scope and out-of-scope boundaries;
- acceptance criteria;
- implementation notes and dependencies;
- completion checks for code, tests, documentation, and tracking updates.

Do not put private team names, aliases, or internal links in templates. Before a
template applies a label, verify that the label exists in the repository.

## Decisions and open questions

| Topic | Status |
|---|---|
| Artifact authority | **Proposed decision:** approved specifications define behavior, plans define delivery approach, and GitHub Issues track assigned execution and status. |
| Planning hierarchy | **Proposed decision:** objectives, epics, features, and PBIs remain in Azure DevOps. |
| PBI detail | **Proposed decision:** each PBI links directly to its GitHub Issues; the PBI does not duplicate their descriptions. |
| Release tracking | **Proposal:** use GitHub milestones for public release scope and GitHub Releases for user-facing changelogs. |
| Cross-system linking | **Proposal:** verify that a private Azure DevOps project can connect to a public repository before using the Azure Boards app or public `AB#` references. Until then, keep public GitHub URLs in private PBIs. |
| Automatic work-item creation | **Proposed decision:** do not create an Azure DevOps item for every GitHub Issue. |
| Issue templates | **Proposal:** add bug, feature-request, and task templates in a separate pull request after this model is approved. |

Maintainer approval of this document establishes the project tracking policy. It
does not authorize Azure DevOps or GitHub organization configuration changes.
