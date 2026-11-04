# Tuxlet CLI demo (Rust)

A Rust demo of the `tux` command line, built to show what the commands proposed in
[`docs/adr/2026-11-03-cli-commands.md`](../../docs/adr/2026-11-03-cli-commands.md) would feel like.
It mirrors the TypeScript [client mock](../tuxlet-client-mock/README.md).

> **Mock only.** The demo never authenticates, calls Azure or GitHub, opens a tunnel, edits SSH
> configuration, or writes to disk. Every command runs against seeded in-memory data, and every
> mutation is labeled as simulated. The CLI ADR is still *proposed*, so command names and
> flags here are a design exploration, not a committed interface.

## What is in the box

- **CLI** - every command in the ADR: `version`, `doctor`, `auth`, `configure`, `context`,
  `provision`, `unprovision`, `onboard-user`, `list`, `show`, `catalog`, `options`, `create`,
  `start`/`stop`/`restart`, `delete`, `connect`, `ssh`, `rdp`, `yubikey`, `connections`,
  `operations`, and `notices`.
- **Safety rails** - `--dry-run` previews on every mutation, `--yes` or a `[y/N]` prompt for
  destructive commands, and an `unprovision` guard that refuses while VMs still depend on the
  infrastructure.
- **Scriptable output** - `-o table|json|jsonl`, clean stdout, advisory banners on stderr, and
  stable exit codes.
- **VS Code extension** - [`vscode-extension`](vscode-extension/README.md) mirrors the TypeScript
  VS Code mock exactly but gets all of its data by running `tux --output json`.

## Prerequisites

You need a Rust toolchain, version 1.88 or newer (edition 2024). No other tools are required.

| Platform | Install |
| --- | --- |
| Windows | `winget install Rustlang.Rustup`, then open a new terminal |
| macOS / Linux | `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \| sh` |

Check it with `cargo --version`. On Windows the default `x86_64-pc-windows-msvc` target also needs
the Visual Studio C++ build tools, which `rustup-init` offers to install.

## Build

Run everything from this folder.

```powershell
cd demos/tuxlet-cli-rust
cargo build --release
```

The binary lands in `target/release/tux` (`tux.exe` on Windows). Either run it by path or put it on
your `PATH` for the walkthrough:

```powershell
# PowerShell, current session only
$env:Path = "$PWD\target\release;$env:Path"

# bash / zsh
export PATH="$PWD/target/release:$PATH"
```

Or skip the build step and run through Cargo, which compiles on demand:

```powershell
cargo run --release -p tux -- list
```

Everything below assumes `tux` is on your `PATH`.

## How the demo behaves

- **Seeded data.** Two contexts (`team-dev` is provisioned and active, `personal-lab` is not),
  three recipes, three managed VMs, one unmanaged VM visible to administrators, one open
  connection, and three operations (one running, one interrupted, one finished).
- **The CLI is stateless.** Each `tux` process starts from the same data, so a `create` is not
  visible to a later `tux list`. That is deliberate: every walkthrough step is repeatable.
- **Notice scenarios.** Service notices are shown on stderr after table output. Choose a scenario
  with `--scenario` or `TUX_MOCK_SCENARIO`: `outage` (default), `announcement`,
  `announcement-updated`, `resolved`, `stale`, `unavailable`, or `clear`.

## Walkthrough: the CLI

### 1. Look around

```powershell
tux version
tux doctor
tux context list
tux list
tux show tux-linux-main
tux catalog list
tux options create
```

`tux list` prints a table, then any active service notices on stderr:

```text
NAME            STATE        SIZE              REGION   OWNER
--------------  -----------  ----------------  -------  -------------------
tux-linux-main  running      Standard_D16s_v5  westus3  you@contoso.example
tux-kernel-lab  deallocated  Standard_D32s_v5  westus3  you@contoso.example
[Tuxlet Mock - ERROR] Service incident: automated VM operations delayed
...
```

Add `--scenario clear` to hide the banners, or `--non-interactive` to suppress them for scripts.

### 2. Preview before you change anything

Every mutating command accepts `--dry-run`, which prints the plan and changes nothing.

```powershell
tux create --recipe ubuntu-dev --name tux-demo --dry-run
tux stop tux-linux-main --dry-run
tux connect tux-linux-main --dry-run
```

```text
DRY RUN  create tux-demo

Would change
  - One Standard_D16s_v5 VM (Ubuntu 24.04 Developer) in westus3
  - NIC and OS disk
  - Connection preparation

Resolved inputs
  Name     tux-demo
  Recipe   ubuntu-dev
  Context  team-dev
  Region   westus3
  VM size  Standard_D16s_v5

Dry run: no state or external resource was changed.
```

### 3. Create and watch a deployment

