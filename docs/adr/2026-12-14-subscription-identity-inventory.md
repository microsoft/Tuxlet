---
status: proposed
date: 2026-12-14
deciders: Tuxlet dev team
---

# Maintain a subscription-local identity inventory with separate permission boundaries

## Context and Problem Statement

The [M1 role model](../internal/roadmap/tdcv2-milestone-1.md#1-summary) separates
administrator, developer, operator, setup and support identities. The
[maintenance state proposal](2026-12-09-maintenance-state-and-identity.md#identity-and-data-boundary)
requires those boundaries but does not inventory their ownership or lifecycle.
Subscription administrators need to know which principals are planned, why they
need access, and when that access should end.

This ADR addresses the [identity inventory follow-up](https://github.com/microsoft/Tuxlet/issues/32)
from PR #27. Its baseline is the current default-branch architecture after that
PR, not the experimental deployment. The linked ADRs remain proposed; merging
their documentation did not approve provisioning or validate permissions.

## Decision Drivers

- Keep unattended maintenance separate from human and setup permissions.
- Make control-plane and data-plane grants independently reviewable.
- Distinguish a logical role, a proposed principal and an observed deployment.
- Keep each subscription's inventory current without publishing private details.

## Considered Options

- Maintain a shared planned-role baseline and a reconciled inventory per subscription.
- List identities only in deployment templates; this misses human access,
  temporary grants and assignments changed outside deployment.
- Reuse one service principal across duties or subscriptions; this conflicts with
  the role separation and user-identity direction in the
  [architecture](../internal/tuxlet-architecture.md#1-guiding-principles).

## Decision Outcome

**Proposed choice:** use the planned inventory below as the review baseline for
each hosting subscription. Have its administrator maintain a separate operational
inventory of actual principals and effective assignments. A logical role does
not require creating a new account: administrator, developer and support entries
can refer to existing Entra users or groups. Principal types remain open where
the source does not select one.

**Human outcome: pending; implementation and live validation deferred.** No human
acceptance is recorded here. The Tuxlet dev team must record a named approver,
date, accepted boundaries or required revisions, and the subscription's named
inventory custodian before this proposal can be treated as accepted.

### Planned identities in each hosting subscription

Every entry below is **planned, deployment unverified**, including in the M1 test
subscription. No deployed principal or effective role assignment has been
inspected. "No grant" describes this proposal, not proof of an Azure denial.

#### Subscription administrator

- **Purpose and principal:** an existing subscription-authorized human or group
  provisions shared resources, onboards users and manages access. The
  [multi-user proposal](../internal/tuxlet-architecture.md#91-roles) identifies
  subscription administration separately from regular users.
- **Control plane and scope:** shared-resource deployment and role assignments
  in the selected subscription and user resource groups. The source mentions
  `Owner` / `User Access Administrator` for assignment authority; the complete
  deployment role combination and activation model remain undecided. This ADR
  does not grant standing subscription Owner.
- **Data plane:** proposed read access to maintenance records; the experimental
  [reader-role contract](https://github.com/microsoft/Tuxlet/blob/d0da63fb2b358cab86f96704e431ad7def69a388/specs/001-insub-maintenance-operator/contracts/operator-role.md#reader-roles-not-the-operator)
  suggests `Storage Table Data Reader` on the operator storage account.
- **Lifecycle and separation:** proposed access review on administrator handover,
  assignment changes and subscription teardown. Do not use this principal for
  scheduled maintenance or setup. Administrator power can still alter roles or
  delete storage; reader intent is not an immutable-audit guarantee.

#### Developer

- **Purpose and principal:** the developer's own Azure sign-in drives client VM
  lifecycle and connection operations, not a shared service principal
  ([client authentication](../internal/tuxlet-architecture.md#22-tux-cli)).
- **Control plane and scope:** the
  [per-user resource-group proposal](../internal/tuxlet-architecture.md#92-per-user-resource-groups)
  describes `Owner` / `Contributor` on that user's RG, subnet join permission on
  the assigned shared subnet, and shared Bastion/VNet reads. These are candidate
  grants, not an approved minimum. The role choice and exact connection actions
  need review; users do not self-provision shared infrastructure.
- **Data plane:** no direct maintenance-record grant. Access to the user's setup
  logs and recipe dependencies requires its own approved permission mapping;
  [M1 setup acceptance](../internal/roadmap/tdcv2-milestone-1.md#63-durable-setup-and-recovery)
  does not specify those roles.
- **Lifecycle and separation:** proposed grants follow onboarding and end on
  offboarding or loss of the owned scope. Remove shared-subnet and Bastion grants
  when no longer needed. Do not reuse the developer sign-in for unattended setup
  or operator jobs. A candidate Owner grant could enable self-escalation; its
  compatibility with record isolation must be resolved, not assumed.

#### Maintenance operator

- **Purpose and principal:** under the existing Automation cloud-job proposal,
  a dedicated user-assigned managed identity per hosting subscription performs
  scheduled maintenance
  ([execution proposal](2026-12-09-maintenance-operator-execution.md#decision-outcome)).
  Retain this cloud-job baseline while reviewing Network Security Perimeter
  compatibility below; actual cloud-job/UAMI attribution remains unverified.
  `tuxlet-maint-operator` is the experimental name, not a deployed identity.
- **Control plane and scope:** candidate VM/resource discovery reads, instance
  view, `installPatches/action`, `assessPatches/action`, `runCommand/action`,
  `restart/action`, and operation-status reads are detailed in the pinned
  [operator role contract](https://github.com/microsoft/Tuxlet/blob/d0da63fb2b358cab86f96704e431ad7def69a388/specs/001-insub-maintenance-operator/contracts/operator-role.md#custom-role-tuxlet-maintenance-operator).
  Prefer the narrowest workable target scopes. The architecture requires
  explicit assignments for each maintained user RG; an assignment on the shared
  RG does not reach sibling RGs. Discovery scope and any subscription-wide grant
  require review. Tags select work but do not restrict Azure authorization.
- **Data plane:** table-specific permissions are listed below. No storage keys,
  role-management, VM creation/deletion, developer or support grants are proposed.
- **Lifecycle and separation:** proposed provisioning creates and attaches the
  identity only after approval. Changes to maintained RGs require assignment
  reconciliation. Retirement stops scheduling and reconciles active jobs before
  removing assignments and the identity; record retention is decided separately.
  Run Command can execute arbitrary guest scripts even when the intended script
  only counts sessions. This residual risk needs explicit human review.

#### Setup

- **Purpose and principal:** a distinct setup identity supports customization
  after the client exits, as required by
  [M1 durable setup](../internal/roadmap/tdcv2-milestone-1.md#63-durable-setup-and-recovery).
  Human, workload or VM-bound identity type and instance count remain undecided.
- **Control plane, data plane and scope:** exact Azure roles, recipe/private
  dependency reads, setup-state/log writes and target VM/RG scope are unresolved.
  A requirement to complete setup is not permission to assign broad Contributor,
  reuse the operator identity or read maintenance tables.
- **Lifecycle and separation:** creation, credential handling, retry lifetime and
  revocation must be defined by the setup decision before provisioning. The
  proposed lifecycle bounds access to approved setup work, including any
  authorized recovery, and removes it when that need ends. Keep setup separate
  from developer, administrator, operator and temporary support access.

#### Support

- **Purpose and principal:** a separately attributable support principal reads
  only approved subscription-local diagnostics under an explicit temporary grant
  ([M1 support acceptance](../internal/roadmap/tdcv2-milestone-1.md#66-local-diagnostics-and-support-access)).
  The principal/group arrangement and grant mechanism remain open.
- **Control plane and scope:** no VM mutation, role-management or deployment
  authority is granted here. Required diagnostic discovery reads remain to be
  specified for the approved resources.
- **Data plane and scope:** read-only access to the approved diagnostic subset.
  The experimental contract suggests `Storage Table Data Reader` on the operator
  storage account; account-wide reads are a candidate, not an entitlement to
  every table or log.
- **Lifecycle and separation:** no standing grant. Record an approver, purpose,
  scope and expiry; revoke early when support ends. Prove denial before, outside
  and after the grant, including expiry and revocation. Do not reuse operator,
  administrator, developer or setup credentials.

### Mutable coordination state versus audit entries

The [state proposal](2026-12-09-maintenance-state-and-identity.md#decision-outcome)
defines two separate Table Storage boundaries for the operator identity:

| Target | Intended data permissions | Permissions not granted |
| --- | --- | --- |
| `runs`: outcomes, lock, progress and health | Entity read, add and update | Entity delete |
| `vmresults`: final per-VM audit entry | Entity read and add | Entity update and delete |

Use separate candidate custom role definitions and table-scoped assignments:
the `runs` update permission must not reach `vmresults`. Do not replace these
with a broad storage data contributor role or a combined role on both tables.
Review all inherited and overlapping grants as well as the intended assignments.
Disable shared-key authentication as proposed in the state ADR.

These are intended permissions, not verified Azure enforcement. Insert-only
operator access is not immutable storage, and mutable run records are not final
audit entries. Administrator reads and temporary support reads do not authorize
either identity to write audit rows through those reader roles.

### Boundaries not yet assigned an additional subscription identity

The [plan-trust proposal](2026-12-09-maintenance-plan-trust.md#trust-boundary-and-consequences)
uses public GitHub reads without publisher credentials in the operator. Plan
publication and trust-pin administration are separate authorities; this ADR
creates no Azure publisher identity. GitHub publishing rights need their own
owner and review.

An updater or central deployment identity depends on
[#30](https://github.com/microsoft/Tuxlet/issues/30); neither candidate is selected
here. Add its principal, scopes and lifecycle to this inventory if that decision
requires one. Central telemetry/export identities are also deferred until the
[export decisions](../internal/tuxlet-architecture.md#26-central-observability-log-analytics--monitor).
Storage reachability and network exceptions belong to
[#31](https://github.com/microsoft/Tuxlet/issues/31), not to RBAC approval.

### Unresolved cloud-job perimeter and identity compatibility

The revised network proposal in
[#36](https://github.com/microsoft/Tuxlet/pull/36), supporting #31, retains
Automation cloud jobs and evaluates Storage Network Security Perimeter (NSP)
with a hosting-subscription inbound rule before reconsidering another execution
model. NSP is an additional boundary on the public Table endpoint, not private
connectivity or an Automation-account-only boundary. This proposal does not
establish a private-only policy.

The execution, network and identity owners must establish whether the actual
cloud-job/UAMI/Table path qualifies under the subscription rule, which
subscription attributes Azure evaluates, and the required identity attachment
and configuration. Compatibility and enforcement remain unverified. Keep
dedicated operator identity and Table authorization independent of the perimeter;
do not broaden roles or change identity types merely to make access succeed.
Administrator and temporary support reads need separately approved paths:
managing a subscription does not establish that a human principal qualifies
under its subscription-based inbound rule.

Record the selected principal, effective grants and any approved operational
access path in the inventory. Coordinate separately authorized compatibility
and enforcement evidence with #31; documentation or Transition-mode access
alone is not proof of enforced NSP behavior. An incompatible result returns to
human review, not an automatic Hybrid Worker migration.

### Conditional Hybrid Worker alternative

Only if a later human decision revisits extension-based Hybrid Runbook Workers
does the following identity constraint apply. It is not a required migration or
an accepted execution change.
[Microsoft Learn's Hybrid Worker identity guidance](https://learn.microsoft.com/en-us/azure/automation/automation-hrw-run-runbooks#use-runbook-authentication-with-managed-identities),
reviewed on 2026-12-14, states that an Automation account's user-assigned managed
identity cannot be used on a Hybrid Worker. It describes the account's
system-assigned identity, or an Azure worker VM's system- or user-assigned
identity. The documented VM-identity path is unavailable when an Automation
account managed identity is enabled; the account's system-assigned identity
takes precedence.

Before selecting a Hybrid Worker alternative, the execution and identity
owners must reconcile account identity configuration, worker identity selection
and precedence, and the principal actually used by runbooks. Review worker-host
and registration permissions separately from operator VM and Table grants.
Record each required principal's scope, runtime attachment, lifecycle and
effective permissions in the inventory. Neither an account system identity nor
a worker VM identity is selected or provisioned here. This compatibility review
blocks treating the cloud-job UAMI inventory as sufficient for a worker trial;
documentation alone does not validate authentication on the selected runtime.

### Inventory ownership and maintenance

**Proposed responsibility:** the Tuxlet dev team owns this planned-role baseline.
Each subscription administrator names an operational inventory custodian before
provisioning. Component owners supply intended permission changes; the custodian
reconciles them with observed assignments. The support-grant approver supplies
grant and revocation records. Named people and their acceptance remain pending.

For each logical role and actual principal, the operational inventory records:
tenant/subscription and principal identifiers; identity type; purpose and owner;
resource scopes; role definitions, actions and data actions; inherited grants;
runtime attachment; approval/evidence links; creation and retirement status;
temporary-grant approver and expiry; and last reconciliation date and reviewer.
Track **planned**, **provisioned but unvalidated**, **validated within the cited
test scope**, and **retired** separately. Unknown values stay explicit.

Keep actual identifiers and access records in an access-controlled,
subscription-owner-maintained record, not this public-ready repository. Do not
store credentials in either inventory. This ADR does not choose an inventory
service or reuse the operator's maintenance tables.

Update the inventory with provisioning, onboarding/offboarding, RG moves,
identity replacement, runtime reattachment, role-definition or assignment
changes, setup recovery changes, support grants/expiry/revocation, update-path
or export decisions, and teardown. Reconcile before each approved live trial
and M1 exit. **Proposed regular cadence after deployment:** monthly and at
custodian handover; approval must confirm the cadence and responsible owner.
Record drift and unresolved access rather than treating an old inventory as
evidence. Fixing drift still requires the applicable change authorization.

### Approval and deferred validation

The [parent tracker](https://github.com/microsoft/Tuxlet/issues/28) and
[#32](https://github.com/microsoft/Tuxlet/issues/32) retain the pending decision;
do not close this work as human-approved based on this document alone.
Before provisioning, the named human decision must resolve the administrator and
developer role choices, setup permissions/lifetime, support-grant mechanism,
operator discovery/target scopes, execution-path identity compatibility,
Run Command risk and inventory ownership.
The [M1 proof-input gate](../internal/roadmap/tdcv2-milestone-1.md#61-approve-the-proof-inputs)
requires approved allowed/denied actions and a live test/cleanup plan.

Provisioning and permission-validation follow-ups are **deferred**, not executed
or authorized by this ADR. After human approval, link separately authorized
implementation and live-evidence work from #32. Validation must use actual
principals to check allowed operations and denied cross-role, cross-RG and
cross-table operations, including attempted audit updates/deletes and run deletes.
It must also demonstrate support expiry/revocation, reconcile inherited grants,
and record cleanup. Documentation review cannot establish least privilege.

## Consequences

The inventory makes missing decisions and stale grants visible but adds a
subscription-owner reconciliation duty. Without an owner and regular updates,
deployment templates alone cannot account for manual or temporary access.
Acceptance of this ADR would approve the inventory approach, not certify any
deployed permissions, approve the other proposed ADRs, or authorize deployment.
