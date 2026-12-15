---
status: draft
date: 2026-12-14
---

# Maintenance storage network boundary

## Direction for review

**Retain Azure Automation cloud jobs and evaluate Azure Network Security
Perimeter (NSP) with a hosting-subscription inbound rule for maintenance
storage.** Preserve the lightweight execution model rather than introducing a
Hybrid Runbook Worker to obtain a private endpoint. Independently require the
operator's dedicated managed identity and narrowly scoped Table permissions.

NSP is a candidate additional access boundary on the public endpoint, not
private connectivity. Its compatibility with the actual Automation
cloud-job/user-assigned managed identity (UAMI)/Table path remains unverified.
The next step is to resolve that compatibility before accepting a control
design, not to assume either that it works or that a worker VM is necessary.

This note supports [issue #31](https://github.com/microsoft/Tuxlet/issues/31),
under [#28](https://github.com/microsoft/Tuxlet/issues/28). It is design and
evaluation input for maintainers and subscription administrators, not an
accepted ADR, behavioral spec, deployment authorization or enforcement claim.
The direction to revise this proposal does not authorize implementation or a
live trial.

## Origin and cloud-job constraints

The [original review request](https://github.com/microsoft/Tuxlet/pull/27#discussion_r4877157159)
asks to lock down storage as much as possible because only the operator needs
it. It does not specify private endpoints or accept the overhead of a worker
VM. #31 asks for a permitted boundary, feasible controls and eventual evidence;
it does not itself accept an architecture.

At source revision `2885a0599745dcc2755019a9f37217a4066d2140`, both the
[execution ADR](../adr/2026-12-09-maintenance-operator-execution.md) and
[state and identity ADR](../adr/2026-12-09-maintenance-state-and-identity.md)
remain **proposed**. The latter explicitly describes a public storage endpoint
with identity-based access. Merging
[PR #27](https://github.com/microsoft/Tuxlet/pull/27) did not accept those
decisions. Continued public-endpoint use is not automatically an exception to
an established private-only policy.

Microsoft Learn documentation reviewed on 2026-12-14 establishes these
constraints, not successful operation of Tuxlet:

- [Automation Private Link limitations][automation-private-link] state that
  cloud jobs cannot access resources secured by private endpoints. An
  Automation-account private endpoint does not attach a sandbox to a VNet.
- [Cloud runbook execution guidance][cloud-execution] says conventional Storage
  firewall restrictions block cloud jobs even with the trusted-services
  exception. That checkbox is not an Automation bypass.
- [Storage IP-rule limitations][storage-limitations] prevent using public IP
  rules to identify same-region Azure service traffic. We have not established
  a documented dedicated cloud-job egress IP. An address observed in one job
  or a broad Azure regional allowlist is not a reliable operator boundary.
- [Storage NSP documentation][storage-nsp] explicitly covers Table HTTPS
  operations and subscription-based inbound rules for callers from services
  that are not onboarded to NSP. This is a separate mechanism from conventional
  firewall allowlisting and warrants evaluation.

## Candidate perimeter

Propose associating the dedicated maintenance storage account with an NSP
profile in the hosting subscription. Allow the hosting subscription through an
inbound subscription-based rule; do not allow arbitrary public IP ranges or
unrelated subscriptions. Use the normal public Table HTTPS endpoint and the
existing proposed cloud-job operator identity.

The [NSP service list][nsp-concepts] does not list Automation as an onboarded
member. Therefore, do not assume the Automation account can join the perimeter
or rely on intra-perimeter access. Evaluate the documented subscription-rule
mechanism, including how Azure attributes requests made with the selected UAMI.
An API Management managed-identity example is not proof of Automation support.

For an accepted design, propose `publicNetworkAccess: SecuredByPerimeter` and
an association with `accessMode: Enforced`, subject to confirming the supported
Storage API and deployment configuration. [Transition mode][nsp-transition]
can fall back to existing account firewall rules; successful access in that
mode alone does not demonstrate enforcement.

NSP enforced rules take precedence over the account firewall. Review the
perimeter's complete membership and rule set, not just the intended inbound
rule. Intra-perimeter traffic and any private endpoints create other admitted
paths; NSP does not filter Private Link traffic. Do not create private endpoints
or add unrelated resources to this candidate by default.

This is a subscription-wide, identity-informed boundary, not an
Automation-account-only or physical-source boundary. Other matching
subscription resources may pass the perimeter gate but still need Table data
authorization. Do not claim that a stolen operator token fails when replayed
from elsewhere without establishing the relevant semantics. NSP on Storage
does not filter the runbook's outbound traffic or reduce its VM permissions.

## Independent storage controls

These controls remain necessary whether or not NSP proves compatible:

- Use a dedicated subscription-local maintenance account and only the required
  tables. Do not reuse it for developer data, packages or unrelated services.
- Authenticate with the dedicated operator managed identity. Explicitly set
  `allowSharedKeyAccess: false`; [Shared Key guidance][shared-key] also documents
  rejection of account-key-signed service/account SAS access. Do not distribute
  account keys or add credential-based fallbacks.
- Assign data permissions at the [individual table scope][table-roles] where
  feasible and inspect inherited grants. Preserve separate administrator read
  and time-bound support roles; developers receive no direct record access.
  The proposed `runs` and `vmresults` operation-level restrictions still need
  permission-model review and live verification. Table scope alone does not
  prove insert-only or immutable audit records.
- Give the operator no storage configuration, role-assignment or key-management
  privileges. Limit and monitor who can alter these controls, including NSP
  associations and rules. Subscription administrators can still change them.
- [Require HTTPS][secure-transfer] and explicitly configure the supported
  minimum TLS version. Disable Blob anonymous access as defense in depth if
  the account supports Blob service; that setting does not secure Table data.
- Review subscription-local diagnostics, redaction, retention and alerts for
  authorization failures and changes to grants, Shared Key and perimeter
  configuration. Avoid creating a diagnostics dependency cycle during recovery.

Table storage is not proposed solely for history. It also supplies conditional
coordination writes, progress and recovery markers. Automation streams and
managed diagnostic export can improve history but are asynchronous and do not
replace those transactional semantics. This note does not change the proposed
store or its audit requirements.

## Compatibility evaluation and decision gates

Before accepting implementation scope, review:

- Whether the actual Automation cloud job can access Table HTTPS operations
  through the proposed subscription rule using the selected UAMI. Establish
  which subscription attributes Azure evaluates, relevant limitations and the
  identity attachment/configuration. Coordinate this with
  [#32](https://github.com/microsoft/Tuxlet/issues/32); do not change identity
  types or grant broader permissions merely to obtain a successful call.
- Required NSP/Storage API versions, region support, policy constraints,
  configuration ownership, costs and diagnostics. Review the documented
  [Storage feature limitations][storage-nsp], including incompatible backup
  features, against the intended recovery requirements.
- The administrator and support read path. Do not assume a human principal
  qualifies for a subscription rule because that person manages the
  subscription. Evaluate an approved managed-identity operational tool or
  narrowly scoped explicit source rule, with separate data authorization.
- Whether a subscription-wide boundary provides sufficient protection given
  token compromise, other allowed resources and administrator control.

If NSP is incompatible, report the exact reason for human review. The team can
accept identity-protected public access with its residual risks, revise the
requirements or reconsider another execution/intermediary model. Do not
silently disable enforcement, broaden the allowed subscriptions or introduce
a Hybrid Worker. Hybrid/private-endpoint execution is a different hosting
decision, not the default or a prerequisite for durable records.

The cloud-job baseline means no new worker packaging or worker-group targeting
is requested from [#30](https://github.com/microsoft/Tuxlet/issues/30).
Other workstreams' existing decisions remain independent; this draft does not
accept or rewrite their ADRs.

## Operational access and recovery

Record the permitted operator, administrator and any temporary support paths
alongside the accepted rule set. Routine troubleshooting should distinguish
token/permission failure, perimeter denial and service unavailability.
Authorized control-plane recovery remains distinct from Table data access.

If coordination cannot be established, block new maintenance work and report
the failed stage in Automation job output. Existing guest operations can
continue after storage access fails; a perimeter block does not cancel them.
Report missing final records as missing. Suspend scheduling and reconcile
in-flight operations and lock state before resuming.

Do not automatically fall back to unenforced public access or Shared Key.
Any temporary widening of an accepted boundary needs a named approver,
reason, resource/caller scope, permitted operations, start/expiry, responsible
owner, revocation procedure and evidence of removal. This is an exception to
the eventual accepted controls, not a claim that public endpoints are already
prohibited.

## Approval and future evidence

Human approval of the eventual control design and any pilot spec/plan/task
updates remains required before implementation. This note changes neither the
pilot artifacts nor the execution ADR's unresolved shared-core exception.
Separately obtain explicit approval before deploying resources or conducting
any live compatibility trial. Record its design revision, subscription and
resource scope, identities, test operations, owner, costs, disposable data,
schedule state, stop conditions and cleanup.

Before a live trial, confirm that perimeter-denial diagnostics are available
through an approved logging path, independently of Table authorization failures.

Proposed future checks, **not results**:

- Capture the deployed revision, actual cloud-job target and identity,
  Storage public-access settings, NSP association mode, all rules/memberships,
  fallback firewall settings and any private endpoint connections.
- Show the actual cloud operator's required `runs` reads/inserts/conditional
  updates and `vmresults` reads/inserts with NSP enforced. An ARM query,
  resource creation or a Transition-mode success is insufficient.
- Isolate perimeter evaluation from Table authorization. In an explicitly
  approved disposable-data trial, hold an authorized test identity and harmless
  read constant while changing only the matching perimeter allowance. Also
  test a suitably authorized nonmatching subscription identity under a reviewed
  plan. Correlate each outcome with NSP access logs; a generic 403 or missing
  data role alone does not prove perimeter denial. Do not copy operator tokens
  to external hosts or infer physical-origin enforcement from these checks.
- Separately verify actual operator per-table permissions, denied identities,
  rejected Shared Key/SAS and insecure transport. These are authorization and
  transport checks, not NSP boundary evidence.
- Verify approved administrator reads, support revocation if exercised,
  fail-closed behavior and recovery without silent enforcement fallback.
  Remove trial data, temporary grants/rules and other test resources, and
  record cleanup without publishing tokens or sensitive identifiers.

**Acceptance status:** cloud-job-compatible NSP is proposed for evaluation,
not proven compatible or accepted. No controls have been implemented and no
live allow/deny evidence was produced here. #31 remains open pending the
accepted design, separately linked implementation, approved evidence and
operational outcome, or explicit human disposition of unmet criteria.

[automation-private-link]: https://learn.microsoft.com/en-us/azure/automation/how-to/private-link-security#limitations
[cloud-execution]: https://learn.microsoft.com/en-us/azure/automation/automation-runbook-execution#runbook-execution-environment
[storage-limitations]: https://learn.microsoft.com/en-us/azure/storage/common/storage-network-security-limitations
[storage-nsp]: https://learn.microsoft.com/en-us/azure/storage/common/storage-network-security-perimeter
[nsp-concepts]: https://learn.microsoft.com/en-us/azure/private-link/network-security-perimeter-concepts
[nsp-transition]: https://learn.microsoft.com/en-us/azure/private-link/network-security-perimeter-transition
[shared-key]: https://learn.microsoft.com/en-us/azure/storage/common/shared-key-authorization-prevent
[table-roles]: https://learn.microsoft.com/en-us/azure/storage/tables/assign-azure-role-data-access
[secure-transfer]: https://learn.microsoft.com/en-us/azure/storage/common/storage-require-secure-transfer
