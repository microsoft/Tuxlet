#!/usr/bin/env node

import { MockTuxletCore, type NoticeFeed } from "@tuxlet/mock-core";

interface Parsed {
  positionals: string[];
  options: Map<string, string | boolean>;
}

const core = new MockTuxletCore();
type ColorMode = "auto" | "always" | "never";
type Tone = "heading" | "dim" | "success" | "warning" | "error" | "info";
const COLORS: Record<Tone, string> = {
  heading: "\x1b[1;36m",
  dim: "\x1b[2m",
  success: "\x1b[32m",
  warning: "\x1b[33m",
  error: "\x1b[31m",
  info: "\x1b[36m"
};
let colorMode: ColorMode = "auto";
let humanOutput = true;
let nonInteractive = false;

function colorize(text: string, tone?: Tone, stream: NodeJS.WriteStream = process.stdout): string {
  const enabled = humanOutput && (colorMode === "always" ||
    (colorMode === "auto" && !nonInteractive && stream.isTTY &&
      !process.env.NO_COLOR && process.env.TERM !== "dumb"));
  return enabled && tone && text ? `${COLORS[tone]}${text}\x1b[0m` : text;
}

async function main(): Promise<void> {
  const parsed = parse(process.argv.slice(2));
  const [area = "help", action, target] = parsed.positionals;
  const groupedAreas = new Set(["auth", "context", "catalog", "options", "connections", "operations", "notices", "mock"]);
  const command = groupedAreas.has(area) ? `${area} ${action ?? ""}`.trim() : area;
  let result: unknown;
  const output = stringOption(parsed, "output") ?? "table";
  humanOutput = output !== "json" && output !== "jsonl";
  nonInteractive = booleanOption(parsed, "non-interactive");
  const color = parsed.options.has("color")
    ? required(stringOption(parsed, "color"), "--color auto|always|never")
    : "auto";
  if (color !== "auto" && color !== "always" && color !== "never") {
    throw new Error("Use --color auto, always, or never.");
  }
  colorMode = color;
  const scenario = parsed.options.has("scenario")
    ? required(stringOption(parsed, "scenario"), "--scenario NAME")
    : "outage";

  switch (command) {
    case "notices list": {
      validateScope(parsed);
      if (parsed.options.has("id") && (parsed.options.has("context") || parsed.options.has("subscription"))) {
        throw new Error("Use --id, --context, or --subscription, not multiple scope selectors.");
      }
      const feed = parsed.options.has("id")
        ? core.noticesForEnvironment(required(stringOption(parsed, "id"), "--id RESOURCE_ID"), scenario)
        : core.listNotices(stringOption(parsed, "context"), stringOption(parsed, "subscription"), scenario);
      if (output === "table") {
        renderNotices(feed);
        return;
      }
      result = feed;
      break;
    }
    case "version":
      result = core.version();
      break;
    case "doctor":
      result = core.doctor();
      break;
    case "auth status":
      result = core.authStatus();
      break;
    case "auth login":
      result = core.authLogin();
      break;
    case "configure":
      result = core.configure({
        name: stringOption(parsed, "context") ?? "team-dev",
        subscriptionId: stringOption(parsed, "subscription"),
        subscriptionName: stringOption(parsed, "subscription-name"),
        resourceGroup: stringOption(parsed, "resource-group"),
        region: stringOption(parsed, "region")
      });
      break;
    case "context list":
      result = core.listContexts();
      break;
    case "context use":
      result = core.useContext(required(actionTarget(parsed, 2), "context name"));
      break;
    case "provision":
      result = core.provision(stringOption(parsed, "context"), booleanOption(parsed, "dry-run"));
      break;
    case "unprovision":
      if (parsed.options.has("subscription") || parsed.options.has("resource-group")) {
        throw new Error("Unprovision scope is selected by --context only; do not add --subscription or --resource-group.");
      }
      result = core.unprovision(
        required(stringOption(parsed, "context"), "--context"),
        booleanOption(parsed, "include-vms"),
        booleanOption(parsed, "yes"),
        booleanOption(parsed, "dry-run")
      );
      break;
    case "onboard-user":
      result = core.onboardUser(
        required(action, "user alias"),
        stringOption(parsed, "context"),
        booleanOption(parsed, "dry-run")
      );
      break;
    case "list":
      validateScope(parsed);
      result = core.listEnvironments(stringOption(parsed, "context"), stringOption(parsed, "subscription"));
      break;
    case "show":
      result = core.showEnvironment(required(action, "environment name or resource ID"));
      break;
    case "catalog list":
      result = core.listRecipes();
      break;
    case "catalog show":
      result = core.showRecipe(required(target, "recipe ID"));
      break;
    case "options create":
      result = core.createOptions(stringOption(parsed, "context"));
      break;
    case "create":
      result = core.createEnvironment({
        name: stringOption(parsed, "name"),
        recipe: required(stringOption(parsed, "recipe"), "--recipe"),
        context: stringOption(parsed, "context"),
        region: stringOption(parsed, "region"),
        vmSize: stringOption(parsed, "size"),
        dryRun: booleanOption(parsed, "dry-run")
      });
      break;
    case "start":
      result = core.setPowerState(required(action, "environment"), "running", booleanOption(parsed, "dry-run"));
      break;
    case "stop":
      result = core.setPowerState(required(action, "environment"), "deallocated", booleanOption(parsed, "dry-run"));
      break;
    case "restart":
      result = core.restartEnvironment(required(action, "environment"), booleanOption(parsed, "dry-run"));
      break;
    case "delete":
      result = core.deleteEnvironment(
        required(action, "environment"),
        booleanOption(parsed, "yes"),
        booleanOption(parsed, "dry-run")
      );
      break;
    case "connect":
      result = core.connect(required(action, "environment"), {
        prepare: booleanOption(parsed, "prepare"),
        editor: stringOption(parsed, "editor")
      });
      break;
    case "connections list":
      result = core.listConnections();
      break;
    case "connections show":
      result = core.showConnection(required(target, "connection ID"));
      break;
    case "connections close":
      result = core.closeConnection(required(target, "connection ID"));
      break;
    case "operations list":
      result = core.listOperations();
      break;
    case "operations show":
      result = core.showOperation(required(target, "operation ID"));
      break;
    case "operations resume":
      result = core.resumeOperation(required(target, "operation ID"));
      break;
    case "mock reset":
      result = core.reset();
      break;
    case "help":
    case "--help":
    case "-h":
      printHelp();
      return;
    default:
      throw new Error(`Unknown command "${parsed.positionals.join(" ")}". Run tux help.`);
  }

  if (command !== "notices list" && output === "table" && !booleanOption(parsed, "non-interactive")) {
    let contextName: string | undefined;
    let subscriptionId: string | undefined;
    let feed: NoticeFeed;
    if (["show", "start", "stop", "restart", "delete", "connect"].includes(command)) {
      feed = core.noticesForEnvironment(required(action, "environment"), scenario);
    } else {
      if (["list", "create", "provision", "unprovision", "options create"].includes(command)) {
        contextName = stringOption(parsed, "context");
        subscriptionId = stringOption(parsed, "subscription");
      }
      feed = core.listNotices(contextName, subscriptionId, scenario);
    }
    for (const notice of feed.notices.filter((value) => value.status === "active" && value.severity !== "info")) {
      const tone = notice.severity === "error" ? "error" : "warning";
      console.error(`${colorize(`[Tuxlet Mock - ${notice.severity.toUpperCase()}] ${notice.title}`, tone, process.stderr)}\n${notice.message}`);
    }
    if (feed.state !== "fresh") console.error(colorize(
      `[Tuxlet Mock] ${feed.state === "stale" ? "Cached - status may have changed" : "Service status unavailable"}`,
      "warning", process.stderr
    ));
  }
  render(result, output, command);
}

