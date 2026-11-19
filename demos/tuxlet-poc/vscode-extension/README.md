# Tuxlet PoC VS Code client

This thin client uses the Rust CLI in the parent directory. **It works only against
Azure; actions affect real resources.** It is independent of the original offline
extension. No AI doctor is contributed.

First follow the [PoC operator guide](../README.md): build the CLI, configure the
private deployment, provision shared resources, onboard yourself, and select a
context. Use [standalone mode](../README.md#standalone-setup-no-admin-app) to skip
the optional admin app, or bootstrap that app before onboarding.
The extension does not perform those prerequisites secretly.

## Build and launch

Use Node.js 20+, VS Code 1.95+, and the Rust prerequisites in the parent README.
From this directory:

```text
npm ci --ignore-scripts --registry=https://registry.npmjs.org
npm run build:cli
npm run build
code .
```

Press **F5 > Run Tuxlet PoC (Rust CLI)**. In the Extension Development Host, open
the **Tuxlet** Activity Bar entry. Install Microsoft's Remote-SSH extension there
if you want editor sessions.

Configure these in that host's **user settings**, not committed workspace settings:

- `tuxletPoc.configPath`: absolute path to the ignored runtime JSON.
- `tuxletPoc.catalogPath`: optional local recipe JSON.
- `tuxletPoc.cliPath`: optional explicit binary path.

Alternatively launch VS Code from the configured terminal so it inherits
`TUX_POC_CONFIG` and `TUX_POC_DATA_DIR`. Binary discovery checks the setting, then
`TUX_POC_CLI_PATH`, then the parent workspace's release/debug outputs.
Reload the extension after changing the CLI binary or its configuration.

Standalone uses `"standalone": true` and `"admin": null` in that same runtime
config. The extension inherits the CLI's API-free creation behavior; no separate
toggle or fallback is used. VM limits and scheduled maintenance are unavailable,
but Azure permissions and owner-only connections remain unchanged.

## Exercise it

Create or refresh an environment, inspect its details, then use **Open SSH Terminal**
or **Connect with VS Code**. These open native OpenSSH and Remote-SSH sessions
through the CLI-prepared SSH configuration. **Open Remote Desktop** prepares the
real loopback endpoint and launches Windows Remote Desktop (`mstsc.exe`). Other
platforms display the endpoint for a manually opened RDP client. Complete the CLI's
explicit desktop setup/password steps first.

On Windows, use **Forward YubiKey** or **Open Remote Desktop with YubiKey**
from a VM's context menu, details page, or the Command Palette. The CLI's
`options yubikeys` discovers supported, shared, unattached keys and checks USB/IP
prerequisites. One key is selected automatically; multiple keys open a native VS
Code picker, and cancelling starts nothing. Rebuild the parent CLI to include
this discovery command.

Forwarding keeps the CLI's owner, firewall, and sharing checks and automatically
installs the Linux guest prerequisites. Install usbipd-win 5+ and explicitly share
the intended key first; follow the [YubiKey prerequisites](../README.md#windows-yubikey-to-linux)
for the required Windows Firewall settings. **Stop YubiKey Forwarding** closes
only a YubiKey session for the selected VM, leaving SSH/RDP sessions alone. If
there are multiple forwarding sessions, select the session ID shown at startup.
The combined action launches Remote Desktop only after YubiKey forwarding is
ready. MSTSC runs independently of the extension host, and launch errors display
the prepared endpoint for manual connection.

Lifecycle buttons call the CLI with exact resource IDs. Recent Operations refreshes
pending operation details; reconciliation never blindly repeats a deployment.
Administrative views appear only after a successful capability check; that check is a
UI hint, and Azure authorizes each operation at execution. Delete/unprovision retain
preview and confirmation.

Long-running actions (create, start/stop/restart, delete, connect, Remote Desktop,
YubiKey forwarding, doctor, resume, context switch, and unprovision) show a bottom-right progress
notification with the CLI's current step, such as opening the Bastion tunnel. Every
CLI call, its steps and guest output, and its outcome and duration go to the
**Tuxlet PoC** log in the Output panel. Open it with **Tuxlet PoC: Show Logs**, a
view's **...** menu, or the **Show Logs** button on any error. You can run actions on
different VMs at once; a second change to the same VM is refused until the first
finishes.

Notices are hidden with no provider. Refresh/dismissal uses the CLI's shared state.

## Contract and tests

Calls use `--output json --non-interactive --color never`, plus `--progress-events`
when `tux version` reports that capability, any configured config/catalog paths, and
a bounded one-hour process timeout rather than the old demo's 30-second limit.
Stderr is streamed for progress and logging; error text is taken from the CLI's
final `error:` line. The extension requires CLI protocol 2 in Azure mode and
rejects an incompatible CLI before allowing any other call. The extension owns no
Azure tokens, independent Azure SDK client, or private VM state.

```text
npm test
```

`npm test` builds the CLI and extension, then runs the tests. Tests replace CLI
processes with in-process fakes that return Azure-shaped JSON, so they never spawn
`tux`, open real sessions, or contact Azure. Actual Extension Development Host,
Remote-SSH, and desktop acceptance still requires the operator walkthrough.

This development extension does not bundle a CLI or produce a VSIX installer.
