import { execFile } from "child_process";
import { existsSync } from "fs";
import * as path from "path";

export interface Environment {
  id: string;
  name: string;
  context: string | null;
  resourceGroup: string;
  region: string;
  recipe: string | null;
  vmSize: string;
  powerState: string;
  createdAt: string | null;
  expiresAt: string | null;
  owner: string | null;
}

export interface Operation {
  id: string;
  command: string;
  target?: string | null;
  status: "submitting" | "running" | "succeeded" | "interrupted" | "failed" | "unknown";
  startedAt: string;
  detail: string;
  progress?: number;
  currentStep?: string;
  deploymentName?: string;
  deploymentId?: string;
  steps?: OperationStep[];
}

export interface OperationStep {
  label: string;
  resourceType: string;
  status: "pending" | "running" | "succeeded" | "failed";
  detail: string;
}

export interface Context {
  name: string;
  subscriptionId: string;
  subscriptionName: string;
  resourceGroup: string;
  region: string;
  provisioned: boolean;
  active: boolean;
}

export interface UnprovisionPlan {
  context: Context;
  scope: string;
  removed: string[];
  retained: string[];
  blockingVms: string[];
  canUnprovision: boolean;
  message: string;
}

export interface Recipe {
  id: string;
  displayName: string;
  description: string;
  defaultSize: string;
  sizes: string[];
  regions: string[];
}

export interface PreparedConnection {
  nextAction: string;
  sshHost: string;
  localPort: number;
  sshConfigFile?: string;
  address?: string;
  status?: string;
  yubikey?: ConnectionSession;
}

export interface ConnectionSession {
  id: string;
  resourceId: string;
  kind: string;
  status: string;
}

export interface DoctorReport {
  overall: string;
  checks: Array<{ name: string; status: string; detail: string }>;
}

export interface MutationResult {
  message: string;
}

export interface ServiceNotice {
  id: string;
  revision: number;
  kind: "outage" | "maintenance" | "announcement";
  severity: "error" | "warning" | "info";
  status: "active" | "resolved";
  title: string;
  message: string;
  affectedOperations: string[];
  scope: { subscriptionId?: string; context?: string; region?: string };
  startsAt: string;
  updatedAt: string;
  expiresAt: string;
  detailsUrl: string;
}

export interface NoticeFeed {
  state: "disabled" | "fresh" | "stale" | "unavailable";
  lastCheckedAt: string | null;
  notices: ServiceNotice[];
}

export class TuxError extends Error {
  constructor(
    message: string,
    readonly args: readonly string[] = [],
    readonly exitCode?: number
  ) {
    super(message);
    this.name = "TuxError";
  }
}

export interface LocateOptions {
  /** Value of the tuxletPoc.cliPath setting. */
  configured?: string;
  /** Folder of this extension; the Rust workspace is its parent. */
  extensionPath: string;
  env?: NodeJS.ProcessEnv;
}

/** Finds the tux binary: setting, then TUX_POC_CLI_PATH, then the Rust workspace build output. */
export function locateTux({ configured, extensionPath, env = process.env }: LocateOptions): string {
  const explicit = configured?.trim() || env.TUX_POC_CLI_PATH?.trim();
  if (explicit) {
    if (!existsSync(explicit)) throw new TuxError(`The configured tux binary was not found: ${explicit}`);
    return explicit;
  }
  const workspace = path.resolve(extensionPath, "..");
  const executable = process.platform === "win32" ? "tux.exe" : "tux";
  const found = ["release", "debug"]
    .map((profile) => path.join(workspace, "target", profile, executable))
    .find((candidate) => existsSync(candidate));
  if (!found) {
    throw new TuxError(
      `Could not find the tux binary. Run "cargo build --release" in ${workspace}, or set tuxletPoc.cliPath or TUX_POC_CLI_PATH.`
    );
  }
  return found;
}

/** Fixed arguments that keep stdout machine-readable: JSON only, no prompts, banners, or color. */
const API_ARGS = ["--output", "json", "--non-interactive", "--color", "never"];

/** Where the client records each command, its progress, and its outcome; a VS Code LogOutputChannel fits. */
export interface TuxLogger {
  info(message: string): void;
  warn(message: string): void;
  error(message: string): void;
}

const SILENT: TuxLogger = { info() {}, warn() {}, error() {} };

export interface RunOptions {
  /** Receives each step the CLI reports while the command runs (requires `progressEvents`). */
  onProgress?: (step: string) => void;
}

/** The step text of a `{"progress":"..."}` stderr line, or undefined for any other line. */
function progressStep(line: string): string | undefined {
  if (!line.startsWith("{")) return undefined;
  try {
    const value = JSON.parse(line) as { progress?: unknown };
    return typeof value.progress === "string" ? value.progress : undefined;
  } catch {
    return undefined;
  }
}