function validateScope(parsed: Parsed): void {
  if (parsed.options.has("context") && parsed.options.has("subscription")) {
    throw new Error("Use either --context or --subscription, not both.");
  }
  if (parsed.options.has("subscription")) required(stringOption(parsed, "subscription"), "--subscription ID");
  if (parsed.options.has("context")) required(stringOption(parsed, "context"), "--context NAME");
}

function renderNotices(feed: NoticeFeed): void {
  console.log(colorize(`Tuxlet Mock - Service Notices (${feed.state})`, "heading"));
  console.log(colorize(`Last successful check: ${feed.lastCheckedAt ?? "none"}`, "dim"));
  if (feed.state === "stale") console.log(colorize("Cached - status may have changed", "warning"));
  if (feed.state === "unavailable") console.log(colorize("Service status unavailable; no usable cached feed.", "warning"));
  if (!feed.notices.length && feed.state === "fresh") console.log(colorize("No active notices.", "dim"));
  for (const notice of feed.notices) {
    const tone = notice.status === "resolved" ? "success" :
      notice.severity === "error" ? "error" : notice.severity === "warning" ? "warning" : "info";
    console.log(`\n${colorize(`[${notice.severity.toUpperCase()} / ${notice.status.toUpperCase()}] ${notice.title}`, tone)}`);
    console.log(notice.message);
    console.log(`Scope: ${notice.scope.context ?? notice.scope.subscriptionId ?? "Global"}`);
    if (notice.affectedOperations.length) console.log(`Affected: ${notice.affectedOperations.join(", ")}`);
    console.log(`Updated: ${notice.updatedAt}\nDetails (placeholder): ${notice.detailsUrl}`);
  }
}

