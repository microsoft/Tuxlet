# Tuxlet

Tuxlet is an open-source project for orchestrating Linux developer environments
on Azure. The proposed developer experience combines a command-line interface
with a VS Code extension to create, connect to, and manage development VMs.

## Current status

Tuxlet is in the design and exploration stage. This repository contains
architecture proposals, architectural decision records (ADRs), and runnable
client mocks, not a production-ready VM orchestration service. The mocks use
simulated data and do not provision Azure resources.

The [M1 maintenance operator](src/insub-maintenance/README.md) is available for an
initial integration trial. It maintains existing VMs; it does not provision them.
Its Azure behavior and full M1 acceptance remain unproven.

The [roadmap proposal in PR #11](https://github.com/microsoft/Tuxlet/pull/11)
describes a staged delivery approach and milestone acceptance criteria. It is
under review.
Read each design and ADR's status before treating it as an accepted decision.

## Start here

- **Understand the proposed system:** read the
  [architecture overview](docs/internal/tuxlet-architecture.md) and
  [client architecture design](docs/internal/tuxlet-client-architecture-design.md).
- **Explore the developer experience:** choose a [demo](demos/README.md).
  Each demo has its own setup and run instructions; there is no product-wide
  installation procedure yet.
- **Build the CLI:** the product `tux` CLI lives in [src/crates/tux](src/crates/tux/README.md).
  From the repository root, run `cargo test --workspace --locked`.
- **Define behavior for implementation:** follow the
  [behavioral specification workflow](docs/specs/README.md).
- **Contribute:** start with [CONTRIBUTING.md](CONTRIBUTING.md).

## From customer needs to engineering work

Customer requirements describe the problem and intended outcomes. The roadmap
places that work in milestones; approved specs define the observable behavior
and acceptance scenarios engineers implement.

1. Customer and requirement owners confirm the outcome, priority, milestone
   scope, and any changes to customer commitments.
2. The responsible engineers work with those owners to draft capability-sized
   specs using `design-to-spec`, drawing on the source requirements, milestone
   scope, and applicable decisions. Open questions remain explicit.
3. Humans review and approve the specs. Use `spec-to-work` to draft implementation
   slices and dependency-linked Issue drafts from the approved scope.
4. After authorization, publish the work items and implement the selected work.
   PRs link to the relevant spec requirements and provide completion evidence.

**M1 workflow experiments:** during Milestone 1 (M1), engineers will trial
alternative spec-driven development (SDD) frameworks alongside the current
workflow. Findings will inform proposed workflow changes for review. The first
trial applies [GitHub Spec Kit](https://github.com/github/spec-kit) to the M1
In-sub Service only; see the
[pilot scope](.github/copilot-instructions.md#spec-kit-pilot-milestone-1-in-sub-service-only)
and its [constitution](.specify/memory/constitution.md).

Keep requirements and decisions distinct from implementation choices. Record
durable architectural choices in [ADRs](docs/adr/README.md); use
[implementation plans](docs/internal/plans/README.md) when sequencing or rollout
needs a separate document. GitHub Issues track execution.

The [spec workflow](docs/specs/README.md) defines the templates, source
traceability, approval, and maintenance rules. AI can help draft and maintain
these artifacts; drafting does not approve scope or authorize implementation.

## Publication and security

Keep all committed content public-ready, including content under `docs/internal`.
Do not copy confidential customer documents or proprietary details into this
repository. Specs must describe the approved behavior without requiring readers
to access confidential source material.

Follow [CONTRIBUTING.md](CONTRIBUTING.md) for contribution requirements and
[SECURITY.md](SECURITY.md) for vulnerability reporting. Do not report
vulnerabilities through public GitHub Issues.

## License

Tuxlet is licensed under the [MIT License](LICENSE).
