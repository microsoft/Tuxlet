const assert = require("node:assert/strict");
const { execFile, spawnSync } = require("node:child_process");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const vm = require("node:vm");
const { promisify } = require("node:util");

const root = path.resolve(__dirname, "..");
const entryPoint = path.join(root, "packages", "cli", "dist", "index.js");
const subscription = "00000000-0000-0000-0000-000000000101";

test("Tuxlet packages expose tux and contribute the renamed extension and doctor agent", () => {
  const manifests = ["core", "cli", "extension"].map((name) =>
    JSON.parse(fs.readFileSync(path.join(root, "packages", name, "package.json"), "utf8"))
  );
  assert.deepEqual(manifests.map((manifest) => manifest.name), [
    "@tuxlet/mock-core", "@tuxlet/mock-cli", "@tuxlet/mock-extension"
  ]);
  assert.deepEqual(manifests[1].bin, { tux: "dist/index.js" });
  assert.equal(manifests[2].displayName, "Tuxlet (Mock)");
  assert.equal(manifests[2].contributes.viewsContainers.activitybar[0].title, "Tuxlet");
  const agentPath = manifests[2].contributes.chatAgents[0].path;
  assert.equal(agentPath, "./agents/tuxlet-vm-doctor.agent.md");
  assert.ok(fs.readFileSync(path.join(root, "packages", "extension", agentPath), "utf8")
    .includes("Tuxlet VM Doctor"));
  const help = spawnSync(process.execPath, [entryPoint, "help"], { encoding: "utf8" });
  assert.ifError(help.error);
  assert.equal(help.status, 0, help.stderr);
  assert.ok(help.stdout.startsWith("Tuxlet client mock"));
});

function run(...args) {
  const result = spawnSync(process.execPath, [entryPoint, ...args, "--output", "json"], { encoding: "utf8" });
  assert.ifError(result.error);
  return result;
}

function json(...args) {
  const result = run(...args);
  assert.equal(result.status, 0, result.stderr);
  return JSON.parse(result.stdout);
}

function tableOutput(args, columns) {
  const script = `
    const entry = process.argv[2];
    const args = JSON.parse(process.argv[3]);
    process.stdout.columns = Number(process.argv[1]);
    process.argv = [process.execPath, entry, ...args, "--non-interactive"];
    require(entry);
  `;
  const result = spawnSync(process.execPath, [
    "-e", script, String(columns), entryPoint, JSON.stringify(args)
  ], { encoding: "utf8" });
  assert.ifError(result.error);
  assert.equal(result.status, 0, result.stderr);
  assert.equal(result.stderr, "");
  return result.stdout;
}

function colorOutput(args, { stdoutTTY = false, stderrTTY = false, environment = {} } = {}) {
  const script = `
    const entry = process.argv[1];
    const args = JSON.parse(process.argv[2]);
    process.stdout.isTTY = process.argv[3] === "true";
    process.stderr.isTTY = process.argv[4] === "true";
    process.argv = [process.execPath, entry, ...args];
    require(entry);
  `;
  const result = spawnSync(process.execPath, [
    "-e", script, entryPoint, JSON.stringify(args), String(stdoutTTY), String(stderrTTY)
  ], {
    encoding: "utf8",
    env: { ...process.env, TERM: "xterm-256color", NO_COLOR: "", FORCE_COLOR: "0", ...environment }
  });
  assert.ifError(result.error);
  return result;
}

