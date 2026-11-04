"use strict";

const assert = require("node:assert/strict");
const { mkdtempSync, writeFileSync, rmSync } = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const test = require("node:test");

const { Tux, TuxError, locateTux, summarizeSubscription } = require("../dist/tux.js");

const extensionPath = path.resolve(__dirname, "..");
const contoso = "00000000-0000-0000-0000-000000000101";
const lab = "00000000-0000-0000-0000-000000000202";

// These tests drive the real tux binary, so they cover the contract the extension relies on.
const tux = new Tux(() => locateTux({ extensionPath }));

test("locateTux prefers the setting, then TUX_CLI_PATH, then the workspace build", () => {
  const dir = mkdtempSync(path.join(os.tmpdir(), "tux-locate-"));
  try {
    const fake = path.join(dir, "tux-fake");
    writeFileSync(fake, "");
    assert.equal(locateTux({ configured: fake, extensionPath, env: { TUX_CLI_PATH: "/does/not/exist" } }), fake);
    assert.equal(locateTux({ extensionPath, env: { TUX_CLI_PATH: fake } }), fake);
    assert.match(locateTux({ extensionPath, env: {} }), /target[\\/](release|debug)[\\/]tux(\.exe)?$/u);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("locateTux explains how to fix a missing binary", () => {
  assert.throws(
    () => locateTux({ configured: path.join(os.tmpdir(), "no-such-tux"), extensionPath, env: {} }),
    /configured tux binary was not found/u
  );
  assert.throws(
    () => locateTux({ extensionPath: path.join(os.tmpdir(), "no-such-extension", "vscode-extension"), env: {} }),
    /cargo build --release[\s\S]*tuxletRust\.cliPath[\s\S]*TUX_CLI_PATH/u
  );
});

test("a missing binary rejects instead of throwing synchronously", async () => {
  const broken = new Tux(() => {
    throw new TuxError("no binary");
  });
  await assert.rejects(broken.run(["list"]), /no binary/u);
});

test("list returns the signed-in user's environments", async () => {
  const environments = await tux.run(["list"]);
  assert.ok(environments.length > 0);
  for (const environment of environments) {
    for (const field of ["id", "name", "powerState", "recipe", "vmSize", "region", "resourceGroup", "owner", "expiresAt"]) {
      assert.equal(typeof environment[field], "string", `${environment.name}.${field}`);
    }
  }
});

test("list --subscription summarizes VMs and distinct owners", async () => {
  const team = await tux.run(["list", "--subscription", contoso]);
  assert.equal(team.length, 4);
  assert.deepEqual(summarizeSubscription(team), { virtualMachines: 4, users: 3 });

  const personal = await tux.run(["list", "--subscription", lab]);
  assert.deepEqual(personal, []);
  assert.deepEqual(summarizeSubscription(personal), { virtualMachines: 0, users: 0 });
});

test("summarizeSubscription compares owners case-insensitively", () => {
  const owner = (value) => ({ owner: value });
  assert.deepEqual(summarizeSubscription([owner("A@x.test"), owner("a@x.test "), owner("")]), {
    virtualMachines: 3,
    users: 1
  });
});

test("context list and catalog list expose what the pickers need", async () => {
  const contexts = await tux.run(["context", "list"]);
  assert.ok(contexts.some((value) => value.active));
  for (const context of contexts) {
    for (const field of ["name", "subscriptionId", "subscriptionName", "region", "resourceGroup"]) {
      assert.equal(typeof context[field], "string", `${context.name}.${field}`);
    }
  }
  assert.ok(new Set(contexts.map((value) => value.subscriptionId)).size >= 2);

  const recipes = await tux.run(["catalog", "list"]);
  assert.ok(recipes.length > 0);
  for (const recipe of recipes) {
    assert.ok(recipe.id && recipe.displayName && recipe.description);
    assert.ok(recipe.sizes.includes(recipe.defaultSize), `${recipe.id} default size is offered`);
  }
});

test("operations list includes deployment steps and an interrupted operation", async () => {
  const operations = await tux.run(["operations", "list"]);
  const deployment = operations.find((value) => value.deploymentId);
  assert.ok(deployment, "a deployment-backed operation exists");
  assert.ok(deployment.steps.length > 1);
  assert.equal(typeof deployment.progress, "number");
  assert.ok(operations.some((value) => value.status === "interrupted"));
  assert.ok(operations.some((value) => value.status === "succeeded"));
});

test("doctor reports an overall status and named checks", async () => {
  const report = await tux.run(["doctor"]);
  assert.equal(typeof report.overall, "string");
  assert.ok(report.checks.length > 0);
  for (const check of report.checks) assert.ok(check.name && check.status && check.detail);
});

test("connect --prepare is flagged as a mock so the extension does not open Remote-SSH", async () => {
  const [first] = await tux.run(["list"]);
  const running = (await tux.run(["list"])).find((value) => value.powerState === "running") ?? first;
  const prepared = await tux.run(["connect", running.id, "--prepare", "--editor", "vscode"]);
  assert.equal(prepared.mock, true);
  assert.equal(typeof prepared.sshHost, "string");
  assert.ok(prepared.sshHost.length > 0);
  assert.equal(typeof prepared.localPort, "number");
});

test("lifecycle commands return a message to show the user", async () => {
  const environments = await tux.run(["list"]);
  const stopped = environments.find((value) => value.powerState !== "running");
  const running = environments.find((value) => value.powerState === "running");
  for (const [action, environment] of [["stop", running], ["start", stopped ?? running], ["restart", running]]) {
    const result = await tux.run([action, environment.id]);
    assert.equal(typeof result.message, "string", action);
    assert.ok(result.message.length > 0, action);
  }
  const deleted = await tux.run(["delete", running.id, "--yes"]);
  assert.ok(deleted.message.length > 0);
});

test("create and context use succeed with the flags the extension passes", async () => {
  const [recipe] = await tux.run(["catalog", "list"]);
  const created = await tux.run(["create", "--recipe", recipe.id, "--name", "tux-extension-test", "--size", recipe.defaultSize]);
  assert.ok(created.message.includes("tux-extension-test") || created.message.length > 0);
  const [context] = await tux.run(["context", "list"]);
  assert.ok((await tux.run(["context", "use", context.name])).message);
});

test("operations resume reports on an interrupted operation", async () => {
  const interrupted = (await tux.run(["operations", "list"])).find((value) => value.status === "interrupted");
  assert.ok((await tux.run(["operations", "resume", interrupted.id])).message);
});

test("unprovision maps CLI consequences to the plan the Admin flow displays", async () => {
  const blocked = await tux.unprovision("team-dev", false, false);
  assert.equal(blocked.canUnprovision, false);
  assert.equal(blocked.blockingVms.length, 3);
  assert.ok(Array.isArray(blocked.removed));
  assert.ok(Array.isArray(blocked.retained));

  const full = await tux.unprovision("team-dev", true, false);
  assert.equal(full.canUnprovision, true);
  assert.equal(full.scope, "full");
  assert.ok(full.removed.length > 0);

  const executed = await tux.unprovision("team-dev", true, true);
  assert.equal(executed.canUnprovision, true);
  assert.ok(executed.message.length > 0);

  const empty = await tux.unprovision("personal-lab", false, false);
  assert.deepEqual(empty.removed, []);
});

test("notice scenarios drive the banner states", async () => {
  const feed = (scenario, ...scope) => tux.run(["notices", "list", ...scope, "--scenario", scenario]);

  const outage = await feed("outage", "--subscription", contoso);
  assert.equal(outage.state, "fresh");
  assert.ok(outage.notices.some((value) => value.kind === "outage" && value.status === "active"));
  assert.ok(outage.notices.some((value) => value.scope.subscriptionId === contoso));

  const clear = await feed("clear", "--context", "team-dev");
  assert.equal(clear.state, "fresh");
  assert.deepEqual(clear.notices, []);

  assert.equal((await feed("stale", "--context", "team-dev")).state, "stale");
  assert.equal((await feed("unavailable", "--context", "team-dev")).state, "unavailable");
  assert.ok((await feed("resolved", "--context", "team-dev")).notices.some((value) => value.status === "resolved"));

  const updated = await feed("announcement-updated", "--context", "team-dev");
  const original = await feed("announcement", "--context", "team-dev");
  const announcement = updated.notices.find((value) => value.kind === "announcement");
  assert.ok(announcement);
  assert.ok(announcement.revision > original.notices.find((value) => value.id === announcement.id).revision);
});

test("notices can be scoped to a single VM by resource id", async () => {
  const [environment] = await tux.run(["list"]);
  const feed = await tux.run(["notices", "list", "--id", environment.id, "--scenario", "outage"]);
  assert.equal(feed.state, "fresh");
  assert.ok(Array.isArray(feed.notices));
});

test("a domain error rejects with a clean message and exit code 1", async () => {
  await assert.rejects(tux.run(["start", "/subscriptions/none/resourceGroups/none/providers/Microsoft.Compute/virtualMachines/missing"]), (error) => {
    assert.ok(error instanceof TuxError);
    assert.equal(error.exitCode, 1);
    assert.ok(error.message.length > 0);
    assert.doesNotMatch(error.message, /^error:/iu);
    return true;
  });
});

test("a usage error rejects with the CLI's exit code 2", async () => {
  await assert.rejects(tux.run(["definitely-not-a-command"]), (error) => {
    assert.ok(error instanceof TuxError);
    assert.equal(error.exitCode, 2);
    return true;
  });
});
