# Deliver the CLI workspace and test harness

Spec: [CLI workspace, build checks, and Azure test harness](../../specs/cli-workspace-foundation.md).
Approval: explicit human approval of the working-tree draft on 2026-12-08 (see
the spec's Review section).

## Approach and scope

Create a fresh Cargo workspace at the repository root with the `src/crates/tux`
package, holding the `tuxlet_core` library and the `tux` binary, and an
unpublished `src/crates/tux-test-fakes` package for the test-only fake `az`.
Add a minimal `tux version` command, an `az` runner in the library, the fake
`az` binary, and a GitHub Actions matrix for the five selected platforms. The
POC is not copied; only its layout and strict-double pattern are reused.

Non-goals: sign-in, contexts, VM commands, direct REST calls, packaging and
release, and the VS Code extension.

## Work slices

### Establish the CLI workspace, build checks, and fake az harness

- Requirements: all requirements in the spec.
- Labels: `spec-work`.
- Deliverable and boundaries: root `Cargo.toml` and `Cargo.lock`,
  `rust-toolchain.toml`, `src/crates/tux` (library, binary, tests),
  `src/crates/tux-test-fakes` (fake `az` and its tests),
  `.github/workflows/cli.yml`, and contributor build instructions. No Azure
  operations beyond what the harness tests need.
- Dependencies: none.
- Completion evidence: `cargo fmt --check`, `cargo clippy --all-targets
  --locked -- -D warnings`, and `cargo test --locked` pass locally and in the
  CI matrix; tests cover the version contract and fake `az` mismatch and
  unused-call failures.
- Issue: Not published.

## Rollout and rollback

N/A. Revert the PR to roll back.

## Open questions

None.
