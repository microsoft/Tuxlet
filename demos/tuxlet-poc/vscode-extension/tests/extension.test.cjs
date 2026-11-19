"use strict";

const assert = require("node:assert/strict");
const { EventEmitter } = require("node:events");
const Module = require("node:module");
const path = require("node:path");
const test = require("node:test");
const { isDeepStrictEqual } = require("node:util");

const packageJson = require("../package.json");
const { Tux } = require("../dist/tux.js");

const extensionPath = path.resolve(__dirname, "..");
const contoso = "00000000-0000-0000-0000-000000000101";
const lab = "00000000-0000-0000-0000-000000000202";
const teamGroup = `/subscriptions/${contoso}/resourceGroups/rg-tuxlet-team-dev`;
const startedAt = "2026-11-04T17:00:00Z";

function vm(name, overrides = {}) {
  return {
    id: `${teamGroup}/providers/Microsoft.Compute/virtualMachines/${name}`,
    name,
    context: "team-dev",
    resourceGroup: "rg-tuxlet-team-dev",
    region: "westus3",
    recipe: "ubuntu-dev",
    vmSize: "Standard_D4s_v5",
    powerState: "running",
    createdAt: "2026-11-01T17:00:00Z",
    expiresAt: "2026-12-01T17:00:00Z",
    owner: "you@contoso.test",
    ...overrides
  };
}

const environments = [
  vm("tux-linux-main"),
  vm("tux-gpu", { powerState: "deallocated", recipe: "ubuntu-gpu", vmSize: "Standard_NC4as_T4_v3" })
];

const subscriptionVms = {
  [contoso]: [
    ...environments,
    vm("tux-alex", { owner: "Alex@contoso.test" }),
    vm("tux-sam", { owner: "sam@contoso.test", powerState: "deallocated" })
  ],
  [lab]: []
};

const contexts = [
  { name: "team-dev", subscriptionId: contoso, subscriptionName: "Contoso Engineering", resourceGroup: "rg-tuxlet-team-dev", region: "westus3", provisioned: true, active: true },
  { name: "team-test", subscriptionId: contoso, subscriptionName: "Contoso Engineering", resourceGroup: "rg-tuxlet-team-test", region: "eastus2", provisioned: true, active: false },
  { name: "personal-lab", subscriptionId: lab, subscriptionName: "Personal Lab", resourceGroup: "rg-tuxlet-lab", region: "eastus", provisioned: false, active: false }
];

const recipes = [
  { id: "ubuntu-dev", displayName: "Ubuntu developer", description: "Ubuntu 24.04 with build tools.", defaultSize: "Standard_D4s_v5", sizes: ["Standard_D4s_v5", "Standard_D8s_v5"], regions: ["westus3"] },
  { id: "ubuntu-gpu", displayName: "Ubuntu GPU", description: "Ubuntu 24.04 with CUDA.", defaultSize: "Standard_NC4as_T4_v3", sizes: ["Standard_NC4as_T4_v3"], regions: ["westus3"] }
];

function deployment(name) {
  return { deploymentName: name, deploymentId: `${teamGroup}/providers/Microsoft.Resources/deployments/${name}` };
}

function step(label, resourceType, status) {
  return { label, resourceType, status, detail: status === "succeeded" ? "Created" : status === "running" ? "In progress" : "Waiting" };
}

const operations = [
  { id: "op-start-gpu", command: "start", target: "tux-gpu", status: "running", startedAt, detail: "Starting tux-gpu." },
  {
    id: "op-create-main", command: "create", target: "tux-linux-main", status: "succeeded", startedAt, detail: "Created tux-linux-main.",
    progress: 100, currentStep: "Completed", ...deployment("tux-create-tux-linux-main"),
    steps: [step("Network interface", "Microsoft.Network/networkInterfaces", "succeeded"), step("Virtual machine", "Microsoft.Compute/virtualMachines", "succeeded")]
  },
  {
    id: "op-create-sam", command: "create", target: "tux-sam", status: "interrupted", startedAt, detail: "The CLI exited before the deployment finished.",
    progress: 50, currentStep: "Virtual machine", ...deployment("tux-create-tux-sam"),
    steps: [step("Network interface", "Microsoft.Network/networkInterfaces", "succeeded"), step("Virtual machine", "Microsoft.Compute/virtualMachines", "running")]
  },
  ...Array.from({ length: 6 }, (_, index) => ({
    id: `op-history-${index}`, command: "stop", target: "tux-linux-main", status: "succeeded", startedAt, detail: "Stopped tux-linux-main."
  }))
];

const announcement = {
  id: "image-refresh",
  revision: 2,
  kind: "announcement",
  severity: "info",
  status: "active",
  title: "New Ubuntu image available",
  message: "Recreate environments to pick up the November image.",
  affectedOperations: ["create"],
  scope: { subscriptionId: contoso },
  startsAt: "2026-11-01T00:00:00Z",
  updatedAt: "2026-11-02T00:00:00Z",
  expiresAt: "2026-12-01T00:00:00Z",
  detailsUrl: "https://status.contoso.test/notices/image-refresh"
};

const nameOf = (id) => id.split("/").at(-1);
const capitalize = (value) => `${value[0].toUpperCase()}${value.slice(1)}`;

