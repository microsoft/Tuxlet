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
| 1 | Runtime failure | No result | `{"error":{"code":"<code>","message":"..."}}` |
| 2 | Invalid command or arguments | Empty | `{"error":{"code":"usage_error","message":"..."}}` |

Check the exit code before reading stdout. Use `error.code` for program logic;
`error.message` and help text are for display and can change. Breaking changes
to JSON fields or exit codes require a new `outputProtocol`.

For exit 1, use the following codes to choose a recovery action. Treat an
unrecognized code as `runtime_error`.

| `error.code` | Recovery |
| --- | --- |
| `config_missing` | Create a context with `tux configure`. |
| `context_required` | Choose an existing context with `--context NAME` or `tux context use NAME`. |
| `config_busy` | Retry after the other writer finishes. |
| `config_error` | Check the configuration path, file contents and permissions. |
| `azure_cli_unavailable` | Install Azure CLI or check `PATH` and `TUX_AZ_PATH`. |
| `sign_in_failed` | Check subscription access and sign in to the configured tenant. |
| `scope_mismatch` | Verify the selected tenant and subscription before retrying. |
| `runtime_error` | Show the diagnostic for other failures, such as a closed output pipe. |

## Select a context and check sign-in

A context names one Azure tenant and subscription. Replace `TENANT_ID` and
`SUBSCRIPTION_ID` with their GUIDs. The first three commands work offline:

```shell
tux configure --context dev --tenant TENANT_ID --subscription SUBSCRIPTION_ID
tux context list
tux context use dev
```

`configure` saves the context but does not select it. `context use` saves
your selection, which `context list` marks with `*`. Changing either ID of
the selected context clears the selection. Names are case-sensitive.

Tuxlet stores names, IDs and the selection in `~/.tuxlet/config.json`
(`%USERPROFILE%\.tuxlet\config.json` on Windows). To use a different file,
pass `--config PATH` on each command. Azure CLI manages credentials separately.

`configure` and `context use` lock a sibling file (`config.json.lock` by
default) while updating the configuration. The file stays on disk; only an
active lock blocks another writer. Readers can still list contexts.

`tux context list --output json` returns `currentContext` (a name or `null`)
and `contexts` (an array of `name`, `tenantId` and `subscriptionId` objects).
Callers should use this output rather than read the configuration file.

Install Azure CLI and sign in with `az login --tenant TENANT_ID`. Then run:

```shell
tux auth status
tux doctor --context dev --output json
```

`--context NAME` overrides the saved selection for one check. Without either
an explicit name or a saved selection, both checks stop, even if only one
context exists. Neither uses nor changes the Azure CLI default subscription.

`auth status` shows the signed-in identity and scope. `doctor` reports the
configuration, Azure CLI and sign-in checks. Both verify the tenant and enabled
subscription, then ask Azure CLI to verify sign-in without returning a token
to Tuxlet. They stop at the first failure and do not change Azure resources
or verify permission to create them.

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
