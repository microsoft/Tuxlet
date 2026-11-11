"use strict";

const assert = require("node:assert/strict");
const childProcess = require("node:child_process");
const { mkdirSync, mkdtempSync, writeFileSync, rmSync } = require("node:fs");
const path = require("node:path");
const { PassThrough } = require("node:stream");
const test = require("node:test");

const { Tux, TuxError, locateTux, summarizeSubscription } = require("../dist/tux.js");

const extensionPath = path.resolve(__dirname, "..");
const executable = process.platform === "win32" ? "tux.exe" : "tux";
const API_ARGS = ["--output", "json", "--non-interactive", "--color", "never"];

// Any real tux spawn is a test bug; fakeProcess temporarily replaces this guard.
childProcess.execFile = () => {
  throw new Error("Tests must not spawn the tux binary.");
};

// Replaces child_process.execFile so no tux process is ever spawned.
function fakeProcess(respond) {
  const saved = childProcess.execFile;
  const calls = [];
  childProcess.execFile = (binary, args, options, callback) => {
    calls.push({ binary, args, options });
    const { error, stdout = "", stderr = "" } = respond(args.slice(API_ARGS.length), args) ?? {};
    setImmediate(() => callback(error ?? null, stdout, stderr));
  };
  return { calls, restore: () => (childProcess.execFile = saved) };
}

function exitError(code) {
  return Object.assign(new Error(`Command failed with exit code ${code}`), { code });
}

function scratch() {
  return mkdtempSync(path.join(__dirname, ".scratch-"));
}

test("an unverified client cannot launch commands", async () => {
  let located = false;
  const guarded = new Tux(() => { located = true; return "not-run"; }, 1_000, () => [], () => { throw new Error("Protocol not verified"); });
  await assert.rejects(guarded.run(["start", "test"]), /Protocol not verified/u);
  assert.equal(located, false);
  assert.deepEqual(summarizeSubscription([{ owner: null }, { owner: "USER" }, { owner: "user" }]), { virtualMachines: 3, users: 1 });
});

test("the version check runs before the client is verified", async () => {
  const fake = fakeProcess(() => ({ stdout: JSON.stringify({ protocol: "2", mode: "azure" }) }));
  try {
    const guarded = new Tux(() => "tux", 1_000, () => [], () => { throw new Error("Protocol not verified"); });
    assert.deepEqual(await guarded.run(["version"]), { protocol: "2", mode: "azure" });
    assert.equal(fake.calls.length, 1);
  } finally {
    fake.restore();
  }
});

