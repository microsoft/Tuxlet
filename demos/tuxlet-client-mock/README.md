# Tuxlet client mock

Static UI stub for the client proposal in [`docs/internal/tuxlet-client-architecture-proposal.md`](../../docs/internal/tuxlet-client-architecture-proposal.md).
It contains:

- `packages/core` - static design-time fixtures and stub responses.
- `packages/cli` - installable `tux` command-line surface.
- `packages/extension` - thin VS Code UI that shells out to the CLI.

The demo never authenticates, calls Azure or GitHub, opens a Bastion tunnel, changes SSH
configuration, persists settings, or mutates cloud resources. Preview selection and announcement
dismissals live only in the extension's memory; CLI fixture data is never changed.

## Run the CLI

```powershell
npm install
npm run link-cli
tux list
tux catalog list
tux options create --context team-dev
tux create --recipe ubuntu-dev --context team-dev --dry-run
tux create --recipe ubuntu-dev --context team-dev --name ui-demo
tux connect ui-demo --prepare
tux operations list
tux connections list
tux list --subscription 00000000-0000-0000-0000-000000000101
tux unprovision --context team-dev --dry-run
tux unprovision --context team-dev --include-vms --dry-run
tux unprovision --context team-dev --include-vms --yes
tux notices list
tux notices list --scenario announcement
tux notices list --scenario stale --output json
```

`npm run link-cli` builds the core and CLI packages, then uses the CLI package's npm
`bin` entry to link `tux` onto the current user's command path. Use `--output json`
for machine-readable results. Mutation-shaped commands return a
`stub-only` response and never change subsequent output.

Human-readable output uses color automatically in interactive terminals: cyan headers and
names, green successful/ready states, yellow warnings, red errors, and muted inactive states.
Table alignment and wrapping are unchanged. Use `--color never` to disable color or
`--color always` to force it. The default `--color auto` honors a nonempty `NO_COLOR`,
`TERM=dumb`, redirected output, and `--non-interactive`; explicit `always` overrides these.
JSON and JSONL output never contain color codes, even with `--color always`.

## Run the extension

1. Run `npm install`.
2. Open this folder in VS Code.
3. Press **F5** and choose **Run Tuxlet Client Mock**.
4. Open the **Tuxlet** Activity Bar container.

The extension renders expandable environment details in the sidebar, an optional full details
page, operation trees, context selection, create prompts, lifecycle action dialogs, connect-handoff
UI, and doctor output by invoking the CLI. It also contributes a design-only **Tuxlet VM Doctor**
agent to the Copilot Chat agent picker. Use **Fix VM** from an environment's context menu to choose
a problem category, add symptoms, and draft a VM-specific request in Chat. Every action ends in a
stub response; all lists remain static.

Use **Open SSH Terminal** from a VM's context menu or full Details page to preview the terminal SSH
experience. The integrated terminal displays the proposed host and port but does not open a tunnel
or network connection. The full Details page promotes **Connect with VS Code** as its primary,
leftmost header action, keeps lifecycle controls beside it, groups routine operations under
**Common actions**, and isolates deletion in a **Danger zone**.

Use the Remote SSH icon on a top-level VM or **Connect with VS Code** on the Details page to choose
between the current window and a new window. The extension is wired to open the prepared
`vscode-remote://ssh-remote+...` URI when the CLI provides a real connection; static fixtures keep
the mock no-network.

The **Recent Operations** tree includes static Azure deployment examples with overall progress,
the current deployment stage, expandable per-resource provisioning states, and an
**Open Deployment in Azure Portal** action on each deployment's context menu.

The **Admin: Subscription VMs** pane has a **Select Subscription** action that opens the full
**Subscription Management** page. Its VM table spans the chosen subscription's resource groups,
including a teammate VM and a non-Tuxlet build runner, with state, owner, resource group, size,
region, and per-row details and lifecycle actions. The sidebar provides an
**Open Subscription Management** shortcut instead of duplicating the table as a VM tree.
It also shows **Virtual machines** and **Users** counts for the selected subscription.
Users means distinct VM owners (case-insensitive), not everyone onboarded or granted access.
The Contoso fixture has four VMs and three owners; the empty lab subscription shows zero for
both. Sidebar refresh updates the counts without opening another page, and table refresh or
VM lifecycle actions also refresh the sidebar.
The page also has switch-subscription, refresh, and subscription-scoped unprovision controls.
**Open Subscription in Azure Portal** opens the selected subscription's overview in your
browser. This navigation is real, unlike the mock VM mutations; fixture subscription IDs are
placeholders and will not resolve to actual subscriptions.
All VM actions pass full resource IDs to the CLI.
Use **Search VMs** to filter across the displayed fields; space-separated terms must all match,
regardless of case. Click a column header (or focus it and press Enter/Space) to sort, and click
again to reverse direction. The page shows matching/total counts and a no-matches state.
Search and sort are retained when using **Refresh VMs**; filtering does not invoke the CLI.
`tux list --subscription ID` is the equivalent CLI inventory; do not combine it with `--context`.
Subscription selection is independent of the developer context and is not persisted.

Use **Unprovision Infrastructure (Admin)** from the Command Palette or the admin pane's menu.
Choose a context and infrastructure-only or full teardown, then review the plan before confirming.
Infrastructure-only teardown is blocked while dependent VMs exist. Full teardown requires
`--include-vms` and includes context-owned VMs, NICs, OS disks, and data disks before shared
infrastructure removal. Both modes retain resource groups, unrelated subscription resources,
and central monitoring. The CLI requires an explicit `--context` and either `--dry-run` or
`--yes`; a blocked dry-run reports the blockers, while blocked execution fails.
These are design-time previews only: no authentication, administrator authorization check,
Azure call, deletion, or fixture mutation occurs.

## Service notice banner

In the Extension Development Host, run **Open Tuxlet Mock** from the Command Palette, or open
the **Tuxlet** Activity Bar container. **Service Notices** appears
above the environment and admin panes with an outage preview by default. Use **View all notices**
to also see the scoped maintenance warning and announcement. **Open Full Details** on a VM
shows the same banner below **Common actions**, keeping the header and routine controls in
stable positions. On the subscription page, notices follow the VM table. Notice updates replace
only the banner content, not the entire details page.

Use **Tuxlet Mock: Preview Service Notices** in the Command Palette (or **Change preview** on the
banner) to switch between outage, announcement, updated announcement, resolved outage, stale
cache, unavailable status, and no notices. Active impact cannot be dismissed; announcements and
recovery notices can. Dismissals are shared between the sidebar and VM details, keyed by notice
revision, and reset when the extension reloads or with **Tuxlet Mock: Reset Notice Dismissals**.
The banner hides when no notices remain, but the preview command stays available.

The CLI exposes `tux notices list` with `--context`, `--subscription`, or `--id` scope and
`--scenario` for the same fixtures. Normal human-readable commands show active-impact warnings
on stderr. JSON/JSONL and `--non-interactive` commands do not emit unsolicited banners.
Fixture dates are generated relative to the preview time so notices remain visible; stale and
unavailable states are simulated, not actual feed failures. **Retry** reruns the chosen fixture,
and details links show a placeholder dialog without opening a browser. There is no real notice
feed, polling, disk cache, or network access in this demo.
