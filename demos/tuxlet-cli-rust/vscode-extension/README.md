# Tuxlet VS Code mock, backed by the Rust `tux` CLI

This is the [TypeScript VS Code mock](../../tuxlet-client-mock/README.md) with its fixtures replaced by
the Rust [`tux` CLI](../README.md). The Activity Bar views, details pages, prompts, dialogs, and
messages are the same. Every list, plan, and result you see now comes from running the `tux` binary
with `--output json`, so this shows how a thin editor client sits on top of the CLI contract.

> **Mock only.** Like the CLI it calls, the extension never authenticates, calls Azure or GitHub,
> opens a tunnel, or changes SSH configuration. The one real action is opening a portal URL in your
> browser, which is also true of the TypeScript mock.

## Run it

You need the Rust toolchain from the [CLI README](../README.md#prerequisites), plus Node.js 20 or
newer (tested with Node 26) and VS Code 1.95 or newer.

```powershell
cd demos/tuxlet-cli-rust/vscode-extension
npm install
npm run build:cli      # cargo build --release for the tux binary
npm run build          # compile the extension
```

Then open **this folder** in VS Code and press **F5**, choosing **Run Tuxlet Client Mock (Rust CLI)**.
The launch configuration rebuilds the CLI and the extension first, so after the first run F5 alone
is enough. In the Extension Development Host, open the **Tuxlet** Activity Bar container.

If the extension cannot find the binary, it shows an error with an **Open Settings** button.

### How the binary is found

The extension looks for `tux` each time it runs a command, so you can build it after launching. It
checks, in order:

1. The `tuxletRust.cliPath` setting.
2. The `TUX_CLI_PATH` environment variable.
3. `../target/release/tux` and then `../target/debug/tux`, relative to this folder.

Notice scenarios use `tux notices list --scenario`, which the extension drives from **Tuxlet Mock:
Preview Service Notices**. Because the flag is always passed explicitly, `TUX_MOCK_SCENARIO` has no
effect on the banners.

## Try it

The walkthrough in the [TypeScript mock README](../../tuxlet-client-mock/README.md#run-the-extension)
applies unchanged. A short path:

1. Expand **tux-linux-main** under **Your Environments** to see its eight detail rows. Open
   **Open Full Details** from its context menu.
2. In **Recent Operations**, expand the 48% deployment to see per-resource steps, and use the
   context menu on the interrupted one to **Resume Operation**.
3. Run **Admin: Select Subscription** and choose Contoso. The pane shows 4 virtual machines and 3
   users, and the Subscription Management page opens with a searchable, sortable VM table.
4. Run **Unprovision Infrastructure (Admin)** for `team-dev`. Infrastructure-only is blocked by
   three dependent VMs; **Full teardown** shows the plan and asks you to confirm.
5. Choose **Connect with VS Code** on a running VM. The mock reports which window it would open
   rather than starting Remote-SSH.
6. Run **Tuxlet Mock: Preview Service Notices** and cycle through the scenarios.

## What calls what

Every call is `tux --output json --non-interactive --color never <command>`. JSON mode prints only
data, and the extension relies on the exit code: `0` is success, and any other code surfaces
the CLI's `error:` message to the user.

| UI action | `tux` command |
| --- | --- |
| Your Environments | `list` |
| Recent Operations | `operations list` |
| Resume Operation | `operations resume <id>` |
| Admin pane and Subscription Management | `context list`, `list --subscription <id>` |
| Create Environment | `catalog list`, `create --recipe <id> --name <name> --size <size>` |
| Switch Context | `context list`, `context use <name>` |
| Start, Stop, Restart | `start`, `stop`, `restart <resource-id>` |
| Delete | `delete <resource-id> --yes` (after the modal confirmation) |
| Open SSH Terminal, Connect with VS Code | `connect <resource-id> --prepare --editor vscode` |
| Doctor | `doctor` |
| Unprovision Infrastructure | `unprovision --context <name> [--include-vms] --dry-run`, then `--yes` |
| Service Notices | `notices list --context team-dev`, `--subscription <id>`, or `--id <resource-id>`, with `--scenario` |

### API changes this required

Only one change was needed in the CLI. `connect --prepare` now includes `"mock": true` in its JSON
details, which tells an editor client to show a "would open" message instead of launching a real
Remote-SSH window. A future real client would omit it. The CLI's other output already matched the
shapes the extension needs; the one difference, that `unprovision` reports `consequences` where the
extension's plan view says "Remove", is mapped in [`src/tux.ts`](src/tux.ts).

## Differences from the TypeScript mock

| | TypeScript mock | This extension |
| --- | --- | --- |
| Data source | `packages/core` fixtures through a Node CLI | The Rust `tux` binary |
| Display name | Tuxlet Mock | Tuxlet (Mock, Rust CLI) |
| Command, view, and context IDs | `tuxletMock.*` | `tuxletRust.*`, so both can be installed together |
| Missing backend | Not handled | Error with **Open Settings** |
| Status bar tooltip | "Local mock only. Click to switch context." | Adds "backed by the Rust tux CLI" |

All visible titles, prompts, dialogs, messages, layouts, and the **Tuxlet VM Doctor** agent are
identical. The webview pages are copied from the TypeScript mock with no changes.

As with the TypeScript mock, lists stay static: the CLI starts from the same seeded data on every
run, so after **Start** on a stopped VM, **Refresh** still shows the original state. The
[TUI](../README.md#walkthrough-the-tui) is the stateful way to see a VM change over time.

## Project layout

```text
vscode-extension/
  package.json        manifest: views, commands, menus, the tuxletRust.cliPath setting
  src/
    extension.ts      activation, trees, flows, and webview wiring
    tux.ts            the only place that spawns tux: locating the binary, JSON, errors, types
    notices.ts        service notice banner (sidebar view and webview panels)
    pages.ts          Subscription Management and VM details HTML
    terminal.ts       the mock SSH terminal
  agents/             the Tuxlet VM Doctor chat agent
  tests/              node:test suites that run the real tux binary
  .vscode/            F5 launch configuration and build tasks
```

## Test

```powershell
npm test
```

This builds the CLI and the extension, then runs two suites. `tux.test.cjs` checks the contract
with the real binary: binary discovery, every command the UI uses, the notice scenarios, and error
handling. `extension.test.cjs` loads the compiled extension against a recording `vscode` stub and
drives the commands, trees, panels, and prompts end to end.

## Limits

- It needs the built CLI; it does not bundle it, and there is no `.vsix` packaging.
- It has not been exercised against a real Remote-SSH setup. A real connection would replace the
  `mock` branch in `connectVsCode`.
- Treat the CLI surface as proposed, as described in the [CLI README](../README.md).
