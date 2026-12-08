# Customer requirement coverage

This document proposes customer-outcome coverage, milestone scope and acceptance
gates. Merging it publishes the proposal; it does not approve the affected
milestone commitments. Those commitments remain pending an explicit
reconciliation decision updating the relevant milestone exit criteria.

M1 demonstrates working baseline controls for a selected workflow. M2 extends
coverage and supplies the evidence required for production use. M3 preserves
those outcomes through migration and transition; M4 qualifies customer-owned
subscriptions and administrator capabilities.

**Next action:** the milestone engineering lead assigns accountable capability
engineers. They work with requirement owners to prepare the M1 behavioral specs,
identify contributing components and services, and define acceptance evidence.
Resolve only the decisions that block the selected scope.

The `CR-01` through `CR-25` labels identify the generalized customer outcomes
in this map. Reference a row by its identifier, descriptive name and direct
link, for example [CR-01 - Full Linux development VMs](#cr-01).

## How to read the map

The milestone sequence is:

- **M1 - Selected workflow validation:** demonstrate selected developer and
  operator journeys under controlled conditions, with working baseline controls
  and evidence for the acceptance gates below.
- **M2 - Release qualification:** qualify the supported experience for its
  initial operating environment, extending M1 evidence to release coverage
  and production conditions.
- **M3 - Migration and transition:** move existing environments safely and
  complete the handoff from the superseded management path.
- **M4 - Customer-subscription qualification:** qualify customer-owned
  subscriptions and customer-administrator capabilities.

Each cell describes proposed milestone behavior, not completed work. Acceptance
requires an approved spec and evidence for the stated scope and operating
environment. M1 validates the selected workflow under controlled conditions;
M2 qualifies the supported release scope for production use.

The following markers identify limits or unresolved scope:

- **Partial:** a defined portion of the outcome, with remaining scope elsewhere.
- **Decision:** placement or acceptance scope remains unresolved.
- **Research / Conditional:** investigation only, or scope included only after
  an explicit selection and qualification.
- **--:** no separate capability increment proposed in that milestone.

Use this map for proposed milestone coverage; behavioral specs define the
detailed customer outcomes. Support claims apply to the configurations, environments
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
| <a id="cr-01"></a>CR-01 - Full Linux development VMs | Create, configure, connect and delete one full VM in the selected M1 configuration. | Qualify the supported headless workflow for production use. | Keep VMs usable under one manager. | Qualify the customer-subscription workflow. | Supported OS/client combinations. |
| <a id="cr-02"></a>CR-02 - Customer-owned subscriptions | Demonstrate separated administrator, developer and operator roles in the selected M1 workflow. | -- | -- | Qualify customer-owned resources, quota and charges. | Supported deployment shapes. |
| <a id="cr-03"></a>CR-03 - Administrator onboarding and preflight | Partial: identity, permission and asset checks. | Partial: released-configuration readiness. | Partial: migration readiness. | Qualify onboarding, actionable preflight and rerunnable results. | Full customer-admin readiness checks. |
| <a id="cr-04"></a>CR-04 - Approved images and recipes | Validate one versioned recipe, approved assets, trust checks and customization. | Qualify trusted distribution and updates for supported recipes. | Partial: configuration/dependency mapping. | Enforce customer asset-access boundaries. | Provenance, revocation and extension scope. |
| <a id="cr-05"></a>CR-05 - OS and kernel compatibility | Validate one approved image/kernel pair. | Partial: supported OS/kernel baseline. | Preserve or resolve compatibility. | Partial: qualify selected combinations. | Additional distributions, custom kernels and virtualization. |
| <a id="cr-06"></a>CR-06 - CLI and editor experience | Validate create/status/logs/connect/delete and stable automation output for the selected M1 workflow. | Qualify agreed operations and client compatibility. | Partial: migration guidance/access validation. | Partial: customer-admin workflows. | Complete release operation set. |
| <a id="cr-07"></a>CR-07 - Headless authentication | Authenticate the selected M1 workflow; research supported authentication flows. | Qualify attributable, revocable access to declared services. | Preserve authentication. | Enforce customer identity boundaries. | Credential lifetime, revocation and clean-environment acceptance. |
| <a id="cr-08"></a>CR-08 - Access to approved private resources | Research: networking/compliance dependencies. | Qualify headless access to declared private resources. | Preserve access. | Enforce customer network/compliance boundaries. | Supported integrations and dependency commitments. |
| <a id="cr-09"></a>CR-09 - Private ingress and controlled forwarding | Validate SSH/editor access with no public IP by default. | Qualify ingress, forwarding controls and diagnostics. | Preserve access; remove obsolete paths. | Enforce customer exposure controls. | Allowed forwarding and exposure policy. |
| <a id="cr-10"></a>CR-10 - Compute and storage choice | Validate one approved compute/disk configuration. | Partial: supported baseline and policy checks. | Partial: capacity/data-protection planning. | Partial: customer quota and size/storage controls. | Pooled allocation, specialized hardware and raw devices. |
| <a id="cr-11"></a>CR-11 - Persistent developer and agent work | Validate that setup survives client exit; this does not establish persistence of running developer or agent work. | Verify that detached work survives and legitimate activity prevents inappropriate reclamation. | Qualify interruption/recovery safeguards. | Enforce customer activity policy. | Supported activity and recovery cases. |
| <a id="cr-12"></a>CR-12 - Lease and lifecycle controls | Validate selected operations, independent maintenance and cleanup. | Qualify self-service operations, warnings, exceptions and explicit data consequences. | Enforce recovery limits and a single lifecycle owner. | Enforce customer lease/lifecycle policy. | Remaining recovery, resize, rebuild, hibernation and data-protection operations. |
| <a id="cr-13"></a>CR-13 - Background-service responsibilities | Name owners, define boundaries and health signals, and test recovery of functions used by the selected M1 workflow. | Qualify all required released functions. | Preserve continuity after transition. | Define customer operating responsibilities. | Disposition of remaining background functions. |
| <a id="cr-14"></a>CR-14 - Reliability and diagnostics | Run real repeatable checks; provide recoverable/redacted logs, temporary access and visible collection failures. | Run an ongoing canary and collect release diagnostics and reliability evidence. | Qualify migration monitoring/recovery/handoff. | Enforce customer diagnostic boundaries. | Release objectives and evidence period. |
| <a id="cr-15"></a>CR-15 - Security and artifact trust | Review and test permissions, asset trust, revocation and safe diagnostics for the selected M1 workflow. | Qualify the release-wide baseline, trusted updates/rollback and protective controls. | Preserve controls; remove obsolete access. | Complete customer security qualification. | Release update, rollback and mitigation coverage. |
| <a id="cr-16"></a>CR-16 - Pilot and migration continuity | Partial: acceptance, recovery and transition boundaries. | Run a controlled pilot and record the release decision. | Qualify phased migration, continuity/recovery and handoff. | Qualify the customer pilot and voluntary moves. | Pilot placement, hosted scope and exception duration. |
| <a id="cr-17"></a>CR-17 - Administrator policy and budget controls | Validate permissions, test limits and cleanup for the selected M1 workflow. | Partial: released-environment policy/cost controls. | Preserve policy and cost ownership. | Qualify customer allocation, budgets, lifecycle and audit. | Release minimum versus customer self-service. |
| <a id="cr-18"></a>CR-18 - Optional graphical and preview workflows | Preserve headless independence. | Decision. | -- | Decision. | Unscheduled; optional GUI/preview scope. |
| <a id="cr-19"></a>CR-19 - Additional processor architectures | Decision: placement and qualification prerequisites. | Conditional: selected/qualified architectures only. | Preserve the selected baseline. | Conditional: selected/qualified architectures only. | Release inclusion and supported combinations. |
| <a id="cr-20"></a>CR-20 - External-organization identities | -- | -- | -- | Decision: separate from subscription ownership. | Unscheduled; sponsorship, access, revocation and offboarding. |
| <a id="cr-21"></a>CR-21 - Contributions and extensions | Partial: repository/reuse decisions and contribution owners. | Partial: shipped-component maintainership/release controls. | Preserve ownership through handoff. | Partial: customer-extension boundaries. | Broader extension model. |
| <a id="cr-22"></a>CR-22 - Accelerator compute | -- | -- | -- | -- | Evaluation only: demand, cost, security and supportability. |
| <a id="cr-23"></a>CR-23 - Additional transports and clients | -- | -- | -- | -- | Evaluation only: validated scenario, owner and measurable benefit. |
| <a id="cr-24"></a>CR-24 - Attributable ownership and temporary access history | Record identity/cost attribution before use and retain operation and grant history for the selected M1 workflow. | Verify history and access revocation for released operations. | Preserve event-time attribution. | Qualify customer administration and temporary access. | Lending/borrowing scope and authorization rules. |
| <a id="cr-25"></a>CR-25 - Incident responsibility and escalation | Demonstrate controlled-event resolution and escalation. | Qualify released states and signal integrations. | Qualify delayed signals and ownership changes. | Qualify customer routing and temporary-access cases. | Supported integrations and routing-state coverage. |

## Decisions and the work they block

Requirement owners and the milestone engineering lead resolve each decision
before approving or executing the affected scope. Unrelated capability specs
can proceed independently; later capabilities do not block the M1 workflow
unless a concrete dependency is identified.

| Decision | Affected work | Decision point | Responsible roles |
| --- | --- | --- | --- |
| Representative recipe, M1 configuration, permissions and component interfaces | M1 specs and implementation that depend on those choices. | Before approval of the affected spec and dependent build work. | Milestone lead, capability engineer and affected requirement/control owners. |
| Gate checks, acceptance measures, evidence and reviewers | The applicable M1 or release gate. | Define criteria before approving the affected spec; obtain required permissions and reviews before live execution or data collection. | Capability engineer, milestone lead and affected gate reviewers. |
| Release operation set, OS/kernel and hardware coverage, persistent-work safeguards and excluded deployment shapes | M2 release planning and affected M2 specs. | Placement at M1 exit; exact behavior before approval of dependent M2 specs. | Milestone lead and requirement owners, with capability engineers. |
| Customer deployment, administration and policy scope | Affected M4 specs and qualification; any earlier architectural dependency. | Placement at M1 exit; settle an earlier dependency before its affected design/build work. | Requirement owners, milestone lead and affected capability/control owners. |
| Optional capabilities and evaluation-only features | Only the capability being considered and demonstrated dependencies. | Before committing delivery scope; no implied milestone commitment. | Requirement owners and the responsible engineering lead. |

Do not silently remove an unresolved customer outcome or describe it as delivered.
Record an approved scope change, an explicit deferral, or a pending decision.

## Acceptance and release gates

### Establish working gates in M1

M1 establishes and demonstrates the baseline controls for the selected workflow.
An architecture diagram, checklist or planned test does not satisfy a gate that
requires working behavior. Implement the applicable control, exercise its
success and failure cases, and retain reviewable evidence.

M2 extends those controls to the supported release scope and supplies the
production evidence that controlled M1 validation cannot establish. It is not the
first time security, privacy, diagnostics or accountability are tested.

### M1 commitments to reconcile with the roadmap

The following are substantive M1 acceptance additions or clarifications, not
editorial changes to PR #11:

- Working privacy and retention controls for data collected in M1, verified
  before M1 exit.
- Controlled-event responsibility resolution and incident escalation, beyond
  resource attribution and diagnostic access.
- A pre-create estimate, actual M1 resource cost measurement, and enforcement
  of approved test limits.
- Explicit M1 acceptance checks for asset trust, measurement,
  accessibility and operating recovery.

These additions remain proposed, not accepted M1 commitments. The milestone
engineering lead reviews feasibility and dependencies with the affected owners
and obtains an explicit reconciliation decision updating the corresponding
milestone exit criteria before the affected scope is accepted or dependent
implementation begins. That decision can be made in a separate reviewed change;
it is not a prerequisite for publishing this proposal. Record its link under
[Decision and evidence references](#decision-and-evidence-references) and update
this map to reflect the decision. Do not infer that the existing roadmap already
includes these commitments.

### Gate evidence by milestone

| Gate | Required at M1 exit | Additional evidence required in M2 |
| --- | --- | --- |
| Workflow correctness and recovery | Two controlled real runs from recorded inputs; successful provisioning and access; inspectable setup failure; client-disconnection recovery; no duplicate resources or unsafe action replay; reconciled cleanup. | Qualification across the supported recipe, client and operation set; recovery for the additional released lifecycle paths. |
| Identity, networking and artifact trust | Review the selected M1 workflow's trust boundaries before live execution. Demonstrate scoped permissions, denied unauthorized actions, no public IP by default, working asset-trust checks, and support-grant expiry and revocation. | Complete release-scope security review and qualify supported identity integrations, distribution, updates, rollback and mitigation paths. Controls needed for additional released capabilities must be operating before use. |
| Privacy and diagnostic access | Approve the collection purpose, fields, access and retention for M1 data before collection. Verify redaction, authorized access, denied access and retention enforcement for collected data. | Review additional released data flows and notices; qualify retention, access and privacy behavior across supported release configurations. |
| Reliability and measurement | Agree measurable acceptance criteria and define release reliability objectives and their measurement. Exercise a repeatable real end-to-end check, interruption and dependency-failure cases, and visible collection failure. Capture results without success-shaped fallbacks. | Run an ongoing canary and collect pilot-duration and broader-coverage evidence against the agreed release objectives. Do not infer sustained reliability from two controlled M1 runs. |
| Support and incident accountability | Record responsible identities and cost ownership before use. Retain operation history for the selected M1 workflow. Use controlled events to demonstrate diagnostic correlation, responsibility resolution, escalation and the support recovery procedure. | Qualify all supported operation states, signal integrations and the operational support path, including applicable delayed-event and access-change cases. |
| Performance and cost | Measure M1 workflow timings, show the estimate for the selected configuration before creation, record actual resource cost, enforce test limits, and demonstrate cleanup. | Validate representative release workloads, capacity and cost reporting. Supply estimates for additional released cost-changing operations and assess performance against agreed targets. |
| Maintainability and operation | CI exercises the selected M1 workflow's contracts and critical flows. Name component and operating owners; test an independent maintenance action and document recovery and cleanup. | Extend automated coverage and operating procedures to the release matrix, packaging, distribution and lifecycle-policy baseline. |
| Accessibility and usability | Exercise the selected CLI and editor journey with keyboard access, clear errors and a complete headless path. Record accessibility issues against explicit M1 acceptance criteria. | Complete the accessibility and globalization qualification applicable to supported release clients and platforms. |

M1 gate evidence is scoped to the selected M1 environment and supported M1 actions.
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

This map proposes which customer outcomes each milestone should demonstrate.
The next step is to translate those portions into reviewed behavioral specs,
connect them to the architecture and design, and break the approved work into
implementation slices.

For the Milestone 1 In-sub Service (maintenance operator) only, follow the
[Spec Kit pilot](../../specs/README.md) workflow instead of using `design-to-spec`
and `spec-to-work` in steps 2 and 4 below. Retain its authoritative
`specs/NNN-<name>/` artifacts and human review gates. Its `tasks.md` owns task
breakdown and status; track each user story or phase with one `spec-work` Issue
linking to its `tasks.md` section, without mirroring individual tasks. Do not
create a parallel spec or tracker. All other capabilities use the workflow below.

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
milestone scope to specs; specs cite the covered behavior and applicable decisions;
designs and implementation work link back to those specs; PRs and acceptance
records provide evidence. Use the customer-outcome identifiers, descriptive
headings and direct links; do not invent a second set of requirement IDs or a
duplicate implementation tracker. Keep identifiers and row anchors
stable when rows move; do not renumber or reuse them.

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

**Reconciliation decision: pending.** The milestone engineering lead and affected
owners must reconcile the proposed commitments with the relevant milestone exit
criteria before accepting the affected scope. Record the eventual decision link
here, including the updated criteria and any approved changes or deferrals. No
reconciliation decision is recorded by this proposal.

Merging this document publishes the proposal for review and planning; it does
not approve unreconciled scope or sequencing. Capability specs retain their own
approval requirements. Milestone acceptance records link the actual gate
evidence and decision; neither merging this document nor merging product code
is evidence that a milestone has passed.