// Azure-shaped answers for every command the extension sends; no tux process is spawned.
function respond(args, world) {
  const [command, sub] = args;
  switch (command) {
    case "version":
      return { cli: "0.1.0", core: "0.1.0", protocol: "2", mode: "azure", capabilities: { ssh: true, rdp: true, standalone: true } };
    case "options":
      return sub === "yubikeys" ? { busIds: ["1-2"] } : { admin: world.admin };
    case "notices":
      if (sub === "list") {
        return { ...world.feed, notices: world.feed.notices.filter((notice) => world.dismissed.get(notice.id) !== notice.revision) };
      }
      if (sub === "dismiss") {
        world.dismissed.set(args[2], Number(args[4]));
        return { message: `Dismissed ${args[2]}.` };
      }
      if (sub === "reset") {
        world.dismissed.clear();
        return { message: "Notice dismissals were reset." };
      }
      break;
    case "list":
      return sub === "--subscription" ? subscriptionVms[args[2]] ?? [] : environments;
    case "operations":
      if (sub === "list") return operations;
      if (sub === "show") {
        const operation = operations.find((value) => value.id === args[2]);
        return { ...operation, progress: 60, currentStep: "Waiting for VM agent" };
      }
      if (sub === "resume") return { message: `Resumed ${args[2]}; its Azure deployment is running again.` };
      break;
    case "context":
      if (sub === "list") return contexts;
      if (sub === "use") return { message: `Active context: ${args[2]}.` };
      break;
    case "catalog":
      if (sub === "list") return recipes;
      break;
    case "create":
      return { message: `Creating ${args[args.indexOf("--name") + 1]}. Track it with tux operations show op-create-new.` };
    case "start":
    case "stop":
    case "restart":
      return { message: `${capitalize(command)} requested for ${nameOf(args[1])}.` };
    case "delete":
      return { message: `Deleted ${nameOf(args[1])}; its disk/NIC delete policies applied.` };
    case "doctor":
      return {
        overall: "healthy",
        checks: [
          { name: "Azure CLI", status: "pass", detail: "Signed in as you@contoso.test" },
          { name: "Context", status: "pass", detail: "team-dev in westus3" }
        ]
      };
    case "connect":
      return {
        nextAction: "connect",
        sshHost: `tuxlet-${nameOf(args[1])}`,
        localPort: 52190,
        sshConfigFile: "C:\\Users\\you\\.tuxlet\\ssh\\config",
        status: "ready"
      };
    case "rdp":
      return {
        nextAction: "rdp", sshHost: `tuxlet-${nameOf(args[1])}`, localPort: 53200, address: "127.0.0.1:53200", status: "ready",
        ...(args.includes("--yubikey") ? { yubikey: { id: "yubi-session", status: "ready" } } : {})
      };
    case "yubikey":
      return { id: "yubi-session", resourceId: args[1], kind: "yubikey", status: "ready" };
    case "connections":
      if (sub === "list") return [
        { id: "yubi-session", resourceId: environments[0].id, kind: "yubikey", status: "ready" },
        { id: "other-vm-session", resourceId: environments[1].id, kind: "yubikey", status: "ready" },
        { id: "ssh-session", resourceId: environments[0].id, kind: "ssh", status: "ready" }
      ];
      if (sub === "close") return { id: args[2], status: "closed" };
      break;
    case "unprovision": {
      const context = contexts.find((value) => value.name === args[args.indexOf("--context") + 1]);
      const includeVms = args.includes("--include-vms");
      const execute = args.includes("--yes");
      const vms = context.provisioned ? subscriptionVms[context.subscriptionId].filter((value) => value.context === context.name) : [];
      const infrastructure = context.provisioned
        ? [`${teamGroup}/providers/Microsoft.Network/bastionHosts/tuxlet-bastion`, `${teamGroup}/providers/Microsoft.Network/virtualNetworks/tuxlet-vnet`]
        : [];
      const canUnprovision = includeVms || vms.length === 0;
      return {
        command: "unprovision",
        status: execute ? "succeeded" : "dry-run",
        context,
        scope: includeVms ? "context including VMs" : "infrastructure only",
        consequences: [...(includeVms ? vms.map((value) => value.id) : []), ...infrastructure],
        retained: ["Bootstrap/API resource group", "Data disks not marked Delete by Azure"],
        blockingVms: includeVms ? [] : vms.map((value) => value.id),
        canUnprovision,
        message: execute ? `Unprovisioned ${context.name}.` : "Preview the owned resources carefully."
      };
    }
  }
  throw new Error(`Unexpected tux command: ${args.join(" ")}`);
}

let restoreCli;

// Any real tux spawn is a test bug; individual tests replace this with a recording fake.
require("node:child_process").execFile = () => {
  throw new Error("Tests must not spawn the tux binary.");
};

function installCli({ admin = true, feed = { state: "disabled", lastCheckedAt: null, notices: [] }, ...overrides } = {}) {
  restoreCli?.();
  const saved = Tux.prototype.run;
  const calls = [];
  const world = { admin, feed, dismissed: new Map() };
  Tux.prototype.run = async function (args, options) {
    calls.push(args);
    options?.onProgress?.(`Working on ${args[0]}`);
    const override = overrides[args[0]];
    return structuredClone(override ? override(args, world) : respond(args, world));
  };
  restoreCli = () => {
    Tux.prototype.run = saved;
    restoreCli = undefined;
  };
  return {
    calls,
    world,
    called: (...expected) => calls.some((args) => isDeepStrictEqual(args, expected))
  };
}

test.afterEach(() => restoreCli?.());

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
  const webview = () => {
    const listeners = [];
    return {
      listeners,
      webview: {
        html: "",
        options: {},
        cspSource: "vscode-resource:",
        onDidReceiveMessage: (listener) => {
          listeners.push(listener);
          return disposable;
        }
      },
      send: (value) => Promise.all(listeners.map((listener) => listener(value)))
    };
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
      registerWebviewViewProvider: (id, provider) => {
        state.webviewViews.push(id);
        state.webviewProviders.set(id, provider);
        return disposable;
      },
      createWebviewPanel: (viewType, title) => {
        const view = webview();
        const panel = {
          viewType,
          title,
          posted: [],
          webview: {
            ...view.webview,
            postMessage: async (value) => {
              panel.posted.push(value);
              return true;
            }
          },
          onDidDispose: () => disposable,
          send: view.send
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
      createOutputChannel: (name, options) => (state.log = {
        name,
        options,
        lines: [],
        shown: 0,
        info(message) { this.lines.push(["info", message]); },
        warn(message) { this.lines.push(["warn", message]); },
        error(message) { this.lines.push(["error", message]); },
        show() { this.shown += 1; },
        dispose() {}
      }),
      withProgress: async (options, task) => {
        const entry = { title: options.title, location: options.location, reports: [] };
        state.progress.push(entry);
        return task({ report: (value) => entry.reports.push(value.message) });
      }
    },
    createWebviewView: webview
  };
}