function parse(args: string[]): Parsed {
  const positionals: string[] = [];
  const options = new Map<string, string | boolean>();
  for (let index = 0; index < args.length; index += 1) {
    const value = args[index];
    if (!value.startsWith("--")) {
      positionals.push(value);
      continue;
    }
    const name = value.slice(2);
    const next = args[index + 1];
    if (!next || next.startsWith("--")) {
      options.set(name, true);
      continue;
    }
    options.set(name, next);
    index += 1;
  }
  return { positionals, options };
}

const TABLE_COLUMNS: Record<string, readonly [string, string][]> = {
  "catalog list": [
    ["id", "ID"], ["displayName", "NAME"], ["operatingSystem", "OS"], ["defaultSize", "DEFAULT SIZE"]
  ],
  "context list": [
    ["name", "NAME"], ["subscriptionName", "SUBSCRIPTION"], ["region", "REGION"],
    ["active", "ACTIVE"], ["provisioned", "PROVISIONED"]
  ],
  list: [
    ["name", "NAME"], ["powerState", "STATE"], ["vmSize", "SIZE"], ["region", "REGION"], ["owner", "OWNER"]
  ],
  "connections list": [
    ["id", "ID"], ["environment", "ENVIRONMENT"], ["localPort", "PORT"], ["status", "STATUS"], ["editor", "EDITOR"]
  ],
  "operations list": [
    ["id", "ID"], ["command", "COMMAND"], ["target", "TARGET"], ["status", "STATUS"], ["progress", "PROGRESS (%)"]
  ]
};

