# Customer requirement coverage

This document maps customer outcomes to milestone scope and acceptance gates.
M1 demonstrates working baseline controls for a selected workflow. M2 extends
coverage and supplies the evidence required for production use. M3 preserves
those outcomes through migration and transition; M4 qualifies customer-owned
subscriptions and administrator capabilities.

**Next action:** the milestone engineering lead assigns accountable capability
engineers. They work with requirement owners to prepare the M1 behavioral specs,
identify contributing components and services, and define acceptance evidence.
Resolve only the decisions that block the selected scope.

Outcome names and descriptions are generalized; they do not reproduce the
source requirements in full.

## How to read the map

The milestone sequence is:

- **M1 - Workflow proof:** demonstrate selected developer and operator journeys
  under controlled conditions, with working baseline controls and evidence
  for the acceptance gates below.
- **M2 - Release qualification:** qualify the supported experience for its
  initial operating environment, extending M1 evidence to release coverage
  and production conditions.
- **M3 - Migration and transition:** move existing environments safely and
  complete the handoff from the superseded management path.
- **M4 - Customer-subscription qualification:** qualify customer-owned
  subscriptions and customer-administrator capabilities.

Each cell describes planned scope, not completed work:

- **Proof:** selected evidence that reduces uncertainty; not full acceptance.
- **Partial:** a defined portion of the outcome, with remaining scope elsewhere.
- **Target:** intended acceptance for the stated operating environment,
  subject to an approved spec and evidence.
- **Decision:** placement or acceptance scope remains unresolved.
- **Research / Conditional:** investigation only, or scope included only after
  an explicit selection and qualification.
- **--:** no separate capability increment proposed in that milestone.

Use this map for milestone coverage and the source requirements for complete
customer outcomes. Support claims apply to the configurations, environments
and features explicitly qualified by the relevant specs and acceptance evidence.

Evaluate these related outcomes separately:

- **Readiness:** administrator onboarding and migration preflight each need
  their own acceptance evidence.
- **Persistence:** verify both setup recovery and continuity of running
  developer or agent work.
- **Responsibility:** verify current resource attribution and historical
  ownership resolution.

Existing services can satisfy these outcomes when they meet the requirements.
Networking controls for the headless workflow remain required regardless of
the scope of optional graphical features.

## Milestone coverage

