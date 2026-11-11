"use strict";

const assert = require("node:assert/strict");
const Module = require("node:module");
const path = require("node:path");
const test = require("node:test");

const packageJson = require("../package.json");
const { Tux, locateTux } = require("../dist/tux.js");

const extensionPath = path.resolve(__dirname, "..");
const contoso = "00000000-0000-0000-0000-000000000101";

let current;

function createVscode(state) {
  class EventEmitter {
    constructor() {
      this.listeners = [];
      this.event = (listener) => {
        this.listeners.push(listener);
        return { dispose: () => {} };
      };
    }
    fire(value) {
      for (const listener of this.listeners) listener(value);
    }
    dispose() {}
  }
  class TreeItem {
    constructor(label, collapsibleState) {
      this.label = label;
      this.collapsibleState = collapsibleState;
    }
  }
  class ThemeIcon {
    constructor(id, color) {
      this.id = id;
      this.color = color;
    }
  }
  class ThemeColor {
    constructor(id) {
      this.id = id;
    }
  }
  class MarkdownString {
    constructor(value) {
      this.value = value;
    }
  }
  const disposable = { dispose: () => {} };
  const next = (queue, ...args) => {
    const entry = queue.shift();
    return typeof entry === "function" ? entry(...args) : entry;
  };
  const message = (level) => async (text, ...rest) => {
    const options = rest.find((value) => typeof value === "object");
    const buttons = rest.filter((value) => typeof value === "string");
    state.messages.push({ level, text, options, buttons });
    return next(state.choices, { text, options, buttons });
  };

  return {
    EventEmitter,
    TreeItem,
    ThemeIcon,
    ThemeColor,
    MarkdownString,
    TreeItemCollapsibleState: { None: 0, Collapsed: 1, Expanded: 2 },
    StatusBarAlignment: { Left: 1, Right: 2 },
    ProgressLocation: { Notification: 15 },
    ViewColumn: { Active: -1 },
    Uri: { parse: (value) => ({ value, toString: () => value }) },
    env: {
      openExternal: async (uri) => {
        state.opened.push(uri.value);
        return true;
      }
    },
    workspace: { getConfiguration: () => ({ get: (key) => state.config[key] }) },
    commands: {
      registerCommand: (id, handler) => {
        state.commands.set(id, handler);
        return disposable;
      },
      executeCommand: async (id, ...args) => {
        state.executed.push([id, ...args]);
        const handler = state.commands.get(id);
        return handler ? handler(...args) : undefined;
      }
    },
    window: {
      createStatusBarItem: () => (state.status = { show() {}, dispose() {} }),
      createTreeView: (id, options) => {
        state.providers.set(id, options.treeDataProvider);
        return (state.adminView = { description: undefined, dispose() {} });
      },
      registerTreeDataProvider: (id, provider) => {
        state.providers.set(id, provider);
        return disposable;
      },
      registerWebviewViewProvider: (id) => {
        state.webviewViews.push(id);
        return disposable;
      },
      createWebviewPanel: (viewType, title) => {
        const listeners = [];
        const panel = {
          viewType,
          title,
          posted: [],
          webview: {
            html: "",
            cspSource: "vscode-resource:",
            postMessage: async (value) => {
              panel.posted.push(value);
              return true;
            },
            onDidReceiveMessage: (listener) => {
              listeners.push(listener);
              return disposable;
            }
          },
          onDidDispose: () => disposable,
          send: (value) => Promise.all(listeners.map((listener) => listener(value)))
        };
        state.panels.push(panel);
        return panel;
      },
      createTerminal: (options) => {
        const terminal = { options, show() {} };
        state.terminals.push(terminal);
        return terminal;
      },
      showQuickPick: async (items, options) => next(state.picks, items, options),
      showInputBox: async (options) => next(state.inputs, options),
      showInformationMessage: message("info"),
      showWarningMessage: message("warning"),
      showErrorMessage: message("error"),
      withProgress: async (_options, task) => task()
    }
  };
}

const originalLoad = Module._load;
Module._load = function (request, ...rest) {
  if (request === "vscode") return current.vscode;
  return originalLoad.call(this, request, ...rest);
};

async function activateExtension(config = {}, choices = []) {
  const state = {
    config,
    commands: new Map(),
    providers: new Map(),
    webviewViews: [],
    panels: [],
    terminals: [],
    messages: [],
    opened: [],
    executed: [],
    picks: [],
    inputs: [],
    choices
  };
  state.vscode = createVscode(state);
  current = state;
  for (const file of ["extension", "notices", "pages", "terminal"]) delete require.cache[require.resolve(`../dist/${file}.js`)];
  const extension = require("../dist/extension.js");
  const subscriptions = [];
  await extension.activate({ extensionPath, subscriptions });
  state.run = (id, ...args) => state.commands.get(id)(...args);
  state.context = (key) => state.executed.filter(([id, name]) => id === "setContext" && name === key).at(-1)?.[2];
  return state;
}

