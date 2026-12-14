---
status: proposed
date: 2026-12-09
deciders: Tuxlet dev team
---

# Verify maintenance plans through a release tag and digest index

## Context and Problem Statement

The maintenance operator loads policy at runtime. It must reject missing, invalid or
untrusted policy rather than silently substitute another plan. The publisher also needs a
way to distribute plan revisions without redeploying each operator.

This decision selects the initial integration trial's trust mechanism. It does not claim
protection against compromise of the plan publisher.

## Decision Drivers

- Verify the exact plan bytes used by a run.
- Fetch the plan and its approval index from one immutable revision.
- Distinguish rejected content from temporary network or service failures.
- Keep publisher access and trust configuration separate from developer VM permissions.

## Considered Options

- An administrator-pinned commit SHA, changed explicitly for each plan revision.
- An administrator-configured release tag and a digest index in the same repository.
- Signed plans with a separately managed trust root.

## Decision Outcome

**Proposed choice:** follow an administrator-configured, protected GitHub release tag and
verify the plan against a SHA-256 digest index at the resolved commit.

The administrator configures the repository, tag, plan path and index path. On each tick,
the operator resolves the tag to a commit and fetches both files at that exact commit.
It validates the index, compares the plan's raw-byte SHA-256 with the entry for that path,
and validates the plan schema before allowing VM maintenance.

There is no cached-plan fallback. A missing pin or tag, digest mismatch, or invalid content
blocks maintenance. Network failures and throttling also block maintenance but are reported
as unavailable rather than accepted. An interrupted run must retain its recorded plan
revision rather than mix revisions.

Commit-only pinning provides a simpler fixed reference, but requires administrator changes
for every plan update. Tag-plus-index permits publisher-controlled updates while checking
that a tick uses consistent content. Signing provides a separate authenticity boundary,
but requires a key, trust-root and rotation design that this trial does not establish.

### Trust boundary and consequences

- The publisher must protect the release tag and maintain the matching digest index in the
  same commit as the plan. The operator does not verify GitHub tag-protection settings.
- The digest detects inconsistent content. It is not a signature or an independent approval.
  An actor controlling the repository and release tag can publish both a changed plan and
  its matching digest. This residual risk requires explicit human acceptance for the trial.
- The initial path uses public GitHub content without publisher credentials in the
  operator. Public endpoints are an availability dependency, not an internal-only service.
- Independent eligibility checks and fixed kernel exclusions remain necessary even when a
  plan passes verification.

### Review and validation

Keep the tag and maintenance-window settings fixed while a trial run is active. The
experimental recovery path can fail to locate an interrupted run when the effective window
changes; the trust mechanism does not resolve that coordination defect.

Local tests must cover revision consistency, schema failures, digest mismatches, missing
content and unavailable endpoints without VM mutations. The live trial must demonstrate
valid-plan execution and rejection of a mismatched plan without changing VMs.

Before expanding beyond the initial integration trial, revisit publisher-compromise
protection and whether plans need signing or an out-of-repository trust root. Approval here
does not close the broader runtime-configuration threat model.

## Related Decisions and Evidence

- [Maintenance operator execution](2026-12-09-maintenance-operator-execution.md).
- [Maintenance state and identity](2026-12-09-maintenance-state-and-identity.md).
- [Constitution principle VI](../../.specify/memory/constitution.md#vi-trusted-runtime-configuration).
- [Speedrun research R6](https://github.com/microsoft/Tuxlet/blob/d0da63fb2b358cab86f96704e431ad7def69a388/specs/001-insub-maintenance-operator/research.md):
  experimental rationale and alternatives, not live proof or decision approval.