| Customer outcome | M1 | M2 | M3 | M4 | Remaining scope or decision |
| --- | --- | --- | --- | --- | --- |
| Full Linux development VMs | Proof: create, configure, connect and delete one full VM. | Target: supported headless workflow. | Target: usable VMs under one manager. | Target: customer-subscription workflow. | Supported OS/client combinations. |
| Customer-owned subscriptions | Proof: separated administrator, developer and operator roles. | -- | -- | Target: customer-owned resources, quota and charges. | Supported deployment shapes. |
| Administrator onboarding and preflight | Partial: identity, permission and asset checks. | Partial: released-configuration readiness. | Partial: migration readiness. | Target: onboarding, actionable preflight and rerunnable results. | Full customer-admin readiness checks. |
| Approved images and recipes | Proof: one versioned recipe, approved assets, trust checks and customization. | Target: trusted distribution and updates for supported recipes. | Partial: configuration/dependency mapping. | Target: customer asset-access boundaries. | Provenance, revocation and extension scope. |
| OS and kernel compatibility | Proof: one approved image/kernel pair. | Partial: supported OS/kernel baseline. | Target: preserve or resolve compatibility. | Partial: qualify selected combinations. | Additional distributions, custom kernels and virtualization. |
| CLI and editor experience | Proof: create/status/logs/connect/delete; stable automation output. | Target: agreed operations and client compatibility. | Partial: migration guidance/access validation. | Partial: customer-admin workflows. | Complete release operation set. |
| Headless authentication | Research: supported flows; authenticate the proof. | Target: attributable, revocable access to declared services. | Target: preserve authentication. | Target: customer identity boundaries. | Credential lifetime, revocation and clean-environment acceptance. |
| Access to approved private resources | Research: networking/compliance dependencies. | Target: headless access to declared private resources. | Target: preserve access. | Target: customer network/compliance boundaries. | Supported integrations and dependency commitments. |
| Private ingress and controlled forwarding | Proof: SSH/editor access; no public IP by default. | Target: ingress, forwarding controls and diagnostics. | Target: preserve access; remove obsolete paths. | Target: customer exposure controls. | Allowed forwarding and exposure policy. |
| Compute and storage choice | Proof: one approved compute/disk configuration. | Partial: supported baseline and policy checks. | Partial: capacity/data-protection planning. | Partial: customer quota and size/storage controls. | Pooled allocation, specialized hardware and raw devices. |
| Persistent developer and agent work | Related proof: setup survives client exit. | Target: detached work survives; legitimate activity prevents inappropriate reclamation. | Target: interruption/recovery safeguards. | Target: customer activity policy. | Supported activity and recovery cases. |
| Lease and lifecycle controls | Proof: selected operations, independent maintenance and cleanup. | Target: self-service operations, warnings, exceptions and explicit data consequences. | Target: recovery limits and single lifecycle owner. | Target: customer lease/lifecycle policy. | Remaining recovery, resize, rebuild, hibernation and data-protection operations. |
| Background-service responsibilities | Target: owners, boundaries, health signals and tested proof-function recovery. | Target: all required released functions. | Target: continuity after transition. | Target: customer operating responsibilities. | Disposition of remaining background functions. |
| Reliability and diagnostics | Target: real repeatable checks, recoverable/redacted logs, temporary access and visible collection failures. | Target: ongoing canary, release diagnostics and reliability evidence. | Target: migration monitoring/recovery/handoff. | Target: customer diagnostic boundaries. | Release objectives and evidence period. |
| Security and artifact trust | Target: reviewed/tested proof permissions, asset trust, revocation and safe diagnostics. | Target: release-wide baseline, trusted updates/rollback and protective controls. | Target: preserve controls; remove obsolete access. | Target: customer security qualification. | Release update, rollback and mitigation coverage. |
| Pilot and migration continuity | Partial: acceptance, recovery and transition boundaries. | Target: controlled pilot and release decision. | Target: phased migration, continuity/recovery and handoff. | Target: customer pilot and voluntary moves. | Pilot placement, hosted scope and exception duration. |
| Administrator policy and budget controls | Target: proof permissions, test limits and cleanup. | Partial: released-environment policy/cost controls. | Target: policy and cost ownership preserved. | Target: customer allocation, budgets, lifecycle and audit. | Release minimum versus customer self-service. |
| Optional graphical and preview workflows | Preserve headless independence. | Decision. | -- | Decision. | Unscheduled; optional GUI/preview scope. |
| Additional processor architectures | Decision: placement and qualification prerequisites. | Conditional: selected/qualified architectures only. | Preserve the selected baseline. | Conditional: selected/qualified architectures only. | Release inclusion and supported combinations. |
| External-organization identities | -- | -- | -- | Decision: separate from subscription ownership. | Unscheduled; sponsorship, access, revocation and offboarding. |
| Contributions and extensions | Partial: repository/reuse decisions and contribution owners. | Partial: shipped-component maintainership/release controls. | Preserve ownership through handoff. | Partial: customer-extension boundaries. | Broader extension model. |
| Accelerator compute | -- | -- | -- | -- | Evaluation only: demand, cost, security and supportability. |
| Additional transports and clients | -- | -- | -- | -- | Evaluation only: validated scenario, owner and measurable benefit. |
| Attributable ownership and temporary access history | Target: identity/cost attribution before use; proof-operation and grant history. | Target: history and access-revocation checks for released operations. | Target: event-time attribution preserved. | Target: customer administration and temporary access. | Lending/borrowing scope and authorization rules. |
| Incident responsibility and escalation | Target: controlled-event resolution and escalation. | Target: released-state and signal-integration qualification. | Target: delayed signals and ownership changes. | Target: customer routing and temporary-access cases. | Supported integrations and routing-state coverage. |

## Decisions and the work they block

Requirement owners and the milestone engineering lead resolve each decision
before approving or executing the affected scope. Unrelated capability specs
can proceed independently; later capabilities do not block the M1 workflow
unless a concrete dependency is identified.

| Decision | Affected work | Decision point | Responsible roles |
| --- | --- | --- | --- |
| Representative recipe, proof configuration, permissions and component interfaces | M1 specs and implementation that depend on those choices. | Before approval of the affected spec and dependent build work. | Milestone lead, capability engineer and affected requirement/control owners. |
| Gate checks, acceptance measures, evidence and reviewers | The applicable proof or release gate. | Define criteria before approving the affected spec; obtain required permissions and reviews before live execution or data collection. | Capability engineer, milestone lead and affected gate reviewers. |
| Release operation set, OS/kernel and hardware coverage, persistent-work safeguards and excluded deployment shapes | M2 release planning and affected M2 specs. | Placement at M1 exit; exact behavior before approval of dependent M2 specs. | Milestone lead and requirement owners, with capability engineers. |
| Customer deployment, administration and policy scope | Affected M4 specs and qualification; any earlier architectural dependency. | Placement at M1 exit; settle an earlier dependency before its affected design/build work. | Requirement owners, milestone lead and affected capability/control owners. |
| Optional capabilities and evaluation-only features | Only the capability being considered and demonstrated dependencies. | Before committing delivery scope; no implied milestone commitment. | Requirement owners and the responsible engineering lead. |