In a real terminal, `create` shows a progress bar while the simulated deployment runs:

```powershell
tux create --recipe ubuntu-dev --name tux-demo
tux operations list
tux operations show op-create-2381
tux operations resume op-create-2381
```

`op-create-2381` is seeded as interrupted, so it can be resumed. Resuming a finished operation
such as `op-create-1042` fails with a clear message and exit code 1.

### 4. Connect

```powershell
tux connect tux-linux-main --dry-run
tux ssh tux-linux-main --dry-run -- uname -a
tux connect tux-kernel-lab
tux connections list
```

`tux-kernel-lab` is deallocated, so `connect` fails and tells you to run `tux start tux-kernel-lab`
first.

### 5. Delete safely

```powershell
tux delete tux-kernel-lab --dry-run
tux delete tux-kernel-lab
tux delete tux-kernel-lab --yes
```

- With `--dry-run` you see the plan.
- With no flag in a terminal, `tux` prints the plan and asks `[y/N]`.
- With no flag when there is no terminal (a script or pipe), it refuses with exit code 1 and
  points you at `--yes` or `--dry-run`.

### 6. Administer a subscription

```powershell
tux unprovision --context team-dev --dry-run
tux unprovision --context team-dev --include-vms --dry-run
tux unprovision --context team-dev --include-vms --yes
tux provision --context personal-lab --dry-run
tux onboard-user teammate@contoso.example
tux configure --context team-dev --region eastus --dry-run
tux notices list --scenario announcement
```

The first `unprovision` preview reports `Can unprovision  no` and lists the three VMs that block
it. Adding `--include-vms` folds their deletion into the plan.

### 7. Script it

```powershell
tux -o json show tux-linux-main
tux -o jsonl list
tux -o json stop tux-linux-main --dry-run
```

JSON and JSONL output contain only data, never banners or color, and keep field order stable. Table
output honors `--color auto|always|never`.

### Exit codes

| Code | Meaning |
| --- | --- |
| `0` | Success. A closed pipe, such as `tux list \| head`, also counts as success. |
| `1` | The command failed, such as an unknown VM or a missing confirmation. |
| `2` | Usage error, such as an unknown subcommand or a missing required flag. |

### Shell completions

```powershell
tux completions powershell | Out-String | Invoke-Expression   # also: bash, zsh, fish, elvish
```

## Walkthrough: the VS Code extension

[`vscode-extension`](vscode-extension/README.md) is the TypeScript VS Code mock re-wired to this
CLI. It is a standalone npm package, outside the Cargo workspace, that runs `tux` for every list,
plan, and result.

```powershell
cd vscode-extension
npm install
npm run build:cli
npm run build
```

Open the `vscode-extension` folder in VS Code and press **F5**. The extension finds the binary from
the `tuxletRust.cliPath` setting, `TUX_CLI_PATH`, or `target/release` and `target/debug`. Its
[README](vscode-extension/README.md) lists the `tux` command behind each UI action and every
difference from the TypeScript mock.

The extension needed one addition to the CLI: `connect --prepare` reports `"mock": true`, so an
editor client knows to preview the window instead of launching Remote-SSH.

## Project layout

```text
demos/tuxlet-cli-rust/
  Cargo.toml                 workspace, shared lints and release profile
  Cargo.lock                 committed so the demo builds reproducibly
  crates/
    tuxlet-core/             the mock service: models, seeded data, commands, plans, errors
    tux/                     the clap CLI binary: parsing, rendering, and prompts
  vscode-extension/          VS Code mock that runs the tux binary (standalone npm package)
```

The CLI depends on `tuxlet-core`; the VS Code mock invokes the CLI's JSON interface. The core has
no I/O or terminal code, and the CLI renders the shared service outcomes for both people and
scripts.

Libraries: [clap](https://crates.io/crates/clap) (CLI), [serde](https://crates.io/crates/serde)
(JSON), [anyhow](https://crates.io/crates/anyhow) and [thiserror](https://crates.io/crates/thiserror)
(errors), [chrono](https://crates.io/crates/chrono) (time), [indicatif](https://crates.io/crates/indicatif)
(progress), and [assert_cmd](https://crates.io/crates/assert_cmd) for tests.

## Test and lint

```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
```

- `tuxlet-core` tests drive the service directly.
- `tux` tests run the real binary and check streams, formats, exit codes, and safety rules.
- `vscode-extension` has its own suites, run with `npm test` in that folder; they use the built
  binary.

## Limits

- No real Azure, GitHub, SSH, Bastion, or YubiKey behavior. Connection output is illustrative.
- No config file, credentials, or persisted state.
- Fixture dates and IDs are fixed, so the output is repeatable.
- Treat the command surface as proposed. When the ADR changes, update this demo to match.
