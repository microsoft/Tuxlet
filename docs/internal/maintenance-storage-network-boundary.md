---
status: draft
date: 2026-12-14
---

# Maintenance storage network boundary

## Decision requested

**Recommendation for Tuxlet dev team review:** if maintenance storage must reject
callers outside an approved network boundary, run the operator on an
extension-based Azure Automation Hybrid Runbook Worker in the hosting
subscription. Connect it to Azure Table Storage through a Table private endpoint
and disable storage public network access. This changes the proposed execution
path and requires an explicit architectural decision before implementation.

The alternative is to retain the proposed Automation cloud job and explicitly
accept a time-bound public-endpoint exception for a constrained trial. That
exception would not satisfy the requested network restriction or prove
operator-only reachability. If neither choice is approved, keep deployment and
live validation blocked.

This note supports [issue #31](https://github.com/microsoft/Tuxlet/issues/31),
under [#28](https://github.com/microsoft/Tuxlet/issues/28). It is design input for
maintainers and subscription/network administrators, not an accepted ADR,
behavioral spec, deployment instruction, or enforcement claim. No approval,
resource provisioning, or live trial is recorded here.

## Existing proposal and verified constraints

At repository revision `2885a0599745dcc2755019a9f37217a4066d2140`, both the
[execution ADR](../adr/2026-12-09-maintenance-operator-execution.md) and
[state and identity ADR](../adr/2026-12-09-maintenance-state-and-identity.md)
remain **proposed**. The latter explicitly describes an Automation cloud job
using a public storage endpoint with identity-based access. It does not claim
private isolation. Merging [PR #27](https://github.com/microsoft/Tuxlet/pull/27)
did not accept those decisions.

Microsoft Learn documentation reviewed on 2026-12-14 establishes these
constraints, not successful operation of Tuxlet:

- [Automation Private Link limitations][automation-private-link] explicitly
  state that cloud jobs cannot access resources secured by private endpoints.
  Adding a private endpoint to the Automation account does not attach a cloud
  sandbox to the storage VNet.
- [Running Hybrid Worker runbooks][hybrid-execution] states that storage
  firewall restrictions block Automation cloud-runbook access, including when
  the trusted-Microsoft-services exception is enabled. Automation is not a
  supported trusted-service bypass for this path.
- [Hybrid Runbook Workers][hybrid-overview] execute on their host and can access
  private resources through its VNet. Extension-based workers are the supported
  platform; agent-based workers are retired. `GuestAndHybridManagement` service
  tags do not identify cloud-sandbox job execution.
- [Storage private endpoints][storage-private-endpoints] support the `table`
  subresource. A Blob private endpoint is not a Table endpoint. Creating a
  private endpoint alone does not close the public endpoint.
- [Storage firewall rules][storage-network-security] control the public
  data-plane endpoint independently of authorization. [Firewall limitations][storage-limitations]
  rule out using public IP rules to identify same-region Azure service traffic.
  Regional Azure IP allowlists are not an operator-specific boundary.

## Candidate paths

| Candidate | Network boundary | Decision consequence |
| --- | --- | --- |
| Cloud job to public Table endpoint | No established operator-specific network restriction | Preserves current proposal; requires an explicit exception and leaves #31 network enforcement unmet |
| Hybrid Worker to Table private endpoint | Private address and approved routing, with public storage access disabled | Recommended for review; adds a worker host, private DNS, network controls, cost and recovery ownership |
| Hybrid Worker through a Storage service endpoint | Selected worker subnet allowed by storage firewall; Table endpoint remains public-addressed | Feasible alternative documented by Azure; not private-endpoint isolation |

For the service-endpoint alternative, propose `publicNetworkAccess: Enabled`,
`networkAcls.defaultAction: Deny`, and only the approved worker subnet in virtual
network rules. Enable the region-appropriate Storage service endpoint on that
subnet. Do not combine these settings with the private-only candidate and assume
they describe the same boundary. An actual subnet/region choice remains pending.

## Recommended boundary for review

The proposed normal path is:
**operator process on a dedicated Hybrid Worker -> approved VNet route ->
Table private endpoint -> maintenance account's `runs` and `vmresults` tables**.
Use HTTPS on TCP 443 and the normal storage Table hostname, with Entra ID
authorization. For Azure public cloud, private DNS resolves
`<account>.table.core.windows.net` through
`privatelink.table.core.windows.net` to the endpoint's private IP. Do not use the
`privatelink` hostname directly in application configuration.

Proposed controls, subject to acceptance and a separately reviewed change:

- Place the worker in a dedicated operator subnet in the hosting subscription.
  Do not assign a public IP by default or reuse a developer VM or a VM that
  this operator can restart as its execution host. Review every worker in the
  selected worker group, because Automation dispatches to the group, not a
  particular machine.
- Create an approved private endpoint for the account's `table` subresource.
  Link the private DNS zone only to approved networks and review custom DNS
  forwarding. DNS configuration is routing support, not an access-control rule.
- Set storage `publicNetworkAccess: Disabled` and
  `networkAcls.defaultAction: Deny`. Propose `bypass: None`, with no IP,
  virtual-network, or resource-instance exceptions. Remove inherited bypasses
  and review every private endpoint connection; [documented exceptions can remain
  effective after public access is disabled][storage-limitations].
- Restrict endpoint reachability to approved worker and operational sources.
  Enable the applicable [private-endpoint subnet network policies][endpoint-policies]
  and use reviewed NSG/routing controls to deny other routed sources. Explicitly
  assess peering, VPN, ExpressRoute and default VNet rules; a private IP alone
  does not isolate the operator. Validate the effective rules rather than
  assuming a subnet or DNS-zone link excludes other networks.
- Do not give developer clients, managed guest VMs, a central publisher or
  deployment runners a steady-state Table data path. Resource deployment through
  Azure Resource Manager is distinct from inserting, reading or migrating Table
  rows. Any bootstrap data operation needs an approved in-boundary path.

The network boundary identifies approved hosts and routes, not a process or
identity. Other code on a permitted worker, or a compromised permitted host,
can reach the endpoint. Keep workers dedicated and retain independent
authentication and Table authorization. Subscription administrators can change
network controls; this is not protection against the subscription owner.

### Execution and identity compatibility gates

Hybrid execution is not a drop-in network setting. The owner must provide a
supported worker OS/extension, PowerShell 7.4 and required modules, scheduling
target, patching, health monitoring and recovery. Worker unavailability delays
maintenance; do not silently fall back to a cloud job.

The [Hybrid Worker identity guidance][hybrid-execution] says an Automation
account's user-assigned managed identity cannot be used on a Hybrid Worker.
It documents the Automation account's system-assigned identity, or a worker VM
identity subject to Automation-account identity configuration. Therefore, the
existing proposed operator UAMI cannot simply be assumed to work unchanged.
The identity selection and precedence need explicit review in
[#32](https://github.com/microsoft/Tuxlet/issues/32), without combining operator
and administrator identities.

Storage isolation does not make all operator traffic private. The worker also
needs reviewed connectivity for Automation job delivery/reporting, Azure
management APIs, DNS and the [plan trust proposal's public GitHub fetches](../adr/2026-12-09-maintenance-plan-trust.md).
Inventory actual destinations and extension/runtime dependencies before
restricting outbound traffic. An Automation private endpoint is a separate
choice, not a substitute for the Table endpoint. Coordinate worker packaging
and runbook distribution with [#30](https://github.com/microsoft/Tuxlet/issues/30).

## Operational access, failures and exceptions

Administrators need record reads under the existing proposal. Recommend a
controlled administrative execution host with an approved private route and
separate read permissions, rather than allowing administrator laptops or
arbitrary hosted shells. Support access remains explicit, time-bound and
revocable, with both network access and identity permission approved. No
standing developer or support path is proposed.

Routine recovery should repair DNS, routing, endpoint approval or worker health
without opening public storage access. Control-plane recovery can remain
available to authorized administrators: storage network rules protect data-plane
operations, not Azure Resource Manager operations. Portal or Storage Explorer
row reads still need a permitted data-plane path.

If coordination cannot be established, block new maintenance work and report
the failed stage in Automation job output. If access fails mid-run, existing
guest operations may continue; do not claim that a network block cancels them.
Report missing final records as missing. Suspend scheduling and reconcile
in-flight operations and lock state before resuming; network repair does not
resolve the recovery gaps already described in the state ADR.

Any public trial path, additional endpoint, temporary network rule or emergency
access needs an exception record **before use**: named approver, reason,
subscription/resource and caller scope, permitted operations, start and expiry,
responsible owner, revocation procedure and evidence of removal. No exception
has been approved. Do not automatically widen the firewall, enable Shared Key
or move operator credentials to another host to recover access.

## Approval and evidence still required

The Tuxlet dev team must record the execution/network choice and reconcile the
proposed ADRs before implementation. Any required pilot spec/plan/task changes
go through their own human review gates; this note does not modify them.
The existing shared-core exception also remains unresolved here.

Separately, a named human must authorize deployment and any live trial. Record
the approved design revision, subscription/resource scope, worker and operator
identity, administrative route, accountable operating owner, costs, permitted
test operations, disposable data, schedule state, stop conditions, cleanup and
exception expiry. These approvals are pending, not implied by this note.

After approval, attach separately linked implementation changes and a reviewed
live evidence record to #31. The following are proposed checks, **not results**:

- Capture the deployed revision, job execution target, effective public-access
  and firewall settings, bypasses, endpoint approvals, DNS answers, routes and
  relevant NSG policies. Record timestamps and sanitized correlation IDs.
- From the actual operator worker, show required `runs` coordination
  reads/inserts/conditional updates and `vmresults` reads/inserts over the
  approved Table route. Resource creation, TCP connectivity or an ARM query
  alone is insufficient.
- Independently test network denial with a dedicated, approved test principal
  authorized for a harmless Table read on disposable data. Keep that principal
  and operation constant across permitted and excluded test sources. Include
  a non-permitted routed VNet/subnet and an external public source. Do not copy
  operator managed-identity tokens or grant outsiders operator permissions.
- Correlate excluded-source failure with effective network policy and available
  service/network diagnostics. A generic 403, missing role, DNS failure or
  timeout alone is not proof of the intended network enforcement.
- Separately, from a permitted network, test the actual operator's intended
  per-table read/insert/update/delete boundaries and denied identities. These
  are identity/permission checks, not network-denial evidence. The feasibility
  of the proposed granular roles remains unproven here.
- Verify the approved administrative read path, temporary support revocation
  if exercised, fail-closed behavior on lost storage access, and restoration
  without a public fallback. Remove trial data, temporary roles and access
  paths; record cleanup and remaining resources without publishing secrets.

**Acceptance status:** this draft supplies a proposed boundary, constraints,
exceptions process and recovery considerations. Human acceptance is pending.
Accepted controls have not been implemented; no live allow/deny evidence exists
from this work. The implementation and validation criteria of #31 remain open.

[automation-private-link]: https://learn.microsoft.com/en-us/azure/automation/how-to/private-link-security#limitations
[hybrid-execution]: https://learn.microsoft.com/en-us/azure/automation/automation-hrw-run-runbooks
[hybrid-overview]: https://learn.microsoft.com/en-us/azure/automation/automation-hybrid-runbook-worker
[storage-private-endpoints]: https://learn.microsoft.com/en-us/azure/storage/common/storage-private-endpoints
[storage-network-security]: https://learn.microsoft.com/en-us/azure/storage/common/storage-network-security
[storage-limitations]: https://learn.microsoft.com/en-us/azure/storage/common/storage-network-security-limitations
[endpoint-policies]: https://learn.microsoft.com/en-us/azure/private-link/disable-private-endpoint-network-policy