Do not silently remove an unresolved source outcome or describe it as delivered.
Record an approved scope change, an explicit deferral, or a pending decision.

## Acceptance and release gates

### Establish working gates in M1

M1 establishes and demonstrates the baseline controls for the selected workflow.
An architecture diagram, checklist or planned test does not satisfy a gate that
requires working behavior. Implement the applicable control, exercise its
success and failure cases, and retain reviewable evidence.

M2 extends those controls to the supported release scope and supplies the
production evidence that a controlled proof cannot establish. It is not the
first time security, privacy, diagnostics or accountability are tested.

### M1 commitments to reconcile with the roadmap

The following are substantive M1 acceptance additions or clarifications, not
editorial changes to PR #11:

- Working privacy and retention controls for proof data, verified before M1 exit.
- Controlled-event responsibility resolution and incident escalation, beyond
  resource attribution and diagnostic access.
- A pre-create estimate, actual proof-resource cost measurement, and enforcement
  of approved test limits.
- Explicit proof-stage acceptance checks for asset trust, measurement,
  accessibility and operating recovery.

The milestone engineering lead reviews feasibility and dependencies with the
affected owners before these criteria become the accepted M1 baseline.
Reconcile each item with the corresponding milestone exit criteria in the
same reviewed change. Do not infer that the existing roadmap already includes
these commitments.

### Gate evidence by milestone

| Gate | Required at M1 exit | Additional evidence required in M2 |
| --- | --- | --- |
| Workflow correctness and recovery | Two controlled real runs from recorded inputs; successful provisioning and access; inspectable setup failure; client-disconnection recovery; no duplicate resources or unsafe action replay; reconciled cleanup. | Qualification across the supported recipe, client and operation set; recovery for the additional released lifecycle paths. |
| Identity, networking and artifact trust | Review the proof's trust boundaries before live execution. Demonstrate scoped permissions, denied unauthorized actions, no public IP by default, working asset-trust checks, and support-grant expiry and revocation. | Complete release-scope security review and qualify supported identity integrations, distribution, updates, rollback and mitigation paths. Controls needed for additional released capabilities must be operating before use. |
| Privacy and diagnostic access | Approve the proof's collection purpose, fields, access and retention before collection. Verify redaction, authorized access, denied access and retention enforcement for collected data. | Review additional released data flows and notices; qualify retention, access and privacy behavior across supported release configurations. |
| Reliability and measurement | Agree measurable acceptance criteria and define release reliability objectives and their measurement. Exercise a repeatable real end-to-end check, interruption and dependency-failure cases, and visible collection failure. Capture results without success-shaped fallbacks. | Run an ongoing canary and collect pilot-duration and broader-coverage evidence against the agreed release objectives. Do not infer sustained reliability from two proof runs. |
| Support and incident accountability | Record responsible identities and cost ownership before use. Retain proof-operation history. Use controlled events to demonstrate diagnostic correlation, responsibility resolution, escalation and the support recovery procedure. | Qualify all supported operation states, signal integrations and the operational support path, including applicable delayed-event and access-change cases. |
| Performance and cost | Measure proof-stage timings, show the estimate for the selected configuration before creation, record actual resource cost, enforce test limits, and demonstrate cleanup. | Validate representative release workloads, capacity and cost reporting. Supply estimates for additional released cost-changing operations and assess performance against agreed targets. |
| Maintainability and operation | CI exercises the proof's contracts and critical flows. Name component and operating owners; test an independent maintenance action and document recovery and cleanup. | Extend automated coverage and operating procedures to the release matrix, packaging, distribution and lifecycle-policy baseline. |
| Accessibility and usability | Exercise the selected CLI and editor journey with keyboard access, clear errors and a complete headless path. Record accessibility issues against explicit proof acceptance criteria. | Complete the accessibility and globalization qualification applicable to supported release clients and platforms. |

M1 gate evidence is scoped to the proof environment and supported proof actions.
It does not establish full acceptance of every customer requirement. In
particular, demonstrating control-plane access does not deliver every
headless-authentication integration, and durable setup does not prove
persistence of running developer or agent work. Those capability increments
remain in their mapped milestones.

### Qualify production use in M2