const byLabel = (pattern) => (items) => items.find((item) => pattern.test(item.label ?? item));

test("activation registers every contributed command and view with tuxletRust ids", async () => {
  const state = await activateExtension();
  const contributed = packageJson.contributes.commands.map((command) => command.command);
  assert.equal(contributed.length, 22);
  for (const id of contributed) {
    assert.ok(id.startsWith("tuxletRust."), `${id} uses the tuxletRust prefix`);
    assert.ok(state.commands.has(id), `${id} is registered`);
  }
  const views = packageJson.contributes.views.tuxletRust.map((view) => view.id);
  assert.equal(views.length, 4);
  for (const id of views.filter((value) => value !== "tuxletRust.notices")) {
    assert.ok(state.providers.has(id), `${id} has a tree provider`);
  }
  assert.deepEqual(state.webviewViews, ["tuxletRust.notices"]);
  const menuItems = packageJson.contributes.menus["view/item/context"].flatMap((menu) =>
    [...menu.when.matchAll(/viewItem == (\w+)/gu)].map((match) => match[1])
  );
  assert.ok(menuItems.length > 0);
  for (const value of menuItems) {
    assert.ok(value.startsWith("tuxletRust"), `${value} does not collide with the TypeScript mock's tree items`);
  }
});

test("the status bar item matches the mock and the default outage notice shows", async () => {
  const state = await activateExtension();
  assert.equal(state.status.text, "$(beaker) Tuxlet Mock");
  assert.equal(state.status.command, "tuxletRust.switchContext");
  assert.match(state.status.tooltip, /Local mock only/u);
  assert.equal(state.adminView.description, "Select a subscription");
  assert.equal(state.context("tuxletRust.hasNotices"), true);
});

test("activation offers to open settings when the tux binary cannot be found", async () => {
  const missing = path.join(extensionPath, "does-not-exist", "tux");
  const state = await activateExtension({ cliPath: missing }, ["Open Settings"]);
  assert.equal(state.messages.length, 1);
  assert.equal(state.messages[0].level, "error");
  assert.match(state.messages[0].text, /^Tuxlet Mock: The configured tux binary was not found/u);
  assert.deepEqual(state.messages[0].buttons, ["Open Settings"]);
  assert.deepEqual(state.executed.at(-1), ["workbench.action.openSettings", "tuxletRust.cliPath"]);
});

test("the environments tree lists VMs with eight detail rows each", async () => {
  const state = await activateExtension();
  const provider = state.providers.get("tuxletRust.environments");
  const roots = await provider.getChildren();
  assert.ok(roots.length > 0);
  const [first] = roots;
  assert.equal(first.contextValue, "tuxletRustEnvironment");
  assert.equal(first.id, first.environment.id);
  assert.equal(first.description, `${first.environment.powerState} - ${first.environment.recipe}`);
  const details = await provider.getChildren(first);
  assert.deepEqual(
    details.map((item) => item.label),
    ["Power state", "VM size", "Recipe", "Region", "Resource group", "Owner", "Expires", "Resource ID"]
  );
});

test("the operations tree shows at most eight operations with steps and deployment context", async () => {
  const state = await activateExtension();
  const provider = state.providers.get("tuxletRust.operations");
  const roots = await provider.getChildren();
  assert.ok(roots.length > 0 && roots.length <= 8);
  const deployment = roots.find((item) => item.operation.deploymentId);
  assert.ok(deployment);
  assert.equal(deployment.contextValue, "tuxletRustDeploymentOperation");
  assert.match(deployment.description, /^\d+% - /u);
  const steps = await provider.getChildren(deployment);
  assert.equal(steps.length, deployment.operation.steps.length);
  assert.equal(steps[0].contextValue, "tuxletRustOperationStep");
  const interrupted = roots.find((item) => item.operation.status === "interrupted");
  assert.match(interrupted.contextValue, /^tuxletRustInterrupted/u);
});

