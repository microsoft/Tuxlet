# Tuxlet work tracking

**Status:** Draft for maintainer review

## Purpose

Tuxlet uses Azure DevOps and GitHub for different parts of project tracking:

- Azure DevOps holds planning and reporting information, such as objectives,
  milestones, priorities, and delivery status.
- GitHub holds contributor-facing designs, decisions, tasks, bugs, feature
  requests, implementation discussion, and pull requests.

GitHub Issues are the source of truth for detailed work. Azure DevOps work items
link to the relevant Issues instead of copying their content.

This model lets maintainers report progress through an existing planning system
while keeping the information needed to contribute in the repository.

## Principles

1. Put contributor-facing information in GitHub.
2. Put internal prioritization, schedules, and reporting in Azure DevOps.
3. Keep detailed scope, acceptance criteria, and implementation notes in one
   place: the GitHub Issue.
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
- acceptance criteria and implementation discussion;
- dependencies and links to relevant designs, ADRs, and specifications.

Use the `spec-work` label for implementation Issues derived from approved
specifications. Keep those Issues distinct from incoming bug reports and feature
requests.

## Work item hierarchy

```text
Objective or key result       (Azure DevOps)
└─ Epic                       (Azure DevOps)
   └─ Feature                 (Azure DevOps)
      └─ PBI                  (Azure DevOps)
         └─ GitHub Issue(s)   (detailed source of truth)
```

The Azure DevOps process uses PBIs at approximately the same level as user
stories. GitHub Issues provide the task and bug detail below a PBI.

## Link Azure DevOps and GitHub

The proposed integration uses the
[Azure Boards app for GitHub](https://learn.microsoft.com/en-us/azure/devops/boards/github/install-github-app?view=azure-devops).
Repository and Azure DevOps administrators must complete the one-time setup.
Limit the app to this repository and the Azure DevOps project that owns the
planning backlog.

After setup:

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

Automatic creation of an Azure DevOps item for every GitHub Issue is out of
scope. Most tasks and bugs do not need a separate Azure DevOps item, and
automatic creation would add duplicate backlog entries.

## Workflow

1. Review the roadmap and milestone definitions through a pull request.
2. Create the milestone epics and features in Azure DevOps.
3. Record durable decisions in ADRs. Translate approved designs into specs and
   implementation Issues when the [spec workflow](../specs/README.md) applies.
4. When the team schedules work, create a PBI in Azure DevOps.
5. Add `AB#<PBI-id>` to each related GitHub Issue description.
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

- an optional `AB#<PBI-id>` tracking reference;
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
| Detailed work location | **Proposed decision:** tasks and bugs use GitHub Issues as their source of truth. |
| Planning hierarchy | **Proposed decision:** objectives, epics, features, and PBIs remain in Azure DevOps. |
| PBI detail | **Proposed decision:** each PBI links directly to its GitHub Issues; the PBI does not duplicate their descriptions. |
| Cross-system linking | **Proposal:** use the Azure Boards app and `AB#` references after administrators complete setup. |
| Automatic work-item creation | **Proposed decision:** do not create an Azure DevOps item for every GitHub Issue. |
| Issue templates | **Proposal:** add bug, feature-request, and task templates in a separate pull request after this model is approved. |

Maintainer approval of this document establishes the project tracking policy. It
does not authorize Azure DevOps or GitHub organization configuration changes.