The additional M2 gates are release-wide compatibility and operation coverage,
completed identity and private-resource integrations, ongoing operational
evidence, pilot acceptance, and the production release decision. A pilot does
not authorize broader rollout. State the audience and supported configuration
for every decision, and satisfy any broad-rollout conditions before expansion.

Capability specs define the exact behavior, failure cases and evidence for each
gate. Targets and thresholds require explicit agreement; this map creates no
numerical performance, reliability or cost promises.

The milestone engineering lead coordinates gate evidence. Capability engineers
produce it; the affected requirement, security, privacy, accessibility and
operating owners review their applicable criteria. Identify the milestone
acceptance authority and gate reviewers before execution. A failed gate blocks
milestone acceptance unless that authority and the affected control owner
explicitly approve a permissible, bounded exception with an owner and expiry.
Repository review does not waive mandatory controls or authorize cloud actions.

### Preserve gates through M3 and M4

Migration acceptance must demonstrate that required outcomes remain supported
without depending on the superseded management path. It does not imply that
later customer-subscription capabilities are already delivered.

M4 requalifies the relevant controls across customer-subscription boundaries
and administrator policies. M1 or M2 evidence cannot substitute for checks
specific to that new operating environment.

## From milestone scope to implementation

This map establishes which customer outcomes each milestone must demonstrate.
The next step is to translate those portions into reviewed behavioral specs,
connect them to the architecture and design, and break the approved work into
implementation slices.

1. **Assign end-to-end ownership.** The milestone engineering lead names one
   accountable capability engineer for each outcome or coherent group of
   outcomes. That engineer coordinates contributing component and service
   owners, dependencies, and acceptance evidence; they need not implement
   every part themselves.
2. **Specify observable behavior.** Use `design-to-spec` with the requirement
   owners to define the selected milestone behavior, failure cases, boundaries,
   and acceptance scenarios. Link the spec to the relevant coverage rows and
   milestone gates. Resolve scope questions before approving dependent work.
3. **Map behavior to architecture and design.** Reuse applicable designs and
   accepted decisions. Identify the components or services responsible for
   each behavior, their interfaces, trust and data boundaries, dependencies,
   and failure handling. Record durable architectural choices in ADRs when
   warranted. Specifications and design can inform each other; a design choice
   that changes a customer commitment must return to the requirement owners.
4. **Create bounded implementation work.** Use `spec-to-work` on approved specs.
   Link each slice to the behavior it delivers, relevant design decisions,
   affected components, dependencies, and completion evidence. Publish and
   start the selected work only after authorization.
5. **Accept the integrated outcome.** Component owners provide their evidence;
   the accountable capability engineer coordinates checks of the behavior
   across component and service boundaries, including relevant failure cases.
   The milestone acceptance authority evaluates that evidence against the
   agreed scope and gates.

The relationships are many-to-many: one customer requirement may span several
specs, components, services, work items and milestones; one component may support
several requirements. Do not force one spec or one work item per requirement.
Completing an individual component does not establish that the customer outcome
or milestone portion is satisfied.

For example, recovering setup status from another client could involve client
behavior, durable operation state, execution and diagnostics. This illustrates
the need for integrated acceptance; it does not select a service topology.

Keep the traceable links in the artifacts that own the detail: this map links
milestone scope to specs; specs cite source behavior and applicable decisions;
designs and implementation work link back to those specs; PRs and acceptance
records provide evidence. Use descriptive headings and links, not a second set
of requirement IDs or a duplicate implementation tracker.

## Ownership and maintenance

**Customer and requirement owners** confirm intent, priorities, sequencing
tradeoffs and changes to customer commitments.

**The milestone engineering lead** coordinates this map, resolves cross-capability
dependencies, and identifies the accountable engineer and contributing owners
for each capability.

**Capability engineers** prepare behavioral specs with requirement owners and
coordinate design, cross-component delivery and integrated acceptance evidence.
Component and service owners deliver their assigned portions. Reviewers with
affected security, operations or other responsibilities participate where needed.

Link each covered portion to its descriptive spec heading
and the relevant milestone section. Keep one coverage map rather than copies in
every milestone. Reconcile this map when approved scope changes; keep live
execution status in work items.

Use the existing behavioral-specification workflow and implementation-plan
conventions. Link the roadmap, milestone criteria and specs when integrating
this map into the repository.

## Decision and evidence references

Roadmap baseline: PR #11, commit
`37c57406bb705f5ace42085f5483d57c256b1666`.

The reviewed pull request merged into the default branch records approval of
this map's scope and sequencing; working-branch commits do not. Capability specs
retain their own approval requirements. Milestone acceptance records link the
actual gate evidence and decision; neither merging this document nor merging
product code is evidence that a milestone has passed.