/** The CLI prints one `error: ...` line (clap may add usage lines after it); progress lines are excluded. */
function failureMessage(lines: readonly string[]): string {
  let start = lines.length - 1;
  while (start > 0 && !/^error:/iu.test(lines[start])) start -= 1;
  return lines.slice(Math.max(start, 0)).join("\n").replace(/^error:\s*/iu, "");
}

function seconds(startedAt: number): string {
  return `${((Date.now() - startedAt) / 1_000).toFixed(1)}s`;
}

interface UnprovisionOutcome {
  context: Context;
  scope: string;
  consequences: string[];
  retained: string[];
  blockingVms: string[];
  canUnprovision: boolean;
  message: string;
}

export class Tux {
  /** Set after `tux version` reports the progressEvents capability; older binaries reject the flag. */
  progressEvents = false;

  constructor(
    private readonly locate: () => string,
    private readonly timeoutMs = 60 * 60 * 1_000,
    private readonly globalArgs: () => string[] = () => [],
    private readonly ensureReady: () => void = () => {},
    private readonly log: TuxLogger = SILENT
  ) {}

  run<T>(args: string[], options: RunOptions = {}): Promise<T> {
    return new Promise<T>((resolve, reject) => {
      const command = `tux ${args.join(" ")}`;
      let binary: string;
      try {
        if (args[0] !== "version") this.ensureReady();
        binary = this.locate();
      } catch (error) {
        this.log.error(`${command}: ${error instanceof Error ? error.message : String(error)}`);
        reject(error);
        return;
      }
      const startedAt = Date.now();
      this.log.info(`$ ${command}`);
      const lines: string[] = [];
      let pending = "";
      let streamed = false;
      const consume = (text: string, final: boolean) => {
        const parts = (pending + text).split(/\r?\n/u);
        pending = final ? "" : parts.pop() ?? "";
        for (const part of parts) {
          const line = part.trim();
          if (!line) continue;
          const step = progressStep(line);
          if (step !== undefined) {
            this.log.info(`  ${step}`);
            options.onProgress?.(step);
          } else {
            lines.push(line);
            // The failure itself is logged once, with the outcome, below.
            if (!/^error:/iu.test(line)) this.log.info(`  ${line}`);
          }
        }
      };
      const child = execFile(
        binary,
        [...API_ARGS, ...(this.progressEvents ? ["--progress-events"] : []), ...this.globalArgs(), ...args],
        { windowsHide: true, timeout: this.timeoutMs, maxBuffer: 10 * 1024 * 1024 },
        (error, stdout, stderr) => {
          consume(streamed ? "" : String(stderr ?? ""), true);
          if (error) {
            const detail = failureMessage(lines);
            const exitCode = typeof error.code === "number" ? error.code : undefined;
            this.log.error(`${command} failed after ${seconds(startedAt)}${exitCode === undefined ? "" : ` (exit ${exitCode})`}: ${detail || error.message}`);
            reject(new TuxError(detail || error.message, args, exitCode));
            return;
          }
          try {
            const value = JSON.parse(stdout) as T;
            this.log.info(`${command} finished in ${seconds(startedAt)}`);
            resolve(value);
          } catch {
            this.log.error(`${command} did not return JSON.`);
            reject(new TuxError(`"tux ${args.join(" ")}" did not return JSON.`, args));
          }
        }
      );
      // Stream stderr so progress arrives while the command runs; the callback still gets the full text.
      if (child?.stderr) {
        streamed = true;
        child.stderr.setEncoding("utf8");
        child.stderr.on("data", (chunk: string) => consume(chunk, false));
      }
    });
  }

  /** Previews (dry run) or executes (--yes) an unprovision, in the shape the Admin flow shows. */
  async unprovision(contextName: string, includeVms: boolean, execute: boolean, options: RunOptions = {}): Promise<UnprovisionPlan> {
    const args = ["unprovision", "--context", contextName];
    if (includeVms) args.push("--include-vms");
    args.push(execute ? "--yes" : "--dry-run");
    const outcome = await this.run<UnprovisionOutcome>(args, options);
    return {
      context: outcome.context,
      scope: outcome.scope,
      removed: outcome.consequences,
      retained: outcome.retained,
      blockingVms: outcome.blockingVms,
      canUnprovision: outcome.canUnprovision,
      message: outcome.message
    };
  }
}

/** VM count and distinct owners (compared case-insensitively) for the Admin pane. */
export function summarizeSubscription(environments: readonly Environment[]): { virtualMachines: number; users: number } {
  const owners = new Set(environments.map((value) => value.owner?.trim().toLowerCase()).filter(Boolean));
  return { virtualMachines: environments.length, users: owners.size };
}
