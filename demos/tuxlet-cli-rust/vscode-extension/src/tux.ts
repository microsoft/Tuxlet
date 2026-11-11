import { execFile } from "child_process";
import { existsSync } from "fs";
import * as path from "path";

export interface Environment {
  id: string;
  name: string;
  /** Null for VMs that Tuxlet does not manage. */
  context: string | null;
  resourceGroup: string;
  region: string;
  /** Null for VMs that Tuxlet does not manage. */
  recipe: string | null;
  vmSize: string;
  powerState: "running" | "deallocated";
  createdAt: string;
  expiresAt: string | null;
  owner: string;
}

export interface Operation {
  id: string;
  command: string;
  target?: string;
  status: "running" | "succeeded" | "interrupted";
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
  mock?: boolean;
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
  state: "fresh" | "stale" | "unavailable";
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
  /** Value of the tuxletRust.cliPath setting. */
  configured?: string;
  /** Folder of this extension; the Rust workspace is its parent. */
  extensionPath: string;
  env?: NodeJS.ProcessEnv;
}

/** Finds the tux binary: setting, then TUX_CLI_PATH, then the Rust workspace build output. */
export function locateTux({ configured, extensionPath, env = process.env }: LocateOptions): string {
  const explicit = configured?.trim() || env.TUX_CLI_PATH?.trim();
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
      `Could not find the tux binary. Run "cargo build --release" in ${workspace}, or set tuxletRust.cliPath or TUX_CLI_PATH.`
    );
  }
  return found;
}

/** Fixed arguments that keep stdout machine-readable: JSON only, no prompts, banners, or color. */
const API_ARGS = ["--output", "json", "--non-interactive", "--color", "never"];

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
  constructor(
    private readonly locate: () => string,
    private readonly timeoutMs = 30_000
  ) {}

  run<T>(args: string[]): Promise<T> {
    return new Promise<T>((resolve, reject) => {
      let binary: string;
      try {
        binary = this.locate();
      } catch (error) {
        reject(error);
        return;
      }
      execFile(
        binary,
        [...API_ARGS, ...args],
        { windowsHide: true, timeout: this.timeoutMs, maxBuffer: 10 * 1024 * 1024 },
        (error, stdout, stderr) => {
          if (error) {
            const detail = stderr.trim().replace(/^error:\s*/iu, "");
            reject(new TuxError(detail || error.message, args, typeof error.code === "number" ? error.code : undefined));
            return;
          }
          try {
            resolve(JSON.parse(stdout) as T);
          } catch {
            reject(new TuxError(`"tux ${args.join(" ")}" did not return JSON.`, args));
          }
        }
      );
    });
  }

  /** Previews (dry run) or executes (--yes) an unprovision, in the shape the Admin flow shows. */
  async unprovision(contextName: string, includeVms: boolean, execute: boolean): Promise<UnprovisionPlan> {
    const args = ["unprovision", "--context", contextName];
    if (includeVms) args.push("--include-vms");
    args.push(execute ? "--yes" : "--dry-run");
    const outcome = await this.run<UnprovisionOutcome>(args);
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
  const owners = new Set(environments.map((value) => value.owner.trim().toLowerCase()).filter(Boolean));
  return { virtualMachines: environments.length, users: owners.size };
}
