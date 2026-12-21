# tux

The `tux` package holds the Tuxlet command-line client and the `tuxlet-core`
library (`tuxlet_core` in Rust) that contains its business logic. The `tux`
binary depends on the library; the library never depends on the binary.

Behavior: [CLI workspace, build checks, and Azure test harness](../../../docs/specs/cli-workspace-foundation.md).

## CLI contract

Run `tux help` for available commands or `tux help version` for command help.
Text is the default. Use `--output json` or `--output=json` before or after
the command to get one JSON object.

For the extension compatibility check, run `tux version --output json`.
On success, compare the integer `outputProtocol` with the protocols the
extension supports. The `version` string identifies the CLI release, not
protocol compatibility. Example:

```json
{"version":"0.1.0","outputProtocol":1}
```

In JSON mode, `--version` and `-V` return the same object. `help`, `--help`,
and `-h` return the help text as `{"help":"..."}`.

| Exit | Meaning | stdout | stderr in JSON mode |
| --- | --- | --- | --- |
| 0 | Success | Result | Empty |
| 1 | Runtime failure | No result | `{"error":{"code":"runtime_error","message":"..."}}` |
| 2 | Invalid command or arguments | Empty | `{"error":{"code":"usage_error","message":"..."}}` |

Check the exit code before reading stdout. Use `error.code` for program logic;
`error.message` and help text are for display and can change. Breaking changes
to JSON fields or exit codes require a new `outputProtocol`.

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

### Azure Double integration test

The ignored `integration` test runs the real Azure CLI against
[Azure Double](https://github.com/Azure/double), a local Azure emulator, using
its fictional tenant. It refuses Resource Manager or sign-in authority
endpoints that are not loopback, checks the signed-in tenant and subscription,
then creates and reads a resource group in `westus`. The
[Integration workflow](../../../.github/workflows/integration.yml) runs it on
every pull request; `cargo test --workspace` skips it, so the default run
stays offline.

The workflow runs Azure Double's published image,
`ghcr.io/azure/double`, pinned by digest. It creates a seed with
`azure-double init`, starts the image with that seed and HTTPS listeners on
`localhost`, exports the image's root certificate, then registers the local
cloud and signs the Azure CLI in as the seed's application in a private
profile. To run the test locally, follow the same steps with Docker or Podman
and the Azure CLI, then set these variables and run it:

| Variable | Value |
|---|---|
| `AZURE_CONFIG_DIR` | The private Azure CLI profile that signed in |
| `REQUESTS_CA_BUNDLE` | The root certificate exported from the container |
| `AZURE_DOUBLE_RESOURCE_MANAGER_ENDPOINT` | `https://localhost:7401` |
| `AZURE_DOUBLE_TENANT_ID` | The seed's `organization.id` |
| `AZURE_DOUBLE_SUBSCRIPTION_ID` | The seed's `subscriptions[0].subscriptionId` |
| `AZURE_DOUBLE_RESOURCE_GROUP_NAME` | Any valid name, such as `tuxlet-ci` |
| `AZURE_CLI_PATH` | Optional; the `az` executable when not on `PATH` |

```shell
cargo test -p tux --test integration --locked -- --ignored --nocapture
```

The test sets `AZURE_CORE_INSTANCE_DISCOVERY=false`, which Azure Double's
local authority needs and which also turns off the Azure CLI's authority
validation; TLS certificate verification stays on. Use it only with Azure
Double's fictional credentials.