const originalLoad = Module._load;
Module._load = function (request, ...rest) {
  if (request === "vscode") return current.vscode;
  if (request === "os") return { ...require("node:os"), platform: () => current.platform };
  if (request === "child_process") return {
    ...originalLoad.call(this, request, ...rest),
    spawn(file, args, options) {
      const state = current;
      const call = { file, args, options, unreferenced: false };
      state.spawns.push(call);
      const child = new EventEmitter();
      child.unref = () => { call.unreferenced = true; };
      setImmediate(() => state.spawnError ? child.emit("error", state.spawnError) : child.emit("spawn"));
      return child;
    }
  };
  return originalLoad.call(this, request, ...rest);
};

/** Activates the compiled extension; `cli: false` keeps the real CLI client (for binary-discovery failures). */
async function activateExtension({ config = {}, choices = [], cli = {}, platform = "win32", spawnError } = {}) {
  const state = {
    config,
    platform,
    spawnError,
    spawns: [],
    commands: new Map(),
    providers: new Map(),
    webviewViews: [],
    webviewProviders: new Map(),
    panels: [],
    terminals: [],
    messages: [],
    progress: [],
    opened: [],
    executed: [],
    picks: [],
    inputs: [],
    choices
  };
  restoreCli?.();
  if (cli) state.cli = installCli(cli);
  state.vscode = createVscode(state);
  current = state;
  for (const file of ["extension", "notices", "pages"]) delete require.cache[require.resolve(`../dist/${file}.js`)];
  const extension = require("../dist/extension.js");
  const subscriptions = [];
  await extension.activate({ extensionPath, subscriptions });
  state.run = (id, ...args) => state.commands.get(id)(...args);
  state.context = (key) => state.executed.filter(([id, name]) => id === "setContext" && name === key).at(-1)?.[2];
  return state;
}

const byLabel = (pattern) => (items) => items.find((item) => pattern.test(item.label ?? item));

async function environmentItem(state, name = "tux-linux-main") {
  const roots = await state.providers.get("tuxletPoc.environments").getChildren();
  return roots.find((value) => value.environment.name === name);
}

test("activation registers every contributed command and view with tuxletPoc ids", async () => {
  const state = await activateExtension();
  const contributed = packageJson.contributes.commands.map((command) => command.command);
  assert.equal(contributed.length, 25);
  for (const id of contributed) {
    assert.ok(id.startsWith("tuxletPoc."), `${id} uses the tuxletPoc prefix`);
    assert.ok(state.commands.has(id), `${id} is registered`);
  }
  assert.equal(state.commands.size, contributed.length);
  const views = packageJson.contributes.views.tuxletPoc.map((view) => view.id);
  assert.equal(views.length, 4);
  for (const id of views.filter((value) => value !== "tuxletPoc.notices")) {
    assert.ok(state.providers.has(id), `${id} has a tree provider`);
  }
  assert.deepEqual(state.webviewViews, ["tuxletPoc.notices"]);
  assert.deepEqual(Object.keys(packageJson.contributes.configuration.properties), [
    "tuxletPoc.configPath",
    "tuxletPoc.catalogPath",
    "tuxletPoc.cliPath"
  ]);
  assert.equal(packageJson.contributes.chatAgents, undefined);
});

test("activation verifies the Azure protocol first and identifies Azure in the status bar", async () => {
  const state = await activateExtension();
  assert.deepEqual(state.cli.calls, [["version"], ["options", "admin"], ["notices", "list"]]);
  assert.equal(state.status.text, "$(beaker) Tuxlet PoC");
  assert.equal(state.status.command, "tuxletPoc.switchContext");
  assert.match(state.status.tooltip, /Azure/u);
  assert.equal(state.adminView.description, "Select a subscription");
  assert.equal(state.context("tuxletPoc.isAdmin"), true);
  assert.equal(state.context("tuxletPoc.hasNotices"), false);
  assert.ok(state.executed.every(([id, name]) => id !== "setContext" || ["tuxletPoc.isAdmin", "tuxletPoc.hasNotices"].includes(name)));
});

test("CLI calls carry JSON flags and configured paths, and stay blocked until verified", async () => {
  const childProcess = require("node:child_process");
  const saved = childProcess.execFile;
  const fixed = ["--output", "json", "--non-interactive", "--color", "never", "--config", "C:\\private\\config.json", "--catalog", "C:\\private\\catalog.json"];
  const world = { admin: false, feed: { state: "disabled", lastCheckedAt: null, notices: [] }, dismissed: new Map() };
  let version = respond(["version"], world);
  const spawned = [];
  let early;
  childProcess.execFile = (binary, args, _options, callback) => {
    spawned.push({ binary, args });
    const command = args.slice(fixed.length);
    // Views ask for data as soon as they show, before activation has verified the CLI.
    if (command[0] === "version") {
      early ??= Promise.all(["environments", "operations"].map((view) => current.providers.get(`tuxletPoc.${view}`).getChildren())).then(
        (value) => ({ value }),
        (error) => ({ error })
      );
    }
    const result = command[0] === "version" ? version : respond(command, world);
    setImmediate(() => callback(null, JSON.stringify(result), ""));
  };
  try {
    const config = {
      cliPath: path.join(extensionPath, "package.json"),
      configPath: "C:\\private\\config.json",
      catalogPath: "C:\\private\\catalog.json"
    };
    let state = await activateExtension({ config, cli: false });
    assert.equal(state.messages.length, 0);
    assert.deepEqual(await early, { value: [[], []] });
    assert.deepEqual(state.log.lines.filter(([level]) => level === "error"), []);
    assert.deepEqual(spawned.map(({ args }) => args.slice(fixed.length)), [["version"], ["options", "admin"], ["notices", "list"]]);
    for (const { binary, args } of spawned) {
      assert.equal(binary, config.cliPath);
      assert.deepEqual(args.slice(0, fixed.length), fixed);
    }

    spawned.length = 0;
    version = { protocol: "1", mode: "mock" };
    state = await activateExtension({ config, cli: false });
    assert.match(state.messages.at(-1).text, /Incompatible CLI protocol/u);
    await state.run("tuxletPoc.doctor");
    assert.match(state.messages.at(-1).text, /^Tuxlet PoC: CLI protocol is not verified/u);
    assert.deepEqual(spawned.map(({ args }) => args.slice(fixed.length)), [["version"]]);

    spawned.length = 0;
    version = { ...respond(["version"], world), capabilities: { progressEvents: true } };
    state = await activateExtension({ config, cli: false });
    assert.deepEqual(spawned[0].args, [...fixed, "version"]);
    assert.deepEqual(spawned[1].args, [...fixed.slice(0, 5), "--progress-events", ...fixed.slice(5), "options", "admin"]);
    assert.ok(state.log.lines.some(([level, line]) => level === "info" && line === "$ tux options admin"));
  } finally {
    childProcess.execFile = saved;
  }
});

