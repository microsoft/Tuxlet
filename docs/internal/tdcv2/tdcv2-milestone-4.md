# Milestone 4 — BYOS and team-by-team moves

| | |
|---|---|
| **Status** | Draft for review |
| **Owner** | M4 owner (engineering lead) |
| **Last updated** | 2026-11-10 |
| **Related** | [Roadmap](tdcv2-roadmap.md) · [Milestone 3](tdcv2-milestone-3.md) |

**Labels.** **Agreed** = agreed in the 2026-11-10 engineering sync. **Proposed** = recommended here; approval pending. **Open** = not yet decided.

---

## 1. Summary

**Objective.** Let teams run v2 in their own subscriptions (bring your own subscription, BYOS), then move teams that want this one at a time (Agreed).

**Why it matters.** Compute cost, quota and policy move to the teams that use them, relieving TDC's shared capacity. TDC keeps a bounded hosted tier.

**Timing.** Set at M1 exit; starts once M3 migration groups are stable.

**Before / after.** Follows M3 (migrate existing VMs and retire v1). Last milestone in this roadmap.

## 2. What "done" looks like

1. A subscription administrator onboards a subscription, and developers create v2 VMs in it.
2. Administrator-set VM sizes, policies and budgets are enforced when VMs are created, resized or renewed.
3. A security incident on a VM is routed to the engineer responsible at that time, with escalation.
4. A team moves from a TDC-owned subscription to its own, with consent, its data kept, and one manager per VM throughout.
5. TDC-owned subscriptions hold only eligible users or recorded exceptions.

## 3. Scope

| In scope | Out of scope |
|---|---|
| Customer subscription onboarding and preflight checks | Forcing eligible individuals or small teams onto BYOS |
| Administrator controls for sizes, policy and budget (Proposed placement) | All-at-once moves |
| VM ownership history and security incident routing (Proposed placement) | Windows VMs, Dev Box, pooling, GPU, new images |
| BYOS qualification and release | |
| Long-term TDC-hosted tier (Proposed) | |
| Team-by-team moves | |

## 4. Entry checklist

| Item | Status |
|---|---|
| M3 migration groups stable, or an approved decision to start earlier | Open |
| Requirement authors confirm which requirements block BYOS | Proposed, pending confirmation |
| Permission and resource layout for customer subscriptions agreed | Open |
| At least one customer subscription and administrator committed | Open |

Design work for governance, incident routing and the hosted tier can start earlier.

## 5. Epics

| Epic | Outcome | Done when | Main dependencies |
|---|---|---|---|
| **Customer subscription onboarding** | v2 works in subscriptions TDC does not own | An administrator onboards a subscription with scoped permissions; preflight names blockers such as quota or policy | Customer-subscription layout |
| **Size, policy and budget controls** (Proposed placement) | Administrators set and enforce their own rules | Allowed sizes, storage, policy and budgets enforced on create, resize and renew; changes audited | Onboarding; VM borrowing rules |
| **Ownership and incident routing** (Proposed placement) | Every VM has a responsible engineer and team | Ownership resolved at incident time; incidents routed with escalation; unowned VMs escalated | Onboarding; security signal source |
| **BYOS qualification and release** | BYOS is ready for teams | Security and privacy reviews passed in a customer subscription run by someone outside TDC; release decision recorded | The three epics above |
| **Long-term TDC-hosted tier** (Proposed) | A clear rule for who stays in TDC-owned subscriptions | Eligibility defined and enforced; exceptions recorded | Capacity decision |
| **Team-by-team moves** | Teams that want BYOS are moved | Every team has a recorded target; moving teams consent; data kept; one manager per VM | BYOS released; M3 migration tooling |

## 6. Decisions needed

| Decision | Status | Needed by |
|---|---|---|
| Whether one design-partner customer subscription is allowed before M4 | Open | Before the M2 release |
| Requirement authors confirm which requirements block BYOS | Proposed, pending confirmation | M1 exit |
| Permission and resource layout for customer subscriptions | Open | M4 entry |
| VM borrowing rules: how far the model goes | Open | Early M4 design |
| Long-term TDC-hosted eligibility | Open | Before team moves |
| Move method between subscriptions | Open; reuse M3 tooling where possible | Before team moves |

## 7. Sequence and gates

| Gate | What it means |
|---|---|
| **BYOS available** | Teams can create v2 VMs in their own subscriptions |
| **Team moves complete** | Every team has a recorded target; BYOS teams moved; the hosted tier holds only eligible users or exceptions |

## 8. Exit criteria

1. Both gates passed, each with reviewed evidence from at least one customer subscription run outside TDC.
2. No VM managed by two systems at any point.
3. The TDC-hosted tier holds only eligible users or recorded exceptions.

## 9. Risks and dependencies

| Risk | Impact | Mitigation |
|---|---|---|
| Customer subscriptions expose problems that TDC-owned subscriptions hid (permissions, policies, quota, private assets) | High | BYOS role model used since M1; consider a design-partner subscription earlier |
| VM borrowing rules grow the scope | High | Bound the model early in M4 design |
| Teams move twice (v1 → TDC-owned v2 → own subscription) | Medium | Explain both steps up front; reuse M3 tooling |
| Teams stay in the hosted tier, keeping cost and capacity with TDC | Medium | Eligibility rules; a recorded target per team; quarterly review |

## 10. Tracking

- M4 epics: ADO (link TBD). Features and work items in ADO; task-level work and bugs as GitHub issues linked from ADO.
- Live status is in ADO and GitHub. This document changes only when scope or acceptance changes.

## 11. Change log

| Date | Change |
|---|---|
| 2026-11-10 | Rewritten in the simplified milestone format. BYOS placed after the migration of existing VMs (Agreed). Work-item detail left to ADO and the previous version. |