function stripColor(text) {
  return text.replace(/\x1b\[[\d;]*m/g, "");
}

test("CLI colors preserve every table's visible content and narrow-terminal alignment", () => {
  for (const args of [
    ["catalog", "list"], ["context", "list"], ["list"], ["connections", "list"], ["operations", "list"]
  ]) {
    for (const width of [40, 80]) {
      const plain = tableOutput(args, width);
      const colored = tableOutput([...args, "--color", "always"], width);
      assert.match(colored, /\x1b\[1;36m/);
      assert.match(colored, /\x1b\[2m/);
      assert.equal(stripColor(colored), plain);
      assert.ok(stripColor(colored).trimEnd().split("\n").every((line) => line.length <= width));
    }
  }
  const states = tableOutput(["list", "--color", "always"], 80);
  assert.match(states, /\x1b\[32mrunning\x1b\[0m/);
  assert.match(states, /\x1b\[2mdeallocated\x1b\[0m/);
  const operations = tableOutput(["operations", "list", "--color", "always"], 120);
  assert.match(operations, /\x1b\[32msucceeded\x1b\[0m/);
  assert.match(operations, /\x1b\[33minterrupted\x1b\[0m/);
  assert.match(operations, /\x1b\[36mrunning\x1b\[0m/);
});

test("CLI color auto detection honors each stream, NO_COLOR, dumb terminals, and overrides", () => {
  const cases = [
    { options: {}, args: [], stdoutColor: false, stderrColor: false },
    { options: { stdoutTTY: true }, args: [], stdoutColor: true, stderrColor: false },
    { options: { stderrTTY: true }, args: [], stdoutColor: false, stderrColor: true },
    { options: { stdoutTTY: true, stderrTTY: true }, args: [], stdoutColor: true, stderrColor: true },
    { options: { stdoutTTY: true, stderrTTY: true, environment: { NO_COLOR: "1" } }, args: [], stdoutColor: false, stderrColor: false },
    { options: { stdoutTTY: true, stderrTTY: true, environment: { TERM: "dumb" } }, args: [], stdoutColor: false, stderrColor: false },
    { options: { stdoutTTY: true, stderrTTY: true }, args: ["--color", "never"], stdoutColor: false, stderrColor: false },
    { options: { environment: { NO_COLOR: "1", TERM: "dumb" } }, args: ["--color", "always"], stdoutColor: true, stderrColor: true },
    { options: { stdoutTTY: true, stderrTTY: true }, args: ["--non-interactive"], stdoutColor: false, stderrColor: false }
  ];
  for (const { options, args, stdoutColor, stderrColor } of cases) {
    const result = colorOutput(["list", ...args], options);
    assert.equal(result.status, 0, result.stderr);
    assert.equal(result.stdout.includes("\x1b["), stdoutColor);
    assert.equal(result.stderr.includes("\x1b["), stderrColor);
  }
  for (const args of [["--color"], ["--color", "invalid"]]) {
    const result = colorOutput(["list", ...args]);
    assert.equal(result.status, 1);
    assert.match(result.stderr, /--color/);
    assert.equal(result.stdout, "");
  }
});

test("CLI colors distinguish notices and errors while machine-readable output stays clean", () => {
  const options = { stdoutTTY: true, stderrTTY: true };
  const outage = colorOutput(["notices", "list"], options);
  assert.equal(outage.status, 0, outage.stderr);
  assert.match(outage.stdout, /\x1b\[31m\[ERROR \/ ACTIVE\]/);
  assert.match(outage.stdout, /\x1b\[33m\[WARNING \/ ACTIVE\]/);
  const resolved = colorOutput(["notices", "list", "--scenario", "resolved"], options);
  assert.match(resolved.stdout, /\x1b\[32m\[[A-Z]+ \/ RESOLVED\]/);
  const error = colorOutput(["unknown-command"], options);
  assert.equal(error.status, 1);
  assert.match(error.stderr, /\x1b\[31mUnknown command/);
  const help = colorOutput(["help"], options);
  assert.equal(help.status, 0);
  assert.match(help.stdout, /^\x1b\[1;36mTuxlet client mock/);
  for (const format of ["json", "jsonl"]) {
    for (const args of [["list"], ["catalog", "list"], ["notices", "list"]]) {
      const result = colorOutput([...args, "--output", format, "--color", "always"], options);
      assert.equal(result.status, 0, result.stderr);
      assert.equal(result.stderr, "");
      assert.equal(stripColor(result.stdout), result.stdout);
      if (format === "json") JSON.parse(result.stdout);
      else result.stdout.trim().split("\n").forEach((line) => JSON.parse(line));
    }
    const failure = colorOutput(["unknown-command", "--output", format, "--color", "always"], options);
    assert.equal(failure.status, 1);
    assert.doesNotMatch(failure.stderr, /\x1b\[/);
  }
});

test("catalog table fits terminal widths without changing full recipe JSON", () => {
  const recipes = json("catalog", "list");
  for (const columns of [40, 60, 80, 120]) {
    const output = tableOutput(["catalog", "list"], columns);
    const lines = output.trimEnd().split("\n");
    assert.ok(lines.every((line) => line.length <= columns), `Table exceeded ${columns} columns`);
    assert.match(output, /^[ -~\r\n]+$/);
    assert.doesNotMatch(output, /\(index\)|description|regions/);
    const separator = lines.findIndex((line) => /^[- ]+$/.test(line));
    const widths = lines[separator].split("  ").map((cell) => cell.length);
    const cells = widths.map(() => "");
    for (const line of lines.slice(separator + 1)) {
      let offset = 0;
      widths.forEach((width, index) => {
        cells[index] += line.slice(offset, offset + width).trimEnd();
        offset += width + 2;
      });
    }
    assert.deepEqual(cells, [
      recipes.map((recipe) => recipe.id).join(""),
      recipes.map((recipe) => recipe.displayName).join(""),
      recipes.map((recipe) => recipe.operatingSystem).join(""),
      recipes.map((recipe) => recipe.defaultSize).join("")
    ]);
  }
  assert.ok(recipes.every((recipe) => recipe.description && recipe.sizes.length && recipe.regions.length));
  assert.deepEqual(json("catalog", "show", recipes[0].id), recipes[0]);
  const jsonl = spawnSync(process.execPath, [entryPoint, "catalog", "list", "--output", "jsonl"], { encoding: "utf8" });
  assert.ifError(jsonl.error);
  assert.equal(jsonl.status, 0, jsonl.stderr);
  assert.deepEqual(jsonl.stdout.trim().split("\n").map((line) => JSON.parse(line)), recipes);
});

test("all CLI lists share compact ASCII tables and retain machine-readable data", () => {
  const cases = [
    { args: ["context", "list"], keys: ["name", "subscriptionName", "region", "active", "provisioned"] },
    { args: ["list"], keys: ["name", "powerState", "vmSize", "region", "owner"] },
    { args: ["list", "--subscription", subscription], keys: ["name", "powerState", "vmSize", "region", "owner"] },
    { args: ["connections", "list"], keys: ["id", "environment", "localPort", "status", "editor"] },
    { args: ["operations", "list"], keys: ["id", "command", "target", "status", "progress"] }
  ];
  for (const { args, keys } of cases) {
    const records = json(...args);
    for (const columns of [40, 60, 80, 120]) {
      const output = tableOutput(args, columns);
      const lines = output.trimEnd().split("\n");
      assert.ok(lines.every((line) => line.length <= columns), `${args.join(" ")} exceeded ${columns} columns`);
      assert.match(output, /^[ -~\r\n]+$/);
      assert.doesNotMatch(output, /\(index\)|[│┌└]/);
      const separator = lines.findIndex((line) => /^[- ]+$/.test(line));
      assert.ok(separator > 0);
      const widths = lines[separator].split("  ").map((cell) => cell.length);
      assert.equal(widths.length, keys.length);
      const cells = widths.map(() => "");
      for (const line of lines.slice(separator + 1)) {
        let offset = 0;
        widths.forEach((width, index) => {
          cells[index] += line.slice(offset, offset + width).replace(/\s/g, "");
          offset += width + 2;
        });
      }
      assert.deepEqual(cells, keys.map((key) =>
        records.map((record) => String(record[key] ?? "-").replace(/\s/g, "")).join("")
      ));
    }
    const jsonl = spawnSync(process.execPath, [entryPoint, ...args, "--output", "jsonl"], { encoding: "utf8" });
    assert.ifError(jsonl.error);
    assert.equal(jsonl.status, 0, jsonl.stderr);
    assert.equal(jsonl.stderr, "");
    assert.deepEqual(jsonl.stdout.trim().split("\n").map((line) => JSON.parse(line)), records);
  }
  assert.deepEqual(json("list", "--context", "personal-lab"), []);
  const empty = tableOutput(["list", "--context", "personal-lab"], 40);
  assert.match(empty, /No results\./);
  assert.ok(empty.trimEnd().split("\n").every((line) => line.length <= 40));
  assert.doesNotMatch(fs.readFileSync(path.join(root, "packages", "cli", "src", "index.ts"), "utf8"), /console\.table/);
});

test("subscription inventory spans resource groups without changing developer inventory", () => {
  const own = json("list");
  assert.equal(own.length, 2);
  const all = json("list", "--subscription", subscription);
  assert.equal(all.length, 4);
  assert.equal(new Set(all.map((value) => value.resourceGroup)).size, 3);
  assert.ok(all.some((value) => value.context === "unmanaged"));
  assert.deepEqual(json("list", "--context", "personal-lab"), []);
  assert.deepEqual(json("list", "--subscription", "00000000-0000-0000-0000-000000000202"), []);
  assert.equal(run("list", "--subscription", subscription, "--context", "team-dev").status, 1);
  assert.equal(run("list", "--subscription", "missing").status, 1);
  assert.equal(run("list", "--subscription").status, 1);
  assert.equal(run("list", "--context").status, 1);
});

test("admin lifecycle commands accept every inventory resource ID and remain static", () => {
  const before = json("list", "--subscription", subscription);
  for (const environment of before) {
    assert.equal(json("show", environment.id).id, environment.id);
    for (const action of ["start", "stop", "restart", "delete"]) {
      assert.equal(json(action, environment.id, "--yes").status, "stub-only");
    }
  }
  assert.deepEqual(json("list", "--subscription", subscription), before);
});

test("infrastructure-only preview reports blockers and execution fails", () => {
  const plan = json("unprovision", "--context", "team-dev", "--dry-run");
  assert.equal(plan.scope, "infrastructure-only");
  assert.equal(plan.context.subscriptionId, subscription);
  assert.equal(plan.canUnprovision, false);
  assert.equal(plan.blockingVms.length, 3);
  assert.ok(plan.blockingVms.some((id) => id.includes("tuxlet-teammate")));
  assert.equal(run("unprovision", "--context", "team-dev", "--yes").status, 1);
});

test("full teardown includes only context-owned VMs and requires explicit confirmation", () => {
  const before = json("list", "--subscription", subscription);
  const plan = json("unprovision", "--context", "team-dev", "--include-vms", "--dry-run");
  assert.equal(plan.scope, "full");
  assert.equal(plan.canUnprovision, true);
  assert.deepEqual(plan.blockingVms, []);
  assert.ok(plan.removed.some((value) => value.includes("tuxlet-teammate") && value.includes("data disks")));
  assert.ok(!plan.removed.some((value) => value.includes("build-runner")));
  assert.ok(plan.retained.includes("Resource groups"));
  assert.equal(run("unprovision", "--context", "team-dev", "--include-vms").status, 1);
  assert.equal(run("unprovision", "--include-vms", "--yes").status, 1);
  assert.equal(run("unprovision", "--context", "missing", "--include-vms", "--yes").status, 1);
  assert.equal(run("unprovision", "--context", "team-dev", "--subscription", subscription, "--include-vms", "--yes").status, 1);
  assert.equal(json("unprovision", "--context", "team-dev", "--include-vms", "--yes").confirmed, true);
  assert.deepEqual(json("list", "--subscription", subscription), before);
  const empty = json("unprovision", "--context", "personal-lab", "--dry-run");
  assert.deepEqual(empty.removed, []);
  assert.equal(empty.canUnprovision, true);
  assert.equal(run("unprovision", "--context", "personal-lab").status, 1);
});

function extensionHarness(selections = [], confirmation, openExternalResult = true) {
  const commands = new Map();
  const views = new Map();
  const calls = [];
  const warnings = [];
  const errors = [];
  const contexts = new Map();
  const panels = [];
  const externalUrls = [];
  function trackedExecFile(...args) {
    calls.push(args[1]);
    return execFile(...args);
  }
  trackedExecFile[promisify.custom] = (...args) => {
    calls.push(args[1]);
    return promisify(execFile)(...args);
  };
  class EventEmitter {
    listeners = new Set();
    event = (listener) => {
      this.listeners.add(listener);
      return { dispose: () => this.listeners.delete(listener) };
    };
    fire() { for (const listener of this.listeners) listener(); }
    dispose() { this.listeners.clear(); }
  }
  class TreeItem {
    constructor(label) { this.label = label; }
  }
  const vscode = {
    EventEmitter,
    TreeItem,
    TreeItemCollapsibleState: { None: 0, Collapsed: 1 },
    ThemeIcon: class { constructor(id) { this.id = id; } },
    ThemeColor: class {},
    StatusBarAlignment: { Left: 1 },
    ViewColumn: { Active: 1 },
    Uri: { parse: (value) => ({ toString: () => value }) },
    env: {
      async openExternal(uri) { externalUrls.push(uri.toString()); return openExternalResult; }
    },
    commands: {
      registerCommand(name, handler) {
        commands.set(name, handler);
        return { dispose() {} };
      },
      async executeCommand(name, ...args) {
        if (name === "setContext") contexts.set(args[0], args[1]);
        else if (commands.has(name)) return commands.get(name)(...args);
      }
    },
    window: {
      createStatusBarItem: () => ({ show() {}, dispose() {} }),
      registerTreeDataProvider: () => ({ dispose() {} }),
      registerWebviewViewProvider(name, provider) {
        views.set(name, provider);
        return { dispose() {} };
      },
      createWebviewPanel(type, title) {
        let received;
        const panel = {
          type,
          title,
          nextMessage: () => new Promise((resolve) => { received = resolve; }),
          webview: {
            html: "",
            cspSource: "mock:",
            onDidReceiveMessage(handler) { panel.receive = handler; },
            async postMessage(message) { received?.(message); return true; }
          },
          onDidDispose() {}
        };
        panels.push(panel);
        return panel;
      },
      createTreeView(name, options) {
        views.set(name, options.treeDataProvider);
        return { dispose() {} };
      },
      async showQuickPick(items) {
        const selection = selections.shift();
        return selection === undefined ? undefined : items[selection];
      },
      async showWarningMessage(message, options) {
        warnings.push({ message, options });
        return confirmation;
      },
      async showErrorMessage(message, options) { errors.push({ message, options }); },
      async showInformationMessage() {}
    }
  };
  function loadModule(filename) {
    const module = { exports: {} };
    vm.runInNewContext(fs.readFileSync(filename, "utf8"), {
      exports: module.exports,
      module,
      process,
      console,
      require(name) {
        if (name === "vscode") return vscode;
        if (name === "child_process") return { execFile: trackedExecFile };
        if (name.startsWith(".")) return loadModule(path.resolve(path.dirname(filename), `${name}.js`));
        return require(name);
      }
    });
    return module.exports;
  }
  const extension = loadModule(path.join(root, "packages", "extension", "dist", "extension.js"));
  const ready = extension.activate({ extensionPath: path.join(root, "packages", "extension"), subscriptions: [] });
  return { commands, views, calls, warnings, errors, contexts, panels, externalUrls, ready };
}

test("admin pane opens a full subscription VM table and routes row actions by resource ID", async () => {
  const harness = extensionHarness([0], "Delete");
  await harness.ready;
  const provider = harness.views.get("tuxletMock.adminVms");
  assert.equal((await provider.getChildren()).length, 0);
  await harness.commands.get("tuxletMock.selectAdminSubscription")();
  const items = await provider.getChildren();
  assert.equal(items.length, 3);
  assert.equal(items[0].label, "Virtual machines");
  assert.equal(items[0].description, "4");
  assert.equal(items[1].label, "Users");
  assert.equal(items[1].description, "3");
  assert.ok(items[1].tooltip.includes("distinct VM owners"));
  assert.equal((await provider.getChildren(items[0])).length, 0);
  assert.equal(items[2].command.command, "tuxletMock.manageSubscription");
  assert.equal(items[2].command.arguments[0], subscription);
  let refreshed = 0;
  provider.onDidChangeTreeData(() => { refreshed += 1; });
  const panelCount = harness.panels.length;
  await harness.commands.get("tuxletMock.refreshAdmin")();
  assert.equal(refreshed, 1);
  assert.equal(harness.panels.length, panelCount);
  const panel = harness.panels.find((value) => value.type === "tuxletMock.subscription");
  assert.ok(panel.title.includes("Contoso Team Development"));
  assert.equal((panel.webview.html.match(/<tr data-vm-id=/g) ?? []).length, 4);
  assert.ok(panel.webview.html.includes("<table"));
  assert.ok(panel.webview.html.includes("tuxlet-teammate"));
  assert.ok(panel.webview.html.includes("build-runner"));
  assert.ok(panel.webview.html.indexOf('id="service-notices"') > panel.webview.html.indexOf("</table>"));
  const runner = json("list", "--subscription", subscription).find((value) => value.name === "build-runner");
  for (const action of ["start", "stop", "restart", "delete"]) {
    await panel.receive({ action, resourceId: runner.id });
    assert.ok(harness.calls.some((args) => args[1] === action && args[2] === runner.id));
  }
  await panel.receive({ action: "details", resourceId: runner.id });
  assert.ok(harness.panels.at(-1).title.includes("build-runner"));
  await panel.receive({ action: "stop", resourceId: "/subscriptions/other/vm" });
  assert.equal(harness.errors.length, 1);
});

test("subscription management handles empty inventory and scopes teardown to that subscription", async () => {
  const harness = extensionHarness([1, 0, 0], "Unprovision");
  await harness.ready;
  await harness.commands.get("tuxletMock.selectAdminSubscription")();
  const panel = harness.panels.find((value) => value.type === "tuxletMock.subscription");
  assert.ok(panel.webview.html.includes("No VMs in this subscription."));
  const stats = await harness.views.get("tuxletMock.adminVms").getChildren();
  assert.equal(stats[0].description, "0");
  assert.equal(stats[1].description, "0");
  await panel.receive({ action: "unprovision" });
  const execution = harness.calls.find((args) => args[1] === "unprovision" && args.includes("--yes"));
  assert.ok(execution.includes("personal-lab"));
  assert.ok(!execution.includes("team-dev"));
});

test("subscription portal button opens the selected subscription and reports launch failures", async () => {
  for (const [index, id] of [[0, subscription], [1, "00000000-0000-0000-0000-000000000202"]]) {
    const harness = extensionHarness([index], undefined, index === 0);
    await harness.ready;
    await harness.commands.get("tuxletMock.selectAdminSubscription")();
    const panel = harness.panels[0];
    assert.ok(panel.webview.html.includes('data-action="portal">Open Subscription in Azure Portal'));
    await panel.receive({ action: "portal" });
    assert.deepEqual(harness.externalUrls, [`https://portal.azure.com/#@/resource/subscriptions/${id}/overview`]);
    assert.equal(harness.errors.length, index === 0 ? 0 : 1);
  }
});

function tableScriptHarness(html, environments, state = {}) {
  function element(dataset = {}, textContent = "") {
    return {
      dataset, textContent, hidden: false, attributes: {}, listeners: {},
      addEventListener(event, handler) { this.listeners[event] = handler; },
      setAttribute(name, value) { this.attributes[name] = value; },
      click() { this.listeners.click(); }
    };
  }
  const fields = ["name", "powerState", "owner", "resourceGroup", "vmSize", "region"];
  const rows = environments.map((environment) => ({
    ...element({
      vmId: environment.id,
      search: fields.map((field) => environment[field]).join(" ").toLowerCase()
    }),
    cells: fields.map((field) => element({}, environment[field]))
  }));
  const headers = ["VM", "State", "Owner", "Resource group", "Size", "Region"].map((label, index) => {
    const header = element({ sortColumn: String(index), sortLabel: label });
    header.th = element();
    header.indicator = element();
    header.closest = () => header.th;
    header.querySelector = () => header.indicator;
    return header;
  });
  const search = element();
  const count = element();
  const empty = element();
  const body = {
    children: [...rows, empty],
    append(row) { this.children = this.children.filter((value) => value !== row); this.children.push(row); }
  };
  const actions = environments.flatMap((environment) =>
    ["details", "start", "stop", "restart", "delete"].map((action) => element({ action, vmId: environment.id }))
  );
  const posts = [];
  const elements = { "vm-search": search, "vm-count": count, "empty-vms": empty, "vm-rows": body };
  const subscriptionId = html.match(/<body data-subscription-id="([^"]+)"/)[1];
  const script = html.match(/<script nonce="[^"]+">([\s\S]*?)<\/script>/)[1];
  vm.runInNewContext(script, {
    document: {
      body: { dataset: { subscriptionId } },
      getElementById: (id) => elements[id],
      querySelectorAll(selector) {
        if (selector === "[data-notice-action]") return [];
        if (selector === "[data-action]") return actions;
        if (selector === "tbody tr[data-vm-id]") return rows;
        if (selector === "button[data-sort-column]") return headers;
        throw new Error(`Unexpected selector: ${selector}`);
      }
    },
    window: { addEventListener() {} },
    acquireVsCodeApi: () => ({
      getState: () => state.value,
      setState(value) { state.value = JSON.parse(JSON.stringify(value)); },
      postMessage(message) { posts.push(JSON.parse(JSON.stringify(message))); }
    })
  });
  return {
    headers, count, empty, actions, posts,
    search(query) { search.value = query; search.listeners.input(); },
    visible: () => body.children.filter((row) => row.dataset?.vmId && !row.hidden)
  };
}

test("admin table sorts, searches all displayed fields, and preserves full-ID row actions", async () => {
  const harness = extensionHarness([0]);
  await harness.ready;
  await harness.commands.get("tuxletMock.selectAdminSubscription")();
  const html = harness.panels[0].webview.html;
  const environments = json("list", "--subscription", subscription);
  const table = tableScriptHarness(html, environments);
  const names = () => table.visible().map((row) => row.cells[0].textContent);
  assert.deepEqual(names(), ["build-runner", "tux-kernel-lab", "tux-linux-main", "tux-teammate"]);
  table.headers[0].click();
  assert.deepEqual(names(), ["tux-teammate", "tux-linux-main", "tux-kernel-lab", "build-runner"]);
  assert.equal(table.headers[0].th.attributes["aria-sort"], "descending");
  table.headers[4].click();
  assert.deepEqual(table.visible().map((row) => row.cells[4].textContent), [
    "Standard_D8s_v5", "Standard_D8s_v5", "Standard_D16s_v5", "Standard_D32s_v5"
  ]);
  for (const [query, expected] of [
    ["TEAMMATE WESTUS3", ["tux-teammate"]],
    ["build-team@", ["build-runner"]],
    ["deallocated", ["tux-kernel-lab"]],
    ["tuxlet-dieter d16", ["tux-linux-main"]],
    ["no-such-vm", []]
  ]) {
    table.search(query);
    assert.deepEqual(names(), expected);
    assert.equal(table.count.textContent, `${expected.length} of 4`);
    assert.equal(table.empty.hidden, expected.length !== 0);
  }
  table.search("");
  assert.equal(table.count.textContent, "4 of 4");
  const runner = environments.find((value) => value.name === "build-runner");
  table.actions.find((button) => button.dataset.action === "stop" && button.dataset.vmId === runner.id).click();
  assert.deepEqual(table.posts.at(-1), { action: "stop", resourceId: runner.id });
});

test("admin table retains search and sort on refresh, scopes state, and handles empty inventory", async () => {
  const harness = extensionHarness([0]);
  await harness.ready;
  await harness.commands.get("tuxletMock.selectAdminSubscription")();
  const panel = harness.panels[0];
  const environments = json("list", "--subscription", subscription);
  const state = {};
  const first = tableScriptHarness(panel.webview.html, environments, state);
  first.headers[4].click();
  first.headers[4].click();
  first.search("tux");
  const ids = first.visible().map((row) => row.dataset.vmId);
  let sidebarRefreshes = 0;
  harness.views.get("tuxletMock.adminVms").onDidChangeTreeData(() => { sidebarRefreshes += 1; });
  await panel.receive({ action: "refresh" });
  assert.equal(sidebarRefreshes, 1);
  const refreshed = tableScriptHarness(panel.webview.html, environments, state);
  assert.deepEqual(refreshed.visible().map((row) => row.dataset.vmId), ids);
  assert.equal(refreshed.headers[4].th.attributes["aria-sort"], "descending");
  assert.equal(refreshed.count.textContent, "3 of 4");
  assert.equal(state.value.query, "tux");
  const otherHtml = panel.webview.html.replace(`data-subscription-id="${subscription}"`, 'data-subscription-id="other"');
  const other = tableScriptHarness(otherHtml, environments, state);
  assert.equal(other.count.textContent, "4 of 4");
  assert.equal(state.value.query, "");
  const empty = tableScriptHarness(otherHtml, [], {});
  assert.equal(empty.count.textContent, "0 of 0");
  assert.equal(empty.empty.hidden, false);
});

test("unprovision UI previews the CLI plan and confirms full teardown", async () => {
  const harness = extensionHarness([0, 1], "Unprovision");
  await harness.ready;
  await harness.commands.get("tuxletMock.unprovision")();
  assert.equal(harness.warnings.length, 1);
  assert.ok(harness.warnings[0].options.detail.includes(subscription));
  assert.ok(harness.warnings[0].options.detail.includes("data disks"));
  assert.ok(harness.warnings[0].options.detail.includes("Retain:"));
  const calls = harness.calls.filter((args) => args[1] === "unprovision");
  assert.equal(calls.length, 2);
  assert.ok(calls[0].includes("--dry-run"));
  assert.ok(calls[1].includes("--include-vms") && calls[1].includes("--yes"));
});

test("unprovision UI cancellation and blocked plans never execute teardown", async () => {
  for (const selections of [[], [0], [0, 1]]) {
    const harness = extensionHarness(selections);
    await harness.ready;
    await harness.commands.get("tuxletMock.unprovision")();
    assert.ok(!harness.calls.some((args) => args.includes("--yes")));
  }
  const blocked = extensionHarness([0, 0], "Unprovision");
  await blocked.ready;
  await blocked.commands.get("tuxletMock.unprovision")();
  assert.equal(blocked.errors.length, 1);
  assert.equal(blocked.warnings.length, 0);
  assert.ok(!blocked.calls.some((args) => args.includes("--yes")));
});

test("notice CLI scenarios are scoped and machine output remains clean", () => {
  const outage = json("notices", "list");
  assert.equal(outage.state, "fresh");
  assert.equal(outage.mock, true);
  assert.equal(outage.notices.length, 3);
  assert.deepEqual(outage.notices.map((value) => value.severity), ["error", "warning", "info"]);
  const lab = json("notices", "list", "--context", "personal-lab");
  assert.ok(!lab.notices.some((value) => value.kind === "maintenance"));
  const runner = json("list", "--subscription", subscription).find((value) => value.context === "unmanaged");
  assert.ok(!json("notices", "list", "--id", runner.id).notices.some((value) => value.kind === "maintenance"));
  assert.equal(json("notices", "list", "--scenario", "announcement").notices[0].revision, 1);
  assert.equal(json("notices", "list", "--scenario", "announcement-updated").notices[0].revision, 2);
  const recovery = json("notices", "list", "--scenario", "resolved").notices[0];
  assert.equal(recovery.status, "resolved");
  assert.equal(recovery.severity, "info");
  assert.equal(json("notices", "list", "--scenario", "stale").state, "stale");
  const unavailable = json("notices", "list", "--scenario", "unavailable");
  assert.equal(unavailable.state, "unavailable");
  assert.equal(unavailable.lastCheckedAt, null);
  assert.deepEqual(unavailable.notices, []);
  assert.deepEqual(json("notices", "list", "--scenario", "clear").notices, []);
  for (const args of [
    ["--context", "team-dev", "--subscription", subscription],
    ["--id", runner.id, "--context", "team-dev"],
    ["--subscription"], ["--id"], ["--scenario"], ["--scenario", "invalid"]
  ]) {
    assert.equal(run("notices", "list", ...args).status, 1);
  }
  assert.equal(run("list").stderr, "");
});

test("CLI banner warnings stay on stderr and do not change command results", () => {
  function plain(...args) {
    const result = spawnSync(process.execPath, [entryPoint, ...args], { encoding: "utf8" });
    assert.ifError(result.error);
    assert.equal(result.status, 0, result.stderr);
    return result;
  }
  const list = plain("list");
  assert.ok(list.stderr.includes("Service incident"));
  assert.ok(!list.stderr.includes("Subscription administration preview"));
  assert.ok(list.stdout.includes("tux-linux-main"));
  assert.equal(plain("list", "--non-interactive").stderr, "");
  assert.equal(plain("list", "--output", "jsonl").stderr, "");
  assert.equal(plain("list", "--scenario", "clear").stderr, "");
  assert.ok(plain("notices", "list", "--scenario", "announcement").stdout.includes("Subscription administration"));
  assert.ok(plain("notices", "list", "--scenario", "unavailable").stdout.includes("Service status unavailable"));
});

test("service banner updates below common actions without rebuilding VM details", { timeout: 5000 }, async () => {
  const harness = extensionHarness();
  await harness.ready;
  const provider = harness.views.get("tuxletMock.notices");
  const view = { webview: { html: "", onDidReceiveMessage() {} } };
  provider.resolveWebviewView(view);
  assert.ok(view.webview.html.includes("Service incident"));
  assert.ok(view.webview.html.includes("View all notices (3)"));
  assert.ok(!view.webview.html.includes('data-notice-action="dismiss"'));
  assert.equal(harness.contexts.get("tuxletMock.hasNotices"), true);
  await provider.handleMessage({ noticeAction: "dismiss", id: "mock-operator-outage", revision: 1 });
  assert.ok(view.webview.html.includes("Service incident"));
  await provider.handleMessage({ noticeAction: "expand" });
  assert.ok(view.webview.html.includes("Subscription administration preview"));
  await provider.handleMessage({ noticeAction: "dismiss", id: "mock-admin-announcement", revision: 1 });
  assert.ok(!view.webview.html.includes("Subscription administration preview"));
  const environment = json("list")[0];
  assert.ok(!(await provider.environmentBanner(environment.id)).includes("Subscription administration preview"));
  await harness.commands.get("tuxletMock.show")({ environment });
  assert.ok(harness.panels[0].webview.html.includes("notice-banner error"));
  assert.ok(harness.panels[0].webview.html.includes("Service incident"));
  assert.ok(harness.panels[0].webview.html.includes("Connect with VS Code"));
  const panel = harness.panels[0];
  const original = panel.webview.html;
  const noticePosition = original.indexOf('id="service-notices"');
  assert.ok(noticePosition > original.indexOf('data-action="portal"'));
  assert.ok(noticePosition > original.indexOf('data-action="restart"'));
  assert.ok(noticePosition < original.indexOf('aria-labelledby="details-heading"'));
  const next = panel.nextMessage();
  await provider.handleMessage({ noticeAction: "expand" });
  const message = await next;
  assert.equal(message.type, "service-notices");
  assert.ok(message.html.includes("Service incident"));
  assert.equal(panel.webview.html, original);
});

test("service banner preview handles dismissals by revision, stale, unavailable, and clear states", async () => {
  const selections = [1, 2, 4, 5, 6];
  const harness = extensionHarness(selections);
  await harness.ready;
  const provider = harness.views.get("tuxletMock.notices");
  const view = { webview: { html: "", onDidReceiveMessage() {} } };
  provider.resolveWebviewView(view);
  await harness.commands.get("tuxletMock.previewNotices")();
  await provider.handleMessage({ noticeAction: "dismiss", id: "mock-admin-announcement", revision: 1 });
  assert.equal(harness.contexts.get("tuxletMock.hasNotices"), false);
  await harness.commands.get("tuxletMock.previewNotices")();
  assert.equal(harness.contexts.get("tuxletMock.hasNotices"), true);
  assert.ok(view.webview.html.includes("Updated: subscription administration preview"));
  await harness.commands.get("tuxletMock.previewNotices")();
  assert.ok(view.webview.html.includes("Cached - status may have changed"));
  await harness.commands.get("tuxletMock.previewNotices")();
  assert.ok(view.webview.html.includes("Service status unavailable"));
  assert.ok(!view.webview.html.includes("Service incident"));
  await harness.commands.get("tuxletMock.previewNotices")();
  assert.equal(harness.contexts.get("tuxletMock.hasNotices"), false);
});

test("admin pane and commands are contributed to the extension UI", () => {
  const manifest = JSON.parse(fs.readFileSync(path.join(root, "packages", "extension", "package.json"), "utf8"));
  assert.ok(manifest.contributes.views.tuxletMock.some((view) => view.id === "tuxletMock.adminVms"));
  for (const command of ["tuxletMock.selectAdminSubscription", "tuxletMock.manageSubscription", "tuxletMock.refreshAdmin", "tuxletMock.unprovision"]) {
    assert.ok(manifest.contributes.commands.some((value) => value.command === command));
    assert.ok(manifest.contributes.menus["view/title"].some((value) =>
      value.command === command && value.when === "view == tuxletMock.adminVms"
    ));
  }
});