test("locateTux prefers the setting, then TUX_POC_CLI_PATH, then the workspace build", () => {
  const dir = scratch();
  try {
    const fake = path.join(dir, "tux-fake");
    writeFileSync(fake, "");
    const workspace = path.join(dir, "workspace");
    const extension = path.join(workspace, "vscode-extension");
    for (const profile of ["release", "debug"]) {
      mkdirSync(path.join(workspace, "target", profile), { recursive: true });
      writeFileSync(path.join(workspace, "target", profile, executable), "");
    }
    assert.equal(locateTux({ configured: fake, extensionPath, env: { TUX_POC_CLI_PATH: path.join(dir, "missing") } }), fake);
    assert.equal(locateTux({ extensionPath, env: { TUX_POC_CLI_PATH: fake } }), fake);
    assert.equal(locateTux({ extensionPath: extension, env: {} }), path.join(workspace, "target", "release", executable));
    rmSync(path.join(workspace, "target", "release"), { recursive: true });
    assert.equal(locateTux({ extensionPath: extension, env: {} }), path.join(workspace, "target", "debug", executable));
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("locateTux explains how to fix a missing binary", () => {
  assert.throws(
    () => locateTux({ configured: path.join(extensionPath, "does-not-exist", "tux"), extensionPath, env: {} }),
    /configured tux binary was not found/u
  );
  assert.throws(
    () => locateTux({ extensionPath: path.join(extensionPath, "does-not-exist", "vscode-extension"), env: {} }),
    /cargo build --release[\s\S]*tuxletPoc\.cliPath[\s\S]*TUX_POC_CLI_PATH/u
  );
});

test("a missing binary rejects instead of throwing synchronously", async () => {
  const broken = new Tux(() => {
    throw new TuxError("no binary");
  });
  await assert.rejects(broken.run(["list"]), /no binary/u);
});

test("summarizeSubscription compares owners case-insensitively", () => {
  const owner = (value) => ({ owner: value });
  assert.deepEqual(summarizeSubscription([owner("A@x.test"), owner("a@x.test "), owner("")]), {
    virtualMachines: 3,
    users: 1
  });
  assert.deepEqual(summarizeSubscription([]), { virtualMachines: 0, users: 0 });
});

test("run passes JSON-only flags, then global flags, then the command, and parses stdout", async () => {
  const fake = fakeProcess(() => ({ stdout: JSON.stringify([{ name: "tux-linux-main" }]) }));
  try {
    const tux = new Tux(() => "C:\\tools\\tux.exe", 5_000, () => ["--config", "C:\\private\\config.json"]);
    assert.deepEqual(await tux.run(["list"]), [{ name: "tux-linux-main" }]);
    const [call] = fake.calls;
    assert.equal(call.binary, "C:\\tools\\tux.exe");
    assert.deepEqual(call.args, [...API_ARGS, "--config", "C:\\private\\config.json", "list"]);
    assert.equal(call.options.windowsHide, true);
    assert.equal(call.options.timeout, 5_000);
  } finally {
    fake.restore();
  }
});

test("stdout that is not JSON is rejected with the command", async () => {
  const fake = fakeProcess(() => ({ stdout: "Signed in as you@contoso.test" }));
  try {
    await assert.rejects(new Tux(() => "tux").run(["doctor"]), (error) => {
      assert.ok(error instanceof TuxError);
      assert.equal(error.message, '"tux doctor" did not return JSON.');
      assert.deepEqual(error.args, ["doctor"]);
      return true;
    });
  } finally {
    fake.restore();
  }
});

test("unprovision maps CLI consequences to the plan the Admin flow displays", async () => {
  const context = {
    name: "team-dev",
    subscriptionId: "00000000-0000-0000-0000-000000000101",
    subscriptionName: "Contoso Engineering",
    resourceGroup: "rg-tuxlet-team-dev",
    region: "westus3",
    provisioned: true,
    active: true
  };
  const fake = fakeProcess((args) => {
    const full = args.includes("--include-vms");
    const executed = args.includes("--yes");
    return {
      stdout: JSON.stringify({
        command: "unprovision",
        status: executed ? "succeeded" : "dry-run",
        context,
        scope: full ? "context including VMs" : "infrastructure only",
        consequences: full ? ["/subscriptions/x/vm-a", "/subscriptions/x/bastion"] : ["/subscriptions/x/bastion"],
        retained: ["Bootstrap/API resource group"],
        blockingVms: full ? [] : ["/subscriptions/x/vm-a"],
        canUnprovision: full,
        message: executed ? "Unprovisioned team-dev." : "Preview only."
      })
    };
  });
  try {
    const tux = new Tux(() => "tux");
    const blocked = await tux.unprovision("team-dev", false, false);
    assert.deepEqual(fake.calls.at(-1).args.slice(API_ARGS.length), ["unprovision", "--context", "team-dev", "--dry-run"]);
    assert.equal(blocked.canUnprovision, false);
    assert.deepEqual(blocked.blockingVms, ["/subscriptions/x/vm-a"]);
    assert.deepEqual(blocked.removed, ["/subscriptions/x/bastion"]);
    assert.deepEqual(blocked.retained, ["Bootstrap/API resource group"]);
    assert.deepEqual(blocked.context, context);

    const full = await tux.unprovision("team-dev", true, false);
    assert.deepEqual(fake.calls.at(-1).args.slice(API_ARGS.length), ["unprovision", "--context", "team-dev", "--include-vms", "--dry-run"]);
    assert.equal(full.canUnprovision, true);
    assert.equal(full.scope, "context including VMs");
    assert.equal(full.removed.length, 2);

    const executed = await tux.unprovision("team-dev", true, true);
    assert.deepEqual(fake.calls.at(-1).args.slice(API_ARGS.length), ["unprovision", "--context", "team-dev", "--include-vms", "--yes"]);
    assert.equal(executed.message, "Unprovisioned team-dev.");
  } finally {
    fake.restore();
  }
});

test("a domain error rejects with a clean message and exit code 1", async () => {
  const fake = fakeProcess(() => ({ error: exitError(1), stderr: "error: VM \"missing\" was not found.\n" }));
  try {
    await assert.rejects(new Tux(() => "tux").run(["start", "/subscriptions/none/virtualMachines/missing"]), (error) => {
      assert.ok(error instanceof TuxError);
      assert.equal(error.exitCode, 1);
      assert.equal(error.message, 'VM "missing" was not found.');
      assert.deepEqual(error.args, ["start", "/subscriptions/none/virtualMachines/missing"]);
      return true;
    });
  } finally {
    fake.restore();
  }
});

test("a usage error rejects with the CLI's exit code 2", async () => {
  const fake = fakeProcess(() => ({ error: exitError(2), stderr: "error: unrecognized subcommand 'definitely-not-a-command'" }));
  try {
    await assert.rejects(new Tux(() => "tux").run(["definitely-not-a-command"]), (error) => {
      assert.ok(error instanceof TuxError);
      assert.equal(error.exitCode, 2);
      assert.match(error.message, /^unrecognized subcommand/u);
      return true;
    });
  } finally {
    fake.restore();
  }
});

test("a process failure without stderr keeps the process error and no exit code", async () => {
  const fake = fakeProcess(() => ({ error: Object.assign(new Error("spawn tux ENOENT"), { code: "ENOENT" }) }));
  try {
    await assert.rejects(new Tux(() => "tux").run(["list"]), (error) => {
      assert.ok(error instanceof TuxError);
      assert.equal(error.message, "spawn tux ENOENT");
      assert.equal(error.exitCode, undefined);
      return true;
    });
  } finally {
    fake.restore();
  }
});

function recorder() {
  const lines = [];
  const add = (level) => (message) => lines.push([level, message]);
  return { lines, info: add("info"), warn: add("warn"), error: add("error") };
}

test("progress events are requested only once enabled, before the global flags", async () => {
  const fake = fakeProcess(() => ({ stdout: "[]" }));
  try {
    const tux = new Tux(() => "tux", 1_000, () => ["--config", "C:\\private\\config.json"]);
    await tux.run(["list"]);
    tux.progressEvents = true;
    await tux.run(["list"]);
    assert.deepEqual(fake.calls[0].args, [...API_ARGS, "--config", "C:\\private\\config.json", "list"]);
    assert.deepEqual(fake.calls[1].args, [...API_ARGS, "--progress-events", "--config", "C:\\private\\config.json", "list"]);
  } finally {
    fake.restore();
  }
});

test("streamed progress lines reach the caller and the log while the command runs", async () => {
  const saved = childProcess.execFile;
  childProcess.execFile = (_binary, _args, _options, callback) => {
    const stderr = new PassThrough();
    setImmediate(() => {
      stderr.write('{"progress":"Checking access"}\r\nguest: apt ready\n{"progress":"Open');
      stderr.end('ing tunnel"}\n');
      stderr.on("end", () => setImmediate(() => callback(null, '{"status":"ready"}', "full text is ignored once streamed")));
    });
    return { stderr };
  };
  try {
    const log = recorder();
    const steps = [];
    const tux = new Tux(() => "tux", 1_000, () => [], () => {}, log);
    assert.deepEqual(await tux.run(["connect", "vm"], { onProgress: (step) => steps.push(step) }), { status: "ready" });
    assert.deepEqual(steps, ["Checking access", "Opening tunnel"]);
    assert.deepEqual(log.lines.slice(0, 4), [
      ["info", "$ tux connect vm"],
      ["info", "  Checking access"],
      ["info", "  guest: apt ready"],
      ["info", "  Opening tunnel"]
    ]);
    assert.match(log.lines.at(-1)[1], /^tux connect vm finished in \d+\.\ds$/u);
    assert.ok(log.lines.every(([, line]) => !line.includes("full text")));
  } finally {
    childProcess.execFile = saved;
  }
});

test("failures keep the CLI error, not progress or guest output, and are logged once", async () => {
  const stderr = [
    '{"progress":"Waiting for Azure to start VM vm"}',
    "guest: unrelated output",
    "error: Another Tuxlet command is already changing VM vm; wait for it to finish.",
    ""
  ].join("\n");
  const fake = fakeProcess(() => ({ error: exitError(1), stderr }));
  try {
    const log = recorder();
    const steps = [];
    const tux = new Tux(() => "tux", 1_000, () => [], () => {}, log);
    await assert.rejects(tux.run(["start", "vm"], { onProgress: (step) => steps.push(step) }), (error) => {
      assert.equal(error.message, "Another Tuxlet command is already changing VM vm; wait for it to finish.");
      assert.equal(error.exitCode, 1);
      return true;
    });
    assert.deepEqual(steps, ["Waiting for Azure to start VM vm"]);
    const errors = log.lines.filter(([level]) => level === "error");
    assert.equal(errors.length, 1);
    assert.match(errors[0][1], /^tux start vm failed after \d+\.\ds \(exit 1\): Another Tuxlet command/u);
  } finally {
    fake.restore();
  }
});