test("an incompatible CLI protocol stops activation before data or mutation calls", async () => {
  for (const version of [{ protocol: "1", mode: "mock" }, { protocol: "2", mode: "mock" }, { protocol: "1", mode: "azure" }]) {
    const state = await activateExtension({ cli: { version: () => version } });
    assert.match(state.messages.at(-1).text, /^Tuxlet PoC: Incompatible CLI protocol/u);
    assert.deepEqual(state.messages.at(-1).buttons, ["Open Settings", "Show Logs"]);
    assert.deepEqual(state.cli.calls, [["version"]]);
    assert.equal(state.context("tuxletPoc.isAdmin"), undefined);
  }
});

test("activation offers to open settings when the tux binary cannot be found", async () => {
  const missing = path.join(extensionPath, "does-not-exist", "tux");
  const state = await activateExtension({ config: { cliPath: missing }, choices: ["Open Settings"], cli: false });
  assert.equal(state.messages.length, 1);
  assert.equal(state.messages[0].level, "error");
  assert.match(state.messages[0].text, /^Tuxlet PoC: The configured tux binary was not found/u);
  assert.deepEqual(state.messages[0].buttons, ["Open Settings", "Show Logs"]);
  assert.deepEqual(state.executed.at(-1), ["workbench.action.openSettings", "tuxletPoc.cliPath"]);
});

test("administrative views stay hidden unless the capability check succeeds", async () => {
  let state = await activateExtension({ cli: { admin: false } });
  assert.equal(state.context("tuxletPoc.isAdmin"), false);

  state = await activateExtension({ cli: { options: () => { throw new Error("Azure denied the capability check."); } } });
  assert.equal(state.context("tuxletPoc.isAdmin"), false);
  assert.ok(state.messages.some((value) =>
    value.level === "warning" && value.text === "Administrative views are unavailable: Azure denied the capability check."
  ));
});

test("the environments tree lists VMs with eight detail rows each", async () => {
  const state = await activateExtension();
  const provider = state.providers.get("tuxletPoc.environments");
  const roots = await provider.getChildren();
  assert.deepEqual(roots.map((item) => item.label), ["tux-linux-main", "tux-gpu"]);
  const [first] = roots;
  assert.equal(first.contextValue, "tuxletEnvironment");
  assert.equal(first.id, first.environment.id);
  assert.equal(first.description, "running - ubuntu-dev");
  assert.equal(first.iconPath.id, "vm-running");
  const details = await provider.getChildren(first);
  assert.deepEqual(
    details.map((item) => item.label),
    ["Power state", "VM size", "Recipe", "Region", "Resource group", "Owner", "Expires", "Resource ID"]
  );
  assert.equal(details.at(-1).description, first.environment.id);
  assert.ok(state.cli.called("list"));
});

test("the operations tree reconciles pending operations and shows at most eight", async () => {
  const state = await activateExtension();
  const provider = state.providers.get("tuxletPoc.operations");
  const roots = await provider.getChildren();
  assert.equal(roots.length, 8);
  assert.deepEqual(state.cli.calls.filter((args) => args[1] === "show"), [["operations", "show", "op-start-gpu"]]);

  const running = roots.find((item) => item.operation.id === "op-start-gpu");
  assert.equal(running.description, "60% - Waiting for VM agent");
  assert.equal(running.contextValue, "tuxletInterruptedOperation");

  const deployed = roots.find((item) => item.operation.id === "op-create-main");
  assert.equal(deployed.contextValue, "tuxletDeploymentOperation");
  assert.match(deployed.description, /^\d+% - /u);
  const steps = await provider.getChildren(deployed);
  assert.equal(steps.length, deployed.operation.steps.length);
  assert.equal(steps[0].contextValue, "tuxletOperationStep");

  const interrupted = roots.find((item) => item.operation.status === "interrupted");
  assert.equal(interrupted.contextValue, "tuxletInterruptedDeploymentOperation");
  assert.equal(roots.find((item) => item.operation.id === "op-history-0").contextValue, "tuxletOperation");
});

