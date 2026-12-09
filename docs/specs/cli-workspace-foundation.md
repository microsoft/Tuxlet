---
status: approved
owner: dieterbrehm
---

# CLI workspace, build checks, and Azure test harness

## Sources and decisions

- [Tuxlet client stack](../adr/2026-12-08-client-stack.md), revision `2a5bdbb`.
  Authority: proposed ADR. Rust for the CLI; TypeScript for the extension.
- [Tuxlet client platforms](../adr/2026-12-08-client-platforms.md), revision
  `2a5bdbb`. Authority: proposed ADR. Windows, Linux, and macOS in parallel.
- [Client <-> Azure lifecycle management](../adr/2026-12-08-client-azure-lifecycle.md),
  revision `2a5bdbb`. Authority: proposed ADR. Clients call Azure REST APIs
  and `az` directly.
- [Tuxlet VSCode Extension Structure](../adr/2026-12-08-extension-client-flow.md),
  revision `2a5bdbb`. Authority: proposed ADR. The extension shells out to the
  CLI and parses `json`/`jsonl` output.
- [CLI Commands](../adr/2026-11-03-cli-commands.md), revision `2a5bdbb`.
  Authority: proposed ADR. Command surface; out of scope here except `version`.
- [Tuxlet Client Architecture Design: In scope](../internal/tuxlet-client-architecture-design.md#in-scope),
  [Goals](../internal/tuxlet-client-architecture-design.md#goals), and
  [Repo logistics, technology, and packaging](../internal/tuxlet-client-architecture-design.md#repo-logisitics-technology-and-packaging),
  revision `2a5bdbb`. Authority: proposal.
- [Milestone 1: Provision a VM](../internal/roadmap/tdcv2-milestone-1.md#62-provision-a-vm)
  and [Approach, sequence and gates](../internal/roadmap/tdcv2-milestone-1.md#4-approach-sequence-and-gates),
  revision `2a5bdbb`. Authority: proposal.
- [Contributing](../../CONTRIBUTING.md#what-belongs-in-this-repo). Authority:
  existing policy (public-ready content and dependencies).
- `demos/tuxlet-poc` is supporting evidence (workspace layout, `Azure` trait,
  `tux-fake-azure` process double), not an accepted decision.

## Outcome and scope

A contributor can clone the repository and, on each selected workstation OS,
build the `tux` CLI and its core library and run the full unit and contract test
suite without Azure credentials or network access to Azure. CI enforces the same
checks on every pull request.

Included:

- The Rust workspace and crate structure for the CLI and its core library.
- A minimal `tux` binary that proves the workspace links end to end.
- Formatting, lint, build, and test checks, locally and in GitHub Actions.
- An Azure test double that unit and contract tests use instead of Azure.

Non-goals: any user-facing command beyond `version` and `help`; sign-in and
context selection; real Azure calls; release packaging, signing, or
distribution; the VS Code extension; reuse of POC behavior beyond what this
spec names.

## Requirements

### Place the CLI and core library in one Rust workspace

The repository root holds one Cargo workspace. The `src/crates/tux` package
contains both the `tux` executable and the `tuxlet-core` library (Rust name
`tuxlet_core`), which holds the business logic. The executable depends on the
library; the library does not depend on the executable's modules. Test-only
executables, such as the fake `az`, live in a separate unpublished
`src/crates/tux-test-fakes` package, so building, installing, or packaging
`tux` never includes them. Other code under `src/` (such as the extension) is
outside the Cargo workspace.
Workspace-wide package metadata, edition, minimum supported Rust version, and
lints are declared once.

Origin: [In scope](../internal/tuxlet-client-architecture-design.md#in-scope),
[Repo logistics](../internal/tuxlet-client-architecture-design.md#repo-logisitics-technology-and-packaging),
and the layout decision recorded in [Review](#review).

### Build from a clean checkout with a pinned toolchain

A clean checkout builds with documented commands and a committed lockfile. The
Rust toolchain used by CI and contributors is pinned in the repository.

Origin: [M1 Provision a VM acceptance](../internal/roadmap/tdcv2-milestone-1.md#62-provision-a-vm).
Toolchain pinning is a proposed clarification.

### Report version and output protocol from the CLI

`tux version` prints the CLI version. `tux version --output json` prints a JSON
object that includes the CLI version and a machine-readable output protocol
version, so callers such as the extension can detect incompatibility.

Origin: [CLI Commands](../adr/2026-11-03-cli-commands.md) (`version`: show
compatibility), [Extension structure](../adr/2026-12-08-extension-client-flow.md),
and [M1: "The CLI's machine-readable output format is versioned"](../internal/roadmap/tdcv2-milestone-1.md#62-provision-a-vm).

### Access Azure only through a replaceable boundary

Core logic invokes the Azure CLI only through one `tuxlet-core` runner whose
executable is configurable. Production uses `az` from `PATH`; tests substitute
a fake `az` process without changing any other code path.

Origin: [Client <-> Azure lifecycle](../adr/2026-12-08-client-azure-lifecycle.md)
and the test-double decision recorded in [Review](#review). Direct Azure REST
calls are out of scope for this slice.

### Keep unit and contract tests off real Azure

A test-only fake `az` executable reads a scripted list of expected calls. For
each invocation it checks the arguments against the next expected call, then
prints the scripted JSON response or exits non-zero with the scripted error.
Any unexpected or out-of-order call fails, and a test fails if scripted calls
remain unused. The fake performs no network calls and starts no processes.
The default test run requires no Azure credentials or `az` installation.

Origin: user request ("No real Azure calls in unit/contract tests"). Follows
the strict-double pattern in
`demos/tuxlet-poc/crates/tux/tests/support/fake_azure.rs`.

### Enforce checks in CI on each selected platform

A GitHub Actions workflow runs on pull requests and pushes to `main`. On each
selected platform it checks formatting, runs the linter with warnings as errors,
builds, and runs all tests. A failure on any platform fails the workflow.

Origin: [Repo logistics](../internal/tuxlet-client-architecture-design.md#repo-logisitics-technology-and-packaging)
and [M1 Provision a VM acceptance](../internal/roadmap/tdcv2-milestone-1.md#62-provision-a-vm).

### Keep dependencies public-ready

All dependencies are public crates or GitHub Actions with licences compatible
with an open-source repository. No internal feeds or credentials are needed to
build or test.

Origin: [Contributing](../../CONTRIBUTING.md#what-belongs-in-this-repo) and
[Goals](../internal/tuxlet-client-architecture-design.md#goals).

## Contracts and constraints

- `tux version --output json` is the first versioned machine-readable contract.
  Field names are part of the contract once approved.
- Unsafe code is denied workspace-wide.
- The Azure CLI executable defaults to `az` on `PATH` and can be overridden
  with the `TUX_AZ_PATH` environment variable; tests use it to select the fake.
- Exit code 0 on success; non-zero on usage or runtime errors.
- Permissions: CI needs read-only repository access; no Azure secrets.
- Compatibility: N/A beyond the pinned toolchain and MSRV.

## Acceptance scenarios

- [Place the CLI and core library in one Rust workspace](#place-the-cli-and-core-library-in-one-rust-workspace):
  Given a clean checkout, when `cargo metadata` runs, then the `tux` package at
  `src/crates/tux` has a `tuxlet_core` library target and a `tux` binary target,
  and no test-only binary targets.
  Evidence: CI build step; review of manifests.
- [Build from a clean checkout with a pinned toolchain](#build-from-a-clean-checkout-with-a-pinned-toolchain):
  Given a clean checkout, when `cargo build --locked --workspace` runs, then it
  succeeds using the pinned toolchain.
  Evidence: CI job on each platform.
- [Report version and output protocol from the CLI](#report-version-and-output-protocol-from-the-cli):
  Given the built binary, when `tux version --output json` runs, then stdout is
  one JSON object with the CLI version and protocol version and the exit code is 0.
  Evidence: process-level CLI test.
- [Access Azure only through a replaceable boundary](#access-azure-only-through-a-replaceable-boundary):
  Given a core operation, when its runner points at the fake `az`, then it
  returns the scripted result with no other code change.
  Evidence: contract test in `src/crates/tux/tests`.
- [Keep unit and contract tests off real Azure](#keep-unit-and-contract-tests-off-real-azure):
  Given a scripted fake, when code makes an unscripted or out-of-order call,
  then the call fails naming the expected and actual arguments; and when a
  script entry is unused at the end, then the test fails.
  Evidence: contract tests of the fake in `src/crates/tux-test-fakes/tests`
  and of the harness in `src/crates/tux/tests`.
- [Enforce checks in CI on each selected platform](#enforce-checks-in-ci-on-each-selected-platform):
  Given a pull request with a formatting or lint error, when CI runs, then the
  workflow fails.
  Evidence: workflow review and a CI run on the PR.
- [Keep dependencies public-ready](#keep-dependencies-public-ready):
  Given the lockfile, when reviewed, then every dependency resolves from
  crates.io. Evidence: review.

## Open questions

None for this scope. Decisions made in review:

- Layout: `src/crates/tux` holds both the `tux` executable and the
  `tuxlet-core` library; `src/` will also hold non-Rust code.
- Selected platforms: Windows x64, Windows arm64, Linux x64, Linux arm64, and
  macOS arm64.
- Test double: a fake `az` process double, as in the POC.
- Test executables: kept out of the `tux` package in a separate unpublished
  `tux-test-fakes` package (user-directed during PR review, 2026-12-08).
- Prototype reuse: a fresh workspace, reusing only the POC layout and the
  strict-double pattern.

## Review

- Approved by: dieterbrehm.
- Approval reference: explicit approval in the implementation session on
  2026-12-08, with the decisions listed under [Open questions](#open-questions),
  of the working-tree draft based on revision `2a5bdbb`.
