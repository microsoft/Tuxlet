# Milestone 4 — BYOS and team-by-team moves

| | |
|---|---|
| **Owner** | M4 owner (engineering lead) |
| **Last updated** | 2026-11-18 |
| **Related** | [Roadmap](tdcv2-roadmap.md) · [Milestone 3](tdcv2-milestone-3.md) |

**Labels.** **Agreed** = agreed direction. **Proposed** = recommended here. **Open** = not yet decided.

---

## 1. Summary

**Objective.** Let teams run v2 in their own subscriptions (bring your own subscription, BYOS), then move teams that want this one at a time (Agreed).

**Why it matters.** Compute cost, quota and policy move to the teams that use them, relieving TDC's shared capacity. TDC keeps a bounded hosted tier.

**Timing.** Not scheduled yet; target date to be set after M1. BYOS work can start when both conditions are met: there is confidence that migration and decommissioning of the previous solution can be completed, and an engineer is available who is not needed for that work. Migration and decommissioning remain the priority. Completing M3 is not required before BYOS work starts.

**Before / after.** M4 follows M3 in the delivery order. BYOS work may overlap M3 under the start conditions above. Last milestone in this roadmap.

## 2. Scope

| In scope | Out of scope |
|---|---|
| Customer subscription onboarding and preflight checks | Forcing eligible individuals or small teams onto BYOS |
| Administrator controls for sizes, policy and budget (Proposed placement) | All-at-once moves |
| VM ownership history and security incident routing (Proposed placement) | Windows VMs, Dev Box, pooling, GPU, new images |
| BYOS qualification and release | |
| Long-term TDC-hosted tier (Proposed) | |
| Team-by-team moves | |

## 3. Entry checklist

| Item | Status |
|---|---|
| Confidence that migration and decommissioning of the previous solution can be completed | Open |
| An engineer is available who is not needed for migration and decommissioning | Open |
| Requirement authors confirm which requirements block BYOS | Proposed, pending confirmation |
| Permission and resource layout for customer subscriptions agreed | Open |
| At least one customer subscription and administrator committed | Open |

The same start conditions apply to design work for governance, incident routing and the hosted tier.

## 4. Approach, sequence and gates

| Gate | What it means |
|---|---|
| **BYOS available** | [M3 migration and v1-retirement exit criteria](tdcv2-milestone-3.md#5-exit-criteria) passed; teams can create v2 VMs in their own subscriptions |
| **Team moves complete** | Every team has a recorded target; BYOS teams moved; the hosted tier holds only eligible users or exceptions |

The M3 prerequisite applies to BYOS availability, not to starting design or implementation. The independently tracked [central fleet-observability workstream](tdcv2-milestone-3.md#91-full-central-fleet-observability-independent-workstream) is not part of this prerequisite.

## 5. Exit criteria

### What "done" looks like

1. A subscription administrator onboards a subscription, and developers create v2 VMs in it.
2. Administrator-set VM sizes, policies and budgets are enforced when VMs are created, resized or renewed.
3. A security incident on a VM is routed to the engineer responsible at that time, with escalation.
4. A team moves from a TDC-owned subscription to its own, with consent, its data kept, and one manager per VM throughout.
5. TDC-owned subscriptions hold only eligible users or recorded exceptions.

### Formal exit criteria

1. Both gates passed, each with reviewed evidence from at least one customer subscription run outside TDC.
2. No VM managed by two systems at any point.
3. The TDC-hosted tier holds only eligible users or recorded exceptions.

## 6. Workstreams

### 6.1 Customer subscription onboarding

**Outcome.** v2 works in subscriptions TDC does not own.

**Deliverables.** Subscription onboarding · scoped permissions · preflight checks.

**Acceptance**
- An administrator onboards a subscription with scoped permissions. Preflight names blockers such as quota or policy.

**Depends on.** Customer-subscription layout.

### 6.2 Size, policy and budget controls

**Outcome.** Administrators set and enforce their own rules (Proposed placement).

**Deliverables.** Allowed-size, storage, policy and budget controls · audit records.

**Acceptance**
- Allowed sizes, storage, policy and budgets are enforced on create, resize and renew. Changes are audited.

**Depends on.** Onboarding; VM borrowing rules.

### 6.3 Ownership and incident routing

**Outcome.** Every VM has a responsible engineer and team (Proposed placement).

**Deliverables.** Ownership resolution · incident routing and escalation.

**Acceptance**
- Ownership is resolved at incident time. Incidents are routed with escalation, and unowned VMs are escalated.

**Depends on.** Onboarding; security signal source.

### 6.4 BYOS qualification and release

**Outcome.** BYOS is ready for teams.

**Deliverables.** Customer-subscription security and privacy reviews · release decision.

**Acceptance**
- Security and privacy reviews pass in a customer subscription run by someone outside TDC, and the release decision is recorded.

**Depends on.** Customer subscription onboarding, size, policy and budget controls, and ownership and incident routing; [M3 migration and v1-retirement exit criteria](tdcv2-milestone-3.md#5-exit-criteria) before release, not before development.

### 6.5 Long-term TDC-hosted tier

**Outcome.** A clear rule for who stays in TDC-owned subscriptions (Proposed).

**Deliverables.** Hosted-tier eligibility rules · recorded exceptions.

**Acceptance**
- Eligibility is defined and enforced, and exceptions are recorded.

**Depends on.** Capacity decision.

### 6.6 Team-by-team moves

**Outcome.** Teams that want BYOS are moved.

**Deliverables.** Recorded team targets · consent · moves with data protection and single management.

**Acceptance**
- Every team has a recorded target. Moving teams consent, data is kept, and each VM has one manager.

**Depends on.** BYOS released; M3 migration tooling.

## 7. Decisions needed

| Decision | Status | Needed by |
|---|---|---|
| Whether one design-partner customer subscription is allowed before M4 | Open | Before the M2 release |
| Requirement authors confirm which requirements block BYOS | Proposed, pending confirmation | M1 exit |
| Permission and resource layout for customer subscriptions | Open | M4 entry |
| VM borrowing rules: how far the model goes | Open | Early M4 design |
| Long-term TDC-hosted eligibility | Open | Before team moves |
| Move method between subscriptions | Open; reuse M3 tooling where possible | Before team moves |

## 8. Risks and dependencies

| Risk | Impact | Mitigation |
|---|---|---|
| Customer subscriptions expose problems that TDC-owned subscriptions hid (permissions, policies, quota, private assets) | High | BYOS role model used since M1; consider a design-partner subscription earlier |
| VM borrowing rules grow the scope | High | Bound the model early in M4 design |
| Teams move twice (v1 → TDC-owned v2 → own subscription) | Medium | Explain both steps up front; reuse M3 tooling |
| Teams stay in the hosted tier, keeping cost and capacity with TDC | Medium | Eligibility rules; a recorded target per team; quarterly review |

## 9. Tracking

- M4 work items: ADO (link TBD); task-level work and bugs as GitHub issues linked from ADO.
- Live status is in ADO and GitHub. This document changes only when scope or acceptance changes.

