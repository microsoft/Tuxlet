# tux

The `tux` package holds the Tuxlet command-line client and the `tuxlet-core`
library (`tuxlet_core` in Rust) that contains its business logic. The `tux`
binary depends on the library; the library never depends on the binary.

Behavior: [CLI workspace, build checks, and Azure test harness](../../../docs/specs/cli-workspace-foundation.md).

## Rust conventions

- Use named module entry files such as `azure.rs`, with child modules in the
  matching directory; avoid `azure/mod.rs`.
- For packages with one executable, use `src/main.rs`. Declare `[[bin]]` when
  its name differs from the package name.
- Keep test-only executables in separate, unpublished packages.
- Run workspace-wide checks so test-support executables are built.

## Build and test

Run from the repository root. The toolchain is pinned in
[`rust-toolchain.toml`](../../../rust-toolchain.toml) and installed by `rustup`.

```shell
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --workspace --locked
cargo test --workspace --locked
cargo run -p tux -- version --output json
```

Tests need no Azure credentials, network access, or `az` installation.

## Azure test harness

Core code calls the Azure CLI only through `tuxlet_core::azure::AzCli`. Its
executable defaults to `az` on `PATH` and can be overridden with `TUX_AZ_PATH`.

Tests replace `az` with `tux-fake-az`, a strict process double in the separate,
unpublished [`tux-test-fakes`](../tux-test-fakes) package, so installing or
packaging `tux` never includes it. Run tests with `--workspace` so the fake is
built. Use `tests/support::FakeAz` to script the exact, ordered calls a test
expects:

```rust
let fake = FakeAz::new(json!([{
    "args": ["account", "show", "--output", "json"],
    "response": {"id": "sub", "tenantId": "tenant", "name": "Dev"}
}]));
let account = fake.az_cli().account()?;   // in-process core call
fake.configure(&mut command);             // or a `tux` process
fake.assert_consumed();
```

An unscripted, out-of-order, or mismatched call makes the fake exit non-zero
with the expected and actual arguments; `assert_consumed` fails if scripted
calls were not made. A scripted `error` and `exitCode` simulate `az` failures.