function isTableRow(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function tableCell(value: unknown): string {
  if (value === undefined || value === null) return "-";
  if (Array.isArray(value)) return value.map(tableCell).join(", ");
  if (typeof value === "object") return JSON.stringify(value);
  return String(value).replace(/[\r\n\t]/g, " ");
}

function tableTone(key: string, value: unknown): Tone | undefined {
  if (["id", "name", "displayName", "environment", "target"].includes(key)) return "info";
  if (key === "powerState") return value === "running" ? "success" : "dim";
  if (key === "active" || key === "provisioned") return value === true ? "success" : "dim";
  if (key === "progress" && typeof value === "number") return value >= 100 ? "success" : "info";
  if (key === "status") {
    if (value === "ready" || value === "succeeded") return "success";
    if (value === "running") return "info";
    if (value === "interrupted") return "warning";
    if (value === "failed") return "error";
    if (value === "closed") return "dim";
  }
  return undefined;
}

function renderRows(values: unknown[], command: string): void {
  if (!values.every(isTableRow)) {
    renderTable(["VALUE"], values.map((value) => [tableCell(value)]));
    return;
  }
  const columns = TABLE_COLUMNS[command] ??
    Array.from(new Set(values.flatMap((value) => Object.keys(value))))
      .map((key): [string, string] => [key, key.replace(/([a-z])([A-Z])/g, "$1 $2").toUpperCase()]);
  if (!columns.length) {
    console.log(colorize("No results.", "dim"));
    return;
  }
  renderTable(columns.map(([, header]) => header),
    values.map((value) => columns.map(([key]) => tableCell(value[key]))),
    values.map((value) => columns.map(([key]) => tableTone(key, value[key]))));
}

function renderTable(headers: string[], rows: string[][], tones: (Tone | undefined)[][] = []): void {
  const gap = "  ";
  const columns = process.stdout.columns ?? 80;
  const widths = headers.map((header, index) =>
    Math.max(header.length, ...rows.map((row) => row[index].length))
  );
  const budget = Math.max(headers.length, columns - gap.length * (headers.length - 1));
  while (widths.reduce((sum, width) => sum + width, 0) > budget) {
    const widest = widths.indexOf(Math.max(...widths));
    widths[widest]--;
  }
  const printRow = (row: string[], rowTones: (Tone | undefined)[] = []): void => {
    const height = Math.max(...row.map((cell, index) => Math.ceil(cell.length / widths[index])));
    for (let line = 0; line < height; line++) {
      console.log(row.map((cell, index) => {
        const text = cell.slice(line * widths[index], (line + 1) * widths[index]);
        return colorize(text, rowTones[index]) + " ".repeat(widths[index] - text.length);
      }).join(gap).trimEnd());
    }
  };
  printRow(headers, headers.map(() => "heading"));
  console.log(colorize(widths.map((width) => "-".repeat(width)).join(gap), "dim"));
  if (!rows.length) console.log(colorize("No results.", "dim"));
  rows.forEach((row, index) => printRow(row, tones[index]));
}

function render(value: unknown, output: string, command: string): void {
  if (output === "json") {
    console.log(JSON.stringify(value, null, 2));
    return;
  }
  if (output === "jsonl") {
    const rows = Array.isArray(value) ? value : [value];
    for (const row of rows) console.log(JSON.stringify(row));
    return;
  }
  if (Array.isArray(value)) {
    renderRows(value, command);
    return;
  }
  if (typeof value === "object" && value !== null) {
    console.log(JSON.stringify(value, null, 2));
    return;
  }
  console.log(String(value));
}

function stringOption(parsed: Parsed, name: string): string | undefined {
  const value = parsed.options.get(name);
  return typeof value === "string" ? value : undefined;
}

function booleanOption(parsed: Parsed, name: string): boolean {
  return parsed.options.get(name) === true;
}

function actionTarget(parsed: Parsed, index: number): string | undefined {
  return parsed.positionals[index];
}

function required(value: string | undefined, label: string): string {
  if (!value) throw new Error(`Missing ${label}.`);
  return value;
}

function printHelp(): void {
  console.log(`${colorize("Tuxlet client mock", "heading")}

  version | doctor | auth status | auth login
  configure --context NAME [--subscription ID] [--resource-group RG] [--region REGION]
  context list | context use NAME
  provision [--context NAME] [--dry-run]
  unprovision --context NAME [--include-vms] --yes|--dry-run
  onboard-user ALIAS [--context NAME] [--dry-run]
  list [--context NAME | --subscription ID]
  show NAME|ID
  catalog list | catalog show RECIPE
  options create [--context NAME]
  create --recipe RECIPE [--name NAME] [--context NAME] [--region REGION] [--size SIZE] [--dry-run]
  start|stop|restart NAME|ID [--dry-run]
  delete NAME|ID --yes | delete NAME|ID --dry-run
  connect NAME [--prepare] [--editor vscode]
  connections list | connections show ID | connections close ID
  operations list | operations show ID | operations resume ID
  notices list [--context NAME | --subscription ID | --id RESOURCE_ID] [--scenario NAME]
  mock reset

Global output: --output table|json|jsonl
Color: --color auto|always|never (default: auto; honors NO_COLOR)
Notice scenarios: outage (default), announcement, announcement-updated, resolved, stale, unavailable, clear
Use --non-interactive to suppress advisory banners on normal commands.

This is a local UI mock. It performs no Azure, network, authentication, Bastion, SSH, or VM operations.`);
}

void main().catch((error: unknown) => {
  console.error(colorize(error instanceof Error ? error.message : String(error), "error", process.stderr));
  process.exitCode = 1;
});