test("selecting an admin subscription fills the admin pane and opens management", async () => {
  const state = await activateExtension();
  state.picks.push((items) => {
    assert.deepEqual(items.map((item) => item.description), [contoso, lab]);
    return items.find((item) => item.description === contoso);
  });

  await state.run("tuxletPoc.selectAdminSubscription");

  assert.equal(state.adminView.description, "Contoso Engineering");
  assert.ok(state.cli.called("notices", "list", "--subscription", contoso));
  const children = await state.providers.get("tuxletPoc.adminVms").getChildren();
  assert.deepEqual(
    children.map((item) => [item.label, item.description]),
    [
      ["Virtual machines", "4"],
      ["Users", "3"],
      ["Open Subscription Management", "VM table and admin actions"]
    ]
  );
  const [panel] = state.panels;
  assert.equal(panel.viewType, "tuxletPoc.subscription");
  assert.equal(panel.title, "Contoso Engineering | Subscription Management");
  assert.match(panel.webview.html, /tux-linux-main/u);
  assert.match(panel.webview.html, /tux-alex/u);
  assert.match(panel.webview.html, /Virtual machines \(<span id="vm-count"[^>]*>4 of 4/u);
});

test("subscription management actions are routed to the CLI and the user is told", async () => {
  const state = await activateExtension();
  await state.run("tuxletPoc.manageSubscription", contoso);
  const [panel] = state.panels;
  const vm = subscriptionVms[contoso].find((value) => value.name === "tux-alex");

  await panel.send({ action: "restart", resourceId: vm.id });
  assert.ok(state.cli.called("restart", vm.id));
  assert.equal(state.messages.at(-1).text, "Restart requested for tux-alex.");

  state.choices.push("Delete");
  await panel.send({ action: "delete", resourceId: vm.id });
  assert.ok(state.messages.some((value) => value.level === "warning" && value.options?.modal && /^Delete tux-alex\?/u.test(value.text)));
  assert.ok(state.cli.called("delete", vm.id, "--yes"));
  assert.equal(state.messages.at(-1).text, "Deleted tux-alex; its disk/NIC delete policies applied.");

  await panel.send({ action: "stop", resourceId: vm.id });
  assert.ok(state.cli.called("stop", vm.id));

  const listed = state.cli.calls.filter((args) => isDeepStrictEqual(args, ["list", "--subscription", contoso])).length;
  await panel.send({ action: "refresh" });
  assert.equal(state.cli.calls.filter((args) => isDeepStrictEqual(args, ["list", "--subscription", contoso])).length, listed + 1);
  assert.deepEqual(state.executed.at(-1), ["tuxletPoc.refreshAdmin"]);

  await panel.send({ action: "portal" });
  assert.equal(state.opened.at(-1), `https://portal.azure.com/#@/resource/subscriptions/${contoso}/overview`);

  await panel.send({ action: "start", resourceId: "missing" });
  assert.equal(state.messages.at(-1).text, "Select a VM from this subscription before managing it.");
});

test("subscription management rejects a subscription outside your contexts", async () => {
  const state = await activateExtension();
  await state.run("tuxletPoc.manageSubscription", "unknown");
  assert.equal(state.messages.at(-1).text, 'Tuxlet PoC: Subscription "unknown" was not found in your contexts.');
  assert.deepEqual(state.messages.at(-1).buttons, ["Show Logs"]);
  assert.equal(state.panels.length, 0);
});

test("environment details open a panel whose actions drive the extension", async () => {
  const state = await activateExtension();
  const item = await environmentItem(state);
  await state.run("tuxletPoc.show", item);
  const [panel] = state.panels;
  assert.equal(panel.viewType, "tuxletPoc.environment");
  assert.equal(panel.title, "tux-linux-main | Details");
  assert.match(panel.webview.html, /Connect with VS Code/u);

  await panel.send({ action: "portal" });
  assert.equal(state.opened.at(-1), `https://portal.azure.com/#@/resource${item.environment.id}/overview`);

  await panel.send({ action: "connect" });
  assert.equal(state.terminals.at(-1).options.name, "SSH: tux-linux-main");

  state.picks.push(byLabel(/New Window/u));
  await panel.send({ action: "connect-vscode" });
  assert.equal(state.executed.at(-1)[0], "vscode.openFolder");

  await panel.send({ action: "start" });
  assert.ok(state.cli.called("start", item.environment.id));
  assert.equal(state.messages.at(-1).text, "Start requested for tux-linux-main.");
});

test("Open SSH Terminal runs native ssh with the CLI-prepared configuration", async () => {
  let state = await activateExtension();
  const item = await environmentItem(state);
  await state.run("tuxletPoc.connect", item);
  assert.ok(state.cli.called("connect", item.environment.id, "--prepare", "--editor", "vscode"));
  const { options } = state.terminals.at(-1);
  assert.equal(options.name, "SSH: tux-linux-main");
  assert.equal(options.shellPath, "ssh");
  assert.deepEqual(options.shellArgs, ["-F", "C:\\Users\\you\\.tuxlet\\ssh\\config", "tuxlet-tux-linux-main"]);
  assert.equal(options.pty, undefined);

  state = await activateExtension({ cli: { connect: () => ({ nextAction: "connect", sshHost: "tuxlet-tux-linux-main", localPort: 52190 }) } });
  await state.run("tuxletPoc.connect", item);
  assert.equal(state.messages.at(-1).text, "Tuxlet PoC: CLI returned no SSH configuration file.");
  assert.equal(state.terminals.length, 0);
});

test("Connect with VS Code opens Remote-SSH in a new or the current window", async () => {
  const state = await activateExtension();
  const item = await environmentItem(state);
  const remote = "vscode-remote://ssh-remote+tuxlet-tux-linux-main/";

  state.picks.push(byLabel(/New Window/u));
  await state.run("tuxletPoc.connectVsCode", item);
  const [newId, newUri, newOptions] = state.executed.at(-1);
  assert.equal(newId, "vscode.openFolder");
  assert.equal(newUri.value, remote);
  assert.deepEqual(newOptions, { forceNewWindow: true });

  state.picks.push(byLabel(/Current Window/u));
  await state.run("tuxletPoc.connectVsCode", item);
  const [currentId, currentUri, currentOptions] = state.executed.at(-1);
  assert.equal(currentId, "vscode.openFolder");
  assert.equal(currentUri.value, remote);
  assert.deepEqual(currentOptions, { forceReuseWindow: true });

  const prepared = state.cli.calls.filter((args) => args[0] === "connect").length;
  state.picks.push(undefined);
  await state.run("tuxletPoc.connectVsCode", item);
  assert.equal(state.cli.calls.filter((args) => args[0] === "connect").length, prepared);
});

test("Open Remote Desktop launches MSTSC without hiding its desktop window", async () => {
  const state = await activateExtension();
  const item = await environmentItem(state);
  await state.run("tuxletPoc.rdp", item);
  assert.ok(state.cli.called("rdp", item.environment.id, "--prepare"));
  assert.deepEqual(state.spawns, [{
    file: "mstsc.exe",
    args: ["/v:127.0.0.1:53200"],
    options: { detached: true, stdio: "ignore", windowsHide: false },
    unreferenced: true
  }]);
  const shown = state.messages.at(-1);
  assert.match(shown.text, /Remote Desktop opened.*127\.0\.0\.1:53200/u);
  assert.notEqual(shown.options?.modal, true);
});

test("Remote Desktop on other platforms keeps the manual endpoint fallback", async () => {
  const state = await activateExtension({ platform: "linux" });
  await state.run("tuxletPoc.rdp", await environmentItem(state));
  assert.equal(state.spawns.length, 0);
  const shown = state.messages.at(-1);
  assert.match(shown.text, /^RDP is ready at 127\.0\.0\.1:53200\./u);
  assert.equal(shown.options.modal, true);
});

test("Remote Desktop launch errors offer the prepared endpoint without claiming success", async () => {
  const state = await activateExtension({ spawnError: new Error("spawn mstsc.exe ENOENT") });
  await state.run("tuxletPoc.rdp", await environmentItem(state));
  assert.equal(state.messages.at(-1).level, "error");
  assert.match(state.messages.at(-1).text, /mstsc\.exe.*127\.0\.0\.1:53200/u);
  assert.ok(!state.messages.some(({ text }) => /Remote Desktop opened/u.test(text)));
});

test("missing RDP endpoints and failed preparation never launch MSTSC", async () => {
  for (const rdp of [
    () => ({ status: "ready" }),
    () => { throw new Error("RDP tunnel failed."); }
  ]) {
    const state = await activateExtension({ cli: { rdp } });
    await state.run("tuxletPoc.rdp", await environmentItem(state));
    assert.equal(state.spawns.length, 0);
    assert.equal(state.messages.at(-1).level, "error");
  }
});

test("YubiKey forwarding auto-selects one CLI-discovered key and reports its session", async () => {
  const state = await activateExtension();
  const item = await environmentItem(state);
  await state.run("tuxletPoc.yubikey", item);
  assert.ok(state.cli.called("options", "yubikeys"));
  assert.ok(state.cli.called("yubikey", item.environment.id, "--bus-id", "1-2"));
  assert.match(state.messages.at(-1).text, /YubiKey forwarding is ready/u);
  assert.match(state.messages.at(-1).text, /yubi-session/u);
  assert.deepEqual(state.progress.at(-1).reports, ["Working on yubikey"]);
});

test("RDP with YubiKey uses a native picker and passes the selected bus to the CLI", async () => {
  const state = await activateExtension({
    cli: { options: (args) => args[1] === "yubikeys" ? { busIds: ["1-2", "2-3"] } : { admin: true } }
  });
  const item = await environmentItem(state);
  state.picks.push((items) => {
    assert.deepEqual(items.map((item) => item.label), ["1-2", "2-3"]);
    return items[1];
  });
  await state.run("tuxletPoc.rdpYubikey", item);
  assert.ok(state.cli.called("rdp", item.environment.id, "--prepare", "--yubikey", "--bus-id", "2-3"));
  assert.equal(state.spawns.at(-1).file, "mstsc.exe");
  assert.deepEqual(state.spawns.at(-1).args, ["/v:127.0.0.1:53200"]);
  assert.match(state.messages.at(-1).text, /Remote Desktop opened.*127\.0\.0\.1:53200/u);
  assert.match(state.messages.at(-1).text, /yubi-session/u);
});

test("cancelling YubiKey selection never forwards or prepares RDP", async () => {
  const state = await activateExtension({
    cli: { options: (args) => args[1] === "yubikeys" ? { busIds: ["1-2", "2-3"] } : { admin: true } }
  });
  const item = await environmentItem(state);
  for (const command of ["tuxletPoc.yubikey", "tuxletPoc.rdpYubikey"]) {
    state.picks.push(undefined);
    await state.run(command, item);
  }
  assert.ok(!state.cli.calls.some(([command]) => ["yubikey", "rdp"].includes(command)));
  assert.equal(state.spawns.length, 0);
});

test("YubiKey discovery and forwarding failures never report a ready connection", async () => {
  let state = await activateExtension({
    cli: { options: (args) => {
      if (args[1] === "yubikeys") throw new Error("No shared YubiKey found.");
      return { admin: true };
    } }
  });
  let item = await environmentItem(state);
  await state.run("tuxletPoc.rdpYubikey", item);
  assert.ok(!state.cli.calls.some(([command]) => command === "rdp"));
  assert.equal(state.messages.at(-1).text, "Tuxlet PoC: No shared YubiKey found.");

  for (const [command, cliCommand] of [["tuxletPoc.yubikey", "yubikey"], ["tuxletPoc.rdpYubikey", "rdp"]]) {
    state = await activateExtension({ cli: { [cliCommand]: () => { throw new Error("Guest FIDO2 probe failed."); } } });
    item = await environmentItem(state);
    await state.run(command, item);
    assert.equal(state.messages.at(-1).level, "error");
    assert.match(state.messages.at(-1).text, /Guest FIDO2 probe failed/u);
    assert.ok(!state.messages.some(({ text }) => /is ready/u.test(text)));
    assert.equal(state.spawns.length, 0);
  }
});

test("an empty YubiKey discovery result cannot start forwarding", async () => {
  const state = await activateExtension({
    cli: { options: (args) => args[1] === "yubikeys" ? { busIds: [] } : { admin: true } }
  });
  await state.run("tuxletPoc.yubikey", await environmentItem(state));
  assert.equal(state.messages.at(-1).level, "error");
  assert.match(state.messages.at(-1).text, /No supported, shared, unattached YubiKey/u);
  assert.ok(!state.cli.calls.some(([command]) => command === "yubikey"));
});

test("stopping YubiKey forwarding closes only the selected VM's YubiKey session", async () => {
  const state = await activateExtension();
  const item = await environmentItem(state);
  await state.run("tuxletPoc.stopYubikey", item);
  assert.ok(state.cli.called("connections", "list"));
  assert.deepEqual(
    state.cli.calls.filter(([command, sub]) => command === "connections" && sub === "close"),
    [["connections", "close", "yubi-session"]]
  );
  assert.match(state.messages.at(-1).text, /YubiKey forwarding stopped/u);
});

test("multiple YubiKey sessions require selection and cancellation closes nothing", async () => {
  const state = await activateExtension({
    cli: { connections: (args) => args[1] === "list" ? [
      { id: "first", resourceId: environments[0].id.toUpperCase(), kind: "yubikey", status: "ready" },
      { id: "second", resourceId: environments[0].id, kind: "yubikey", status: "ready" },
      { id: "other-vm", resourceId: environments[1].id, kind: "yubikey", status: "ready" }
    ] : {} }
  });
  const item = await environmentItem(state);
  state.picks.push(undefined);
  await state.run("tuxletPoc.stopYubikey", item);
  assert.ok(!state.cli.calls.some(([command, sub]) => command === "connections" && sub === "close"));
  state.picks.push((items) => {
    assert.deepEqual(items.map((item) => item.label), ["first", "second"]);
    return items[1];
  });
  await state.run("tuxletPoc.stopYubikey", item);
  assert.ok(state.cli.called("connections", "close", "second"));
});

test("stopping when no YubiKey sessions exist does not close any other connection", async () => {
  const state = await activateExtension({ cli: { connections: () => [] } });
  await state.run("tuxletPoc.stopYubikey", await environmentItem(state));
  assert.match(state.messages.at(-1).text, /No YubiKey forwarding sessions found/u);
  assert.ok(!state.cli.calls.some(([command, sub]) => command === "connections" && sub === "close"));
});

test("YubiKey actions are available from the VM details page and context menu", async () => {
  const state = await activateExtension();
  const item = await environmentItem(state);
  await state.run("tuxletPoc.show", item);
  const panel = state.panels.at(-1);
  for (const [action, command] of [
    ["yubikey", "tuxletPoc.yubikey"],
    ["rdp-yubikey", "tuxletPoc.rdpYubikey"],
    ["stop-yubikey", "tuxletPoc.stopYubikey"]
  ]) {
    assert.ok(packageJson.contributes.menus["view/item/context"].some((item) => item.command === command));
    assert.ok(panel.webview.html.includes(`data-action="${action}"`));
    await panel.send({ action });
  }
  assert.ok(state.cli.called("yubikey", item.environment.id, "--bus-id", "1-2"));
  assert.ok(state.cli.called("rdp", item.environment.id, "--prepare", "--yubikey", "--bus-id", "1-2"));
  assert.ok(state.cli.called("connections", "close", "yubi-session"));
});

test("the doctor command shows the CLI report in a modal", async () => {
  const state = await activateExtension();
  await state.run("tuxletPoc.doctor");
  const shown = state.messages.at(-1);
  assert.equal(shown.text, "Tuxlet PoC doctor: healthy");
  assert.equal(shown.options.modal, true);
  assert.equal(shown.options.detail, "Azure CLI: pass - Signed in as you@contoso.test\nContext: pass - team-dev in westus3");
});

test("create validates the name and hands the answers to the CLI", async () => {
  const state = await activateExtension();
  state.picks.push((items) => {
    assert.deepEqual(items.map((item) => item.description), ["ubuntu-dev", "ubuntu-gpu"]);
    return items[0];
  });
  state.inputs.push((options) => {
    assert.equal(options.value, "tux-ubuntu-dev");
    assert.equal(options.validateInput("Bad Name"), "Use 3-41 lowercase letters, numbers, or hyphens.");
    assert.equal(options.validateInput("good-name"), undefined);
    return "tux-demo-vm";
  });
  state.picks.push((sizes, options) => {
    assert.equal(options.placeHolder, "Standard_D4s_v5");
    return sizes[1];
  });
  await state.run("tuxletPoc.create");
  assert.ok(state.cli.called("create", "--recipe", "ubuntu-dev", "--name", "tux-demo-vm", "--size", "Standard_D8s_v5"));
  assert.equal(state.messages.at(-1).text, "Creating tux-demo-vm. Track it with tux operations show op-create-new.");
});

test("switching context activates it through the CLI and refreshes", async () => {
  const state = await activateExtension();
  state.picks.push((items) => {
    assert.equal(items[0].description, "active");
    assert.match(items[2].detail, / - not provisioned$/u);
    return items.find((item) => item.label === "team-test");
  });
  await state.run("tuxletPoc.switchContext");
  assert.ok(state.cli.called("context", "use", "team-test"));
  assert.ok(state.executed.some(([id]) => id === "tuxletPoc.refreshAdmin"));
  assert.equal(state.messages.at(-1).text, "Active context: team-test.");
});

test("unprovision is blocked while dependent VMs exist and succeeds for a full teardown", async () => {
  const state = await activateExtension();
  state.picks.push(byLabel(/^team-dev$/u), byLabel(/Infrastructure only/u));
  await state.run("tuxletPoc.unprovision");
  const blocked = state.messages.at(-1);
  assert.equal(blocked.level, "error");
  assert.equal(blocked.options.modal, true);
  assert.match(blocked.options.detail, /Blocking VMs:\n.+virtualMachines\/tux-linux-main/u);
  assert.match(blocked.options.detail, /Remove:\n- .+bastionHosts\/tuxlet-bastion/u);
  assert.ok(state.cli.called("unprovision", "--context", "team-dev", "--dry-run"));

  state.picks.push(byLabel(/^team-dev$/u), byLabel(/Full teardown/u));
  state.choices.push("Unprovision");
  await state.run("tuxletPoc.unprovision");
  const confirm = state.messages.find((value) => value.level === "warning" && /^Unprovision team-dev\?/u.test(value.text));
  assert.match(confirm.text, /disk\/NIC delete policies apply/u);
  assert.match(confirm.options.detail, /Azure mode: confirmed execution deletes the listed resources\.$/u);
  assert.ok(state.cli.called("unprovision", "--context", "team-dev", "--include-vms", "--dry-run"));
  assert.ok(state.cli.called("unprovision", "--context", "team-dev", "--include-vms", "--yes"));
  assert.equal(state.messages.at(-1).text, "Unprovisioned team-dev.");

  state.picks.push(byLabel(/^personal-lab$/u), byLabel(/Infrastructure only/u));
  await state.run("tuxletPoc.unprovision");
  assert.match(state.messages.at(-1).options.detail, /Remove:\n- Nothing provisioned\.\n/u);
  assert.ok(!state.cli.called("unprovision", "--context", "personal-lab", "--yes"));
});

test("resuming an interrupted deployment calls the CLI and refreshes", async () => {
  const state = await activateExtension();
  const roots = await state.providers.get("tuxletPoc.operations").getChildren();
  const interrupted = roots.find((value) => value.operation.status === "interrupted");
  await state.run("tuxletPoc.resumeOperation", interrupted);
  assert.ok(state.cli.called("operations", "resume", "op-create-sam"));
  assert.equal(state.messages.at(-1).text, "Resumed op-create-sam; its Azure deployment is running again.");

  await state.run("tuxletPoc.openDeployment", interrupted);
  assert.equal(
    state.opened.at(-1),
    `https://portal.azure.com/#@/resource${interrupted.operation.deploymentId}/overview`
  );

  await state.run("tuxletPoc.openDeployment", roots.find((value) => !value.operation.deploymentId));
  assert.equal(state.messages.at(-1).text, "This operation does not have an Azure deployment.");
});

test("service notices follow the CLI feed, dismissals, and reset", async () => {
  const state = await activateExtension({ cli: { feed: { state: "fresh", lastCheckedAt: startedAt, notices: [announcement] } } });
  assert.equal(state.context("tuxletPoc.hasNotices"), true);

  const view = state.vscode.createWebviewView();
  state.webviewProviders.get("tuxletPoc.notices").resolveWebviewView(view);
  assert.match(view.webview.html, /New Ubuntu image available/u);
  assert.doesNotMatch(view.webview.html, /preview/iu);

  await view.send({ noticeAction: "details", id: announcement.id });
  assert.equal(state.opened.at(-1), announcement.detailsUrl);

  const item = await environmentItem(state);
  await state.run("tuxletPoc.show", item);
  const [panel] = state.panels;
  assert.ok(state.cli.called("notices", "list", "--id", item.environment.id));
  assert.match(panel.webview.html, /data-notice-action="dismiss"/u);

  await panel.send({ noticeAction: "dismiss", id: announcement.id, revision: announcement.revision });
  assert.ok(state.cli.called("notices", "dismiss", announcement.id, "--revision", "2"));
  assert.equal(state.context("tuxletPoc.hasNotices"), false);
  assert.deepEqual(panel.posted.at(-1), { type: "service-notices", html: "" });

  await state.run("tuxletPoc.resetNoticeDismissals");
  assert.ok(state.cli.called("notices", "reset"));
  assert.equal(state.context("tuxletPoc.hasNotices"), true);
});

test("an unavailable notice feed stays visible while a disabled one is hidden", async () => {
  let state = await activateExtension({ cli: { feed: { state: "unavailable", lastCheckedAt: null, notices: [] } } });
  assert.equal(state.context("tuxletPoc.hasNotices"), true);

  state = await activateExtension({ cli: { feed: { state: "fresh", lastCheckedAt: startedAt, notices: [] } } });
  assert.equal(state.context("tuxletPoc.hasNotices"), false);

  state = await activateExtension();
  assert.equal(state.context("tuxletPoc.hasNotices"), false);
});

test("long-running actions show the CLI's steps in a progress notification", async () => {
  const state = await activateExtension();
  const item = await environmentItem(state);
  await state.run("tuxletPoc.start", item);
  assert.deepEqual(state.progress.at(-1), { title: "Tuxlet PoC: starting tux-linux-main", location: 15, reports: ["Working on start"] });
  await state.run("tuxletPoc.connect", item);
  assert.equal(state.progress.at(-1).title, "Tuxlet PoC: connecting to tux-linux-main");
  assert.deepEqual(state.progress.at(-1).reports, ["Working on connect"]);
  await state.run("tuxletPoc.rdp", item);
  assert.equal(state.progress.at(-1).title, "Tuxlet PoC: preparing Remote Desktop to tux-linux-main");
  await state.run("tuxletPoc.doctor");
  assert.equal(state.progress.at(-1).title, "Tuxlet PoC: running doctor checks");
  state.choices.push("Delete");
  await state.run("tuxletPoc.delete", item);
  assert.equal(state.progress.at(-1).title, "Tuxlet PoC: deleting tux-linux-main");
  assert.equal(state.progress.length, 5);
});

test("failures from commands and panels are logged and offer to open the log", async () => {
  const state = await activateExtension({ cli: { start: () => { throw new Error("VM is locked."); } } });
  assert.equal(state.log.name, "Tuxlet PoC");
  assert.deepEqual(state.log.options, { log: true });
  const item = await environmentItem(state);
  state.choices.push("Show Logs");
  await state.run("tuxletPoc.start", item);
  const shown = state.messages.at(-1);
  assert.equal(shown.level, "error");
  assert.equal(shown.text, "Tuxlet PoC: VM is locked.");
  assert.deepEqual(shown.buttons, ["Show Logs"]);
  await new Promise(setImmediate);
  assert.equal(state.log.shown, 1);
  assert.ok(state.log.lines.some(([level, line]) => level === "error" && line === "VM is locked."));

  await state.run("tuxletPoc.show", item);
  await state.panels.at(-1).send({ action: "start" });
  assert.equal(state.messages.at(-1).text, "Tuxlet PoC: VM is locked.");

  await state.run("tuxletPoc.showLogs");
  assert.equal(state.log.shown, 2);
});

test("the operations tree shares one in-flight CLI fetch until the next refresh", async () => {
  const state = await activateExtension();
  const provider = state.providers.get("tuxletPoc.operations");
  const fetches = () => state.cli.calls.filter((args) => isDeepStrictEqual(args, ["operations", "list"])).length;
  const [first, second] = await Promise.all([provider.getChildren(), provider.getChildren()]);
  assert.equal(fetches(), 1);
  assert.equal(first.length, second.length);
  await provider.getChildren();
  assert.equal(fetches(), 2);
  const stale = provider.getChildren();
  provider.refresh();
  await Promise.all([stale, provider.getChildren()]);
  assert.equal(fetches(), 4);
});