test("selecting an admin subscription fills the admin pane and opens management", async () => {
  const state = await activateExtension();
  const tux = new Tux(() => locateTux({ extensionPath }));
  const contexts = await tux.run(["context", "list"]);
  const team = contexts.find((value) => value.subscriptionId === contoso);
  state.picks.push((items) => items.find((item) => item.description === contoso));

  await state.run("tuxletRust.selectAdminSubscription");

  assert.equal(state.adminView.description, team.subscriptionName);
  const children = await state.providers.get("tuxletRust.adminVms").getChildren();
  assert.deepEqual(
    children.map((item) => [item.label, item.description]),
    [
      ["Virtual machines", "4"],
      ["Users", "3"],
      ["Open Subscription Management", "VM table and admin actions"]
    ]
  );
  const [panel] = state.panels;
  assert.equal(panel.viewType, "tuxletRust.subscription");
  assert.equal(panel.title, `${team.subscriptionName} | Subscription Management`);
  assert.match(panel.webview.html, /tux-linux-main/u);
  assert.match(panel.webview.html, /Virtual machines \(<span id="vm-count"/u);
});

test("subscription management actions are routed to the CLI and the user is told", async () => {
  const state = await activateExtension();
  await state.run("tuxletRust.manageSubscription", contoso);
  const [panel] = state.panels;
  const tux = new Tux(() => locateTux({ extensionPath }));
  const [vm] = await tux.run(["list", "--subscription", contoso]);

  await panel.send({ action: "restart", resourceId: vm.id });
  assert.match(state.messages.at(-1).text, /^Tuxlet Mock stub: /u);

  state.choices.push("Delete");
  await panel.send({ action: "delete", resourceId: vm.id });
  assert.match(state.messages.at(-1).text, /^Tuxlet Mock stub: /u);
  assert.ok(state.messages.some((value) => value.level === "warning" && value.options?.modal));

  await panel.send({ action: "portal" });
  assert.match(state.opened.at(-1), /portal\.azure\.com.*subscriptions/u);

  await panel.send({ action: "start", resourceId: "missing" });
  assert.equal(state.messages.at(-1).text, "Select a VM from this subscription before managing it.");
});

test("an unmanaged VM opens details with placeholders for its missing Tuxlet fields", async () => {
  const state = await activateExtension();
  await state.run("tuxletRust.manageSubscription", contoso);
  const [subscription] = state.panels;
  const tux = new Tux(() => locateTux({ extensionPath }));
  const unmanaged = (await tux.run(["list", "--subscription", contoso])).find((value) => value.recipe === null);
  assert.ok(unmanaged, "the fixture includes a VM that Tuxlet does not manage");

  await subscription.send({ action: "details", resourceId: unmanaged.id });

  assert.ok(!state.messages.some((value) => value.level === "error"));
  const details = state.panels.at(-1);
  assert.equal(details.title, `${unmanaged.name} | Details`);
  for (const label of ["Recipe", "Context", "Expires"]) {
    assert.match(details.webview.html, new RegExp(`>${label}</div><div class="value">None<`, "u"));
  }
});

test("webview actions report a rejected CLI call instead of dropping it", async () => {
  const state = await activateExtension();
  await state.run("tuxletRust.manageSubscription", contoso);
  const [subscription] = state.panels;
  const roots = await state.providers.get("tuxletRust.environments").getChildren();
  await state.run("tuxletRust.show", roots[0]);
  const details = state.panels.at(-1);
  state.config.cliPath = path.join(extensionPath, "does-not-exist", "tux");

  await subscription.send({ action: "refresh" });
  assert.equal(state.messages.at(-1).level, "error");
  assert.match(state.messages.at(-1).text, /^Tuxlet Mock: The configured tux binary was not found/u);

  const reported = state.messages.length;
  await details.send({ action: "start" });
  assert.equal(state.messages.length, reported + 1);
  assert.match(state.messages.at(-1).text, /^Tuxlet Mock: The configured tux binary was not found/u);
});

test("environment details open a panel whose actions drive the extension", async () => {
  const state = await activateExtension();
  const roots = await state.providers.get("tuxletRust.environments").getChildren();
  const item = roots.find((value) => value.environment.name === "tux-linux-main");
  await state.run("tuxletRust.show", item);
  const [panel] = state.panels;
  assert.equal(panel.viewType, "tuxletRust.environment");
  assert.equal(panel.title, "tux-linux-main | Details");
  assert.match(panel.webview.html, /Connect with VS Code/u);

  await panel.send({ action: "portal" });
  assert.equal(state.opened.at(-1), `https://portal.azure.com/#@/resource${item.environment.id}/overview`);

  await panel.send({ action: "connect" });
  assert.equal(state.terminals.at(-1).options.name, "SSH: tux-linux-main");
});

test("SSH terminal is prepared through the CLI and answers like the mock", async () => {
  const state = await activateExtension();
  const roots = await state.providers.get("tuxletRust.environments").getChildren();
  const item = roots.find((value) => value.environment.name === "tux-linux-main");
  await state.run("tuxletRust.connect", item);
  const { pty } = state.terminals.at(-1).options;
  const output = [];
  let closed = false;
  pty.onDidWrite((text) => output.push(text));
  pty.onDidClose(() => (closed = true));
  pty.open();
  assert.match(output.join(""), /ssh -p 52190 you@tuxlet-tux-linux-main/u);
  assert.match(output.join(""), /you@tux-linux-main:~\$ $/u);
  pty.handleInput("ls\r");
  assert.match(output.join(""), /Tuxlet mock: "ls" was not executed\./u);
  pty.handleInput("exit\r");
  assert.equal(closed, true);
});

test("Connect with VS Code previews the window instead of opening Remote-SSH", async () => {
  const state = await activateExtension();
  const roots = await state.providers.get("tuxletRust.environments").getChildren();
  const item = roots.find((value) => value.environment.name === "tux-linux-main");

  state.picks.push(byLabel(/New Window/u));
  await state.run("tuxletRust.connectVsCode", item);
  assert.equal(state.messages.at(-1).text, "Tuxlet Mock: would open tux-linux-main in a new VS Code window.");

  state.picks.push(byLabel(/Current Window/u));
  await state.run("tuxletRust.connectVsCode", item);
  assert.equal(state.messages.at(-1).text, "Tuxlet Mock: would open tux-linux-main in the current VS Code window.");
  assert.ok(!state.executed.some(([id]) => id === "vscode.openFolder"));
});

test("the doctor command shows the CLI report in a modal", async () => {
  const state = await activateExtension();
  await state.run("tuxletRust.doctor");
  const shown = state.messages.at(-1);
  assert.match(shown.text, /^Tuxlet Mock doctor: \w+/u);
  assert.equal(shown.options.modal, true);
  assert.match(shown.options.detail, /\w+: \w+ - .+/u);
});

test("create validates the name and hands the answers to the CLI", async () => {
  const state = await activateExtension();
  let recipeId;
  state.picks.push((items) => {
    recipeId = items[0].description;
    return items[0];
  });
  state.inputs.push((options) => {
    assert.equal(options.value, `tux-${recipeId}`);
    const invalid = "Use 3-40 lowercase letters, numbers, or hyphens, starting with a letter and not ending with a hyphen.";
    for (const name of ["Bad Name", "ab", "1abc", "trailing-", `a${"b".repeat(40)}`]) {
      assert.equal(options.validateInput(name), invalid, name);
    }
    for (const name of ["good-name", "abc", `a${"b".repeat(39)}`]) {
      assert.equal(options.validateInput(name), undefined, name);
    }
    return "tux-demo-vm";
  });
  state.picks.push((sizes) => sizes[0]);
  await state.run("tuxletRust.create");
  assert.equal(
    state.messages.at(-1).text,
    "Tuxlet Mock stub: captured the create flow for tux-demo-vm; no state or resource was changed."
  );
});

test("unprovision is blocked while dependent VMs exist and succeeds for a full teardown", async () => {
  const state = await activateExtension();
  state.picks.push(byLabel(/^team-dev$/u), byLabel(/Infrastructure only/u));
  await state.run("tuxletRust.unprovision");
  const blocked = state.messages.at(-1);
  assert.equal(blocked.level, "error");
  assert.match(blocked.options.detail, /Blocking VMs:\n.+/u);
  assert.match(blocked.options.detail, /Remove:/u);

  state.picks.push(byLabel(/^team-dev$/u), byLabel(/Full teardown/u));
  state.choices.push("Unprovision");
  await state.run("tuxletRust.unprovision");
  assert.match(state.messages.at(-1).text, /^Tuxlet Mock stub: /u);
  assert.ok(state.messages.some((value) => value.level === "warning" && /Full teardown includes data disk deletion/u.test(value.text)));
});

test("resuming an interrupted deployment calls the CLI and refreshes", async () => {
  const state = await activateExtension();
  const roots = await state.providers.get("tuxletRust.operations").getChildren();
  const interrupted = roots.find((value) => value.operation.status === "interrupted");
  await state.run("tuxletRust.resumeOperation", interrupted);
  assert.match(state.messages.at(-1).text, /^Tuxlet Mock stub: /u);

  const deployment = roots.find((value) => value.operation.deploymentId);
  await state.run("tuxletRust.openDeployment", deployment);
  assert.equal(
    state.opened.at(-1),
    `https://portal.azure.com/#@/resource${deployment.operation.deploymentId}/overview`
  );
});

test("previewing a notice scenario changes the notices context", async () => {
  const state = await activateExtension();
  state.picks.push(byLabel(/No notices/u));
  await state.run("tuxletRust.previewNotices");
  assert.equal(state.context("tuxletRust.hasNotices"), false);

  state.picks.push(byLabel(/Stale cached status/u));
  await state.run("tuxletRust.previewNotices");
  assert.equal(state.context("tuxletRust.hasNotices"), true);
});
