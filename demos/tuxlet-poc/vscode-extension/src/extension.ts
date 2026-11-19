import { spawn } from "child_process";
import { randomBytes } from "crypto";
import { platform } from "os";
import * as vscode from "vscode";
import { ServiceNotices, type NoticeMessage } from "./notices";
import { environmentHtml, subscriptionHtml } from "./pages";
import {
  Tux,
  TuxError,
  locateTux,
  summarizeSubscription,
  type ConnectionSession,
  type Context,
  type DoctorReport,
  type Environment,
  type MutationResult,
  type Operation,
  type OperationStep,
  type PreparedConnection,
  type Recipe
} from "./tux";

let cli: Tux;
let log: vscode.LogOutputChannel;
/** Set once `tux version` reports a compatible protocol; until then CLI calls are refused and the tree views stay empty. */
let verified = false;

export async function activate(context: vscode.ExtensionContext): Promise<void> {
  verified = false;
  log = vscode.window.createOutputChannel("Tuxlet PoC", { log: true });
  context.subscriptions.push(log);
  const locate = () =>
    locateTux({
      configured: vscode.workspace.getConfiguration("tuxletPoc").get<string>("cliPath"),
      extensionPath: context.extensionPath
    });
  cli = new Tux(
    locate,
    60 * 60 * 1_000,
    () => {
      const settings = vscode.workspace.getConfiguration("tuxletPoc");
      const args: string[] = [];
      const config = settings.get<string>("configPath");
      const catalog = settings.get<string>("catalogPath");
      if (config) args.push("--config", config);
      if (catalog) args.push("--catalog", catalog);
      return args;
    },
    () => {
      if (!verified) throw new Error("CLI protocol is not verified. Reload the extension after fixing its CLI configuration.");
    },
    log
  );
  const notices = new ServiceNotices(<T>(args: string[]) => cli.run<T>(args));
  const environments = new EnvironmentProvider();
  const adminEnvironments = new EnvironmentProvider(true);
  const adminView = vscode.window.createTreeView("tuxletPoc.adminVms", { treeDataProvider: adminEnvironments });
  adminView.description = "Select a subscription";
  const operations = new OperationProvider();
  const status = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 50);
  status.command = "tuxletPoc.switchContext";
  status.text = "$(beaker) Tuxlet PoC";
  status.tooltip = "Tuxlet PoC (Azure) uses the Rust CLI; actions change real resources. Click to switch context.";
  status.show();

  context.subscriptions.push(
    status,
    notices,
    vscode.window.registerWebviewViewProvider("tuxletPoc.notices", notices, {
      webviewOptions: { retainContextWhenHidden: true }
    }),
    command("tuxletPoc.refreshNotices", () => notices.refresh()),
    command("tuxletPoc.resetNoticeDismissals", () => notices.resetDismissals()),
    command("tuxletPoc.open", () => vscode.commands.executeCommand("workbench.view.extension.tuxletPoc")),
    adminView,
    command("tuxletPoc.selectAdminSubscription", async () => {
      const contexts = await cli.run<Context[]>(["context", "list"]);
      const subscriptions = [...new Map(contexts.map((value) => [value.subscriptionId, value])).values()];
      const selected = await vscode.window.showQuickPick(
        subscriptions.map((value) => ({
          label: value.subscriptionName,
          description: value.subscriptionId,
          context: value
        })),
        { title: "Admin: Select subscription (Azure permissions are checked by the CLI)" }
      );
      if (!selected) return;
      adminEnvironments.subscriptionId = selected.context.subscriptionId;
      adminView.description = selected.context.subscriptionName;
      adminEnvironments.refresh();
      await notices.selectSubscription(selected.context.subscriptionId);
      await vscode.commands.executeCommand("tuxletPoc.manageSubscription", selected.context.subscriptionId);
    }),
    command("tuxletPoc.manageSubscription", async (subscriptionId?: string) => {
      const selected = subscriptionId ?? adminEnvironments.subscriptionId;
      if (!selected) {
        await vscode.commands.executeCommand("tuxletPoc.selectAdminSubscription");
        return;
      }
      await showSubscriptionManagement(selected, environments, operations, notices);
    }),
    command("tuxletPoc.unprovision", () => unprovisionInfrastructure(adminEnvironments.subscriptionId)),
    command("tuxletPoc.refreshAdmin", () => adminEnvironments.refresh()),
    vscode.window.registerTreeDataProvider("tuxletPoc.environments", environments),
    vscode.window.registerTreeDataProvider("tuxletPoc.operations", operations),
    command("tuxletPoc.refresh", () => refresh(environments, operations)),
    command("tuxletPoc.switchContext", () => switchContext(environments, operations)),
    command("tuxletPoc.create", () => createEnvironment(environments, operations)),
    command("tuxletPoc.show", (item?: EnvironmentItem) => showEnvironment(item, environments, operations, notices)),
    command("tuxletPoc.connect", (item?: EnvironmentItem) => connect(item, operations)),
    command("tuxletPoc.connectVsCode", (item?: EnvironmentItem) =>
      connectVsCode(item, operations)
    ),
    command("tuxletPoc.rdp", (item?: EnvironmentItem) => openRdp(item)),
    command("tuxletPoc.rdpYubikey", (item?: EnvironmentItem) => openRdp(item, true)),
    command("tuxletPoc.yubikey", (item?: EnvironmentItem) => forwardYubikey(item)),
    command("tuxletPoc.stopYubikey", (item?: EnvironmentItem) => stopYubikey(item)),
    command("tuxletPoc.start", (item?: EnvironmentItem) => lifecycle("start", item, environments, operations)),
    command("tuxletPoc.stop", (item?: EnvironmentItem) => lifecycle("stop", item, environments, operations)),
    command("tuxletPoc.restart", (item?: EnvironmentItem) => lifecycle("restart", item, environments, operations)),
    command("tuxletPoc.delete", (item?: EnvironmentItem) => deleteEnvironment(item, environments, operations)),
    command("tuxletPoc.doctor", () => showDoctor()),
    command("tuxletPoc.openDeployment", (item?: OperationItem) => openDeployment(item)),
    command("tuxletPoc.resumeOperation", (item?: OperationItem) => resumeOperation(item, operations)),
    command("tuxletPoc.showLogs", () => log.show(true))
  );
  log.info("Tuxlet PoC extension activating.");
  try {
    const version = await cli.run<{ cli?: string; protocol: string; mode: string; capabilities?: { progressEvents?: boolean } }>(["version"]);
    if (version.protocol !== "2" || version.mode !== "azure") {
      throw new Error("Incompatible CLI protocol. Build and select the CLI from demos/tuxlet-poc.");
    }
    cli.progressEvents = version.capabilities?.progressEvents === true;
    log.info(
      `Using tux ${version.cli ?? "(unknown version)"} at ${locate()}` +
        (cli.progressEvents ? "." : "; it does not report progress steps, so rebuild it for live progress.")
    );
    verified = true;
    environments.refresh();
    operations.refresh();
    await vscode.commands.executeCommand("setContext", "tuxletPoc.isAdmin", false);
    try {
      const capability = await cli.run<{ admin: boolean }>(["options", "admin"]);
      await vscode.commands.executeCommand("setContext", "tuxletPoc.isAdmin", capability.admin);
    } catch (error) {
      log.warn(`Administrative views are unavailable: ${messageOf(error)}`);
      await vscode.window.showWarningMessage(`Administrative views are unavailable: ${messageOf(error)}`);
    }
    await notices.refresh();
  } catch (error) {
    log.error(`Activation failed: ${messageOf(error)}`);
    const choice = await vscode.window.showErrorMessage(`Tuxlet PoC: ${messageOf(error)}`, "Open Settings", "Show Logs");
    if (choice === "Open Settings") await vscode.commands.executeCommand("workbench.action.openSettings", "tuxletPoc.cliPath");
    if (choice === "Show Logs") log.show(true);
  }
}

function messageOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/** Logs a failure and shows it with a shortcut to the log; CLI failures are already in the log. */
function reportError(error: unknown): void {
  if (!(error instanceof TuxError)) log.error(messageOf(error));
  void vscode.window.showErrorMessage(`Tuxlet PoC: ${messageOf(error)}`, "Show Logs").then((choice) => {
    if (choice) log.show(true);
  });
}

/** Registers a command whose failures are reported instead of surfacing as a generic command error. */
function command<A extends unknown[]>(id: string, handler: (...args: A) => unknown): vscode.Disposable {
  return vscode.commands.registerCommand(id, guarded(handler));
}

/** Wraps a command or webview message handler so failures reach the user and the log. */
function guarded<A extends unknown[]>(handler: (...args: A) => unknown): (...args: A) => Promise<void> {
  return async (...args: A) => {
    try {
      await handler(...args);
    } catch (error) {
      reportError(error);
    }
  };
}

/**
 * Runs CLI work under a bottom-right progress notification that shows each step the CLI reports.
 * Steps are also written to the Tuxlet PoC log.
 */
function showProgress<T>(title: string, task: (onProgress: (step: string) => void) => Promise<T>): Thenable<T> {
  return vscode.window.withProgress(
    { location: vscode.ProgressLocation.Notification, title: `Tuxlet PoC: ${title}`, cancellable: false },
    (progress) => task((step) => progress.report({ message: step }))
  );
}

class EnvironmentItem extends vscode.TreeItem {
  constructor(readonly environment: Environment) {
    super(environment.name, vscode.TreeItemCollapsibleState.Collapsed);
    this.id = environment.id;
    this.description = `${environment.powerState} - ${environment.recipe}`;
    this.tooltip = `${environment.name}\n${environment.vmSize}\n${environment.region}\n${environment.resourceGroup}`;
    this.iconPath = new vscode.ThemeIcon(environment.powerState === "running" ? "vm-running" : "vm");
    this.contextValue = "tuxletEnvironment";
  }
}

class EnvironmentDetailItem extends vscode.TreeItem {
  constructor(environment: Environment, key: string, label: string, value: string, icon: vscode.ThemeIcon) {
    super(label, vscode.TreeItemCollapsibleState.None);
    this.id = `${environment.id}:${key}`;
    this.description = value;
    this.tooltip = `${label}: ${value}`;
    this.iconPath = icon;
    this.contextValue = "tuxletEnvironmentDetail";
  }
}

class AdminSubscriptionItem extends vscode.TreeItem {
  constructor(subscriptionId: string) {
    super("Open Subscription Management", vscode.TreeItemCollapsibleState.None);
    this.id = `subscription:${subscriptionId}`;
    this.description = "VM table and admin actions";
    this.tooltip = `Manage all VMs in subscription ${subscriptionId}`;
    this.iconPath = new vscode.ThemeIcon("table");
    this.command = { command: "tuxletPoc.manageSubscription", title: "Open Subscription Management", arguments: [subscriptionId] };
  }
}

class AdminStatisticItem extends vscode.TreeItem {
  constructor(label: "Virtual machines" | "Users", count: number, subscriptionId: string) {
    super(label, vscode.TreeItemCollapsibleState.None);
    this.id = `subscription:${subscriptionId}:${label}`;
    this.description = String(count);
    this.iconPath = new vscode.ThemeIcon(label === "Users" ? "organization" : "vm");
    this.tooltip = label === "Users"
      ? `${count} distinct VM owners in this subscription; not all onboarded users.`
      : `${count} VMs across all resource groups in this subscription.`;
    this.contextValue = "tuxletAdminStatistic";
  }
}

type EnvironmentTreeItem = EnvironmentItem | EnvironmentDetailItem | AdminSubscriptionItem | AdminStatisticItem;

class EnvironmentProvider implements vscode.TreeDataProvider<EnvironmentTreeItem> {
  subscriptionId?: string;
  private readonly changed = new vscode.EventEmitter<void>();
  readonly onDidChangeTreeData = this.changed.event;

  constructor(private readonly admin = false) {}

  refresh(): void {
    this.changed.fire();
  }

  getTreeItem(element: EnvironmentTreeItem): vscode.TreeItem {
    return element;
  }

  async getChildren(element?: EnvironmentTreeItem): Promise<EnvironmentTreeItem[]> {
    if (element instanceof EnvironmentDetailItem || element instanceof AdminSubscriptionItem || element instanceof AdminStatisticItem) return [];
    if (element instanceof EnvironmentItem) return environmentDetails(element.environment);
    // VS Code asks for the roots as soon as the view shows; activation refreshes it once the CLI is verified.
    if (!verified) return [];
    const subscriptionId = this.subscriptionId;
    if (this.admin && !subscriptionId) return [];
    if (this.admin && subscriptionId) {
      const values = await cli.run<Environment[]>(["list", "--subscription", subscriptionId]);
      const summary = summarizeSubscription(values);
      return [
        new AdminStatisticItem("Virtual machines", summary.virtualMachines, subscriptionId),
        new AdminStatisticItem("Users", summary.users, subscriptionId),
        new AdminSubscriptionItem(subscriptionId)
      ];
    }
    const values = await cli.run<Environment[]>(["list"]);
    return values.map((value) => new EnvironmentItem(value));
  }
}

function environmentDetails(environment: Environment): EnvironmentDetailItem[] {
  const statusColor = new vscode.ThemeColor(
    environment.powerState === "running" ? "testing.iconPassed" : "disabledForeground"
  );
  return [
    new EnvironmentDetailItem(
      environment,
      "status",
      "Power state",
      environment.powerState,
      new vscode.ThemeIcon("circle-filled", statusColor)
    ),
    new EnvironmentDetailItem(environment, "size", "VM size", environment.vmSize, new vscode.ThemeIcon("server")),
    new EnvironmentDetailItem(environment, "recipe", "Recipe", environment.recipe ?? "Unmanaged", new vscode.ThemeIcon("package")),
    new EnvironmentDetailItem(environment, "region", "Region", environment.region, new vscode.ThemeIcon("globe")),
    new EnvironmentDetailItem(
      environment,
      "resource-group",
      "Resource group",
      environment.resourceGroup,
      new vscode.ThemeIcon("folder")
    ),
    new EnvironmentDetailItem(environment, "owner", "Owner", environment.owner ?? "Unknown", new vscode.ThemeIcon("account")),
    new EnvironmentDetailItem(environment, "expires", "Expires", environment.expiresAt ?? "Not configured", new vscode.ThemeIcon("calendar")),
    new EnvironmentDetailItem(environment, "resource-id", "Resource ID", environment.id, new vscode.ThemeIcon("symbol-key"))
  ];
}

class OperationItem extends vscode.TreeItem {
  constructor(readonly operation: Operation) {
    super(
      `${operation.command}${operation.target ? ` - ${operation.target}` : ""}`,
      operation.steps?.length ? vscode.TreeItemCollapsibleState.Collapsed : vscode.TreeItemCollapsibleState.None
    );
    this.id = operation.id;
    this.description =
      operation.progress === undefined
        ? operation.status
        : `${operation.progress}%${operation.currentStep ? ` - ${operation.currentStep}` : ""}`;
    this.tooltip = new vscode.MarkdownString(
      [
        `**${operation.command}${operation.target ? `: ${operation.target}` : ""}**`,
        "",
        `Status: ${operation.status}`,
        operation.progress === undefined ? undefined : `Progress: ${operation.progress}%`,
        operation.currentStep ? `Current step: ${operation.currentStep}` : undefined,
        operation.deploymentName ? `Deployment: \`${operation.deploymentName}\`` : undefined,
        `Started: ${operation.startedAt}`,
        "",
        operation.detail
      ]
        .filter((line): line is string => line !== undefined)
        .join("\n")
    );
    this.iconPath = new vscode.ThemeIcon(
      operation.status === "succeeded" ? "pass" : operation.status === "failed" ? "error" :
        ["running", "submitting"].includes(operation.status) ? "loading~spin" : "warning"
    );
    const reconcile = ["interrupted", "unknown", "running", "submitting"].includes(operation.status);
    this.contextValue = operation.deploymentId
      ? reconcile
        ? "tuxletInterruptedDeploymentOperation"
        : "tuxletDeploymentOperation"
      : reconcile
        ? "tuxletInterruptedOperation"
        : "tuxletOperation";
  }
}

class OperationStepItem extends vscode.TreeItem {
  constructor(operation: Operation, readonly step: OperationStep, index: number) {
    super(step.label, vscode.TreeItemCollapsibleState.None);
    this.id = `${operation.id}:step:${index}`;
    this.description = step.detail;
    this.tooltip = `${step.resourceType}\n${step.status}: ${step.detail}`;
    this.iconPath = new vscode.ThemeIcon(
      step.status === "succeeded"
        ? "pass-filled"
        : step.status === "failed"
          ? "error"
          : step.status === "running"
            ? "loading~spin"
            : "circle-outline"
    );
    this.contextValue = "tuxletOperationStep";
  }
}

type OperationTreeItem = OperationItem | OperationStepItem;

class OperationProvider implements vscode.TreeDataProvider<OperationTreeItem> {
  private readonly changed = new vscode.EventEmitter<void>();
  readonly onDidChangeTreeData = this.changed.event;
  private generation = 0;
  private loading?: { generation: number; values: Promise<Operation[]> };

  refresh(): void {
    this.generation += 1;
    this.changed.fire();
  }

  getTreeItem(element: OperationTreeItem): vscode.TreeItem {
    return element;
  }

  async getChildren(element?: OperationTreeItem): Promise<OperationTreeItem[]> {
    if (element instanceof OperationStepItem) return [];
    if (element instanceof OperationItem) {
      return (element.operation.steps ?? []).map(
        (step, index) => new OperationStepItem(element.operation, step, index)
      );
    }
    if (!verified) return [];
    return (await this.load()).map((value) => new OperationItem(value));
  }

  /** Shares one in-flight fetch between tree requests until the next refresh(), so refreshes do not pile up CLI processes. */
  private load(): Promise<Operation[]> {
    if (this.loading?.generation === this.generation) return this.loading.values;
    const loading = { generation: this.generation, values: this.fetch() };
    this.loading = loading;
    const settle = () => {
      if (this.loading === loading) this.loading = undefined;
    };
    loading.values.then(settle, settle);
    return loading.values;
  }

  private async fetch(): Promise<Operation[]> {
    const values = await cli.run<Operation[]>(["operations", "list"]);
    return Promise.all(values.slice(0, 8).map((value) =>
      value.status === "running" || value.status === "submitting" || value.status === "unknown"
        ? cli.run<Operation>(["operations", "show", value.id]) : value
    ));
  }
}

async function refresh(environments: EnvironmentProvider, operations: OperationProvider): Promise<void> {
  environments.refresh();
  operations.refresh();
  await vscode.commands.executeCommand("tuxletPoc.refreshAdmin");
}

async function openDeployment(item?: OperationItem): Promise<void> {
  if (!item?.operation.deploymentId) {
    void vscode.window.showErrorMessage("This operation does not have an Azure deployment.");
    return;
  }

  const deploymentUrl = `https://portal.azure.com/#@/resource${item.operation.deploymentId}/overview`;
  await vscode.env.openExternal(vscode.Uri.parse(deploymentUrl));
}

async function switchContext(environments: EnvironmentProvider, operations: OperationProvider): Promise<void> {
  const contexts = await cli.run<Context[]>(["context", "list"]);
  const selected = await vscode.window.showQuickPick(
    contexts.map((context) => ({
      label: context.name,
      description: context.active ? "active" : context.subscriptionName,
      detail: `${context.region} - ${context.resourceGroup}${context.provisioned ? "" : " - not provisioned"}`,
      context
    })),
    { title: "Tuxlet PoC: Select context" }
  );
  if (!selected) return;
  await showProgress(`switching to ${selected.context.name}`, (onProgress) =>
    cli.run(["context", "use", selected.context.name], { onProgress })
  );
  await refresh(environments, operations);
  void vscode.window.showInformationMessage(`Active context: ${selected.context.name}.`);
}

async function createEnvironment(environments: EnvironmentProvider, operations: OperationProvider): Promise<void> {
  const recipes = await cli.run<Recipe[]>(["catalog", "list"]);
  const recipe = await vscode.window.showQuickPick(
    recipes.map((value) => ({
      label: value.displayName,
      description: value.id,
      detail: value.description,
      recipe: value
    })),
    { title: "Create Environment: Recipe" }
  );
  if (!recipe) return;
  const name = await vscode.window.showInputBox({
    title: "Create Environment: Name",
    value: `tux-${recipe.recipe.id}`,
    validateInput: (value) => (/^[a-z][a-z0-9-]{2,40}$/u.test(value) ? undefined : "Use 3-41 lowercase letters, numbers, or hyphens.")
  });
  if (!name) return;
  const size = await vscode.window.showQuickPick(recipe.recipe.sizes, {
    title: "Create Environment: VM size",
    placeHolder: recipe.recipe.defaultSize
  });
  if (!size) return;
  const result = await showProgress(`creating ${name}`, (onProgress) =>
    cli.run<MutationResult>(["create", "--recipe", recipe.recipe.id, "--name", name, "--size", size], { onProgress })
  );
  await refresh(environments, operations);
  void vscode.window.showInformationMessage(result.message);
}

async function unprovisionInfrastructure(subscriptionId?: string): Promise<void> {
  const contexts = await cli.run<Context[]>(["context", "list"]);
  const selected = await vscode.window.showQuickPick(
    contexts.filter((value) => !subscriptionId || value.subscriptionId === subscriptionId).map((value) => ({
      label: value.name,
      description: value.subscriptionName,
      detail: `${value.subscriptionId} - ${value.resourceGroup}`,
      context: value
    })),
    { title: "Admin: Unprovision infrastructure" }
  );
  if (!selected) return;
  const mode = await vscode.window.showQuickPick(
    [
      { label: "Infrastructure only", detail: "Blocked while dependent VMs exist.", includeVms: false },
      { label: "Full teardown", detail: "Also remove owned VMs; their actual Azure disk/NIC delete policies apply.", includeVms: true }
    ],
    { title: `Unprovision ${selected.context.name}: Choose scope` }
  );
  if (!mode) return;
  const plan = await showProgress(`previewing unprovision of ${selected.context.name}`, (onProgress) =>
    cli.unprovision(selected.context.name, mode.includeVms, false, { onProgress })
  );
  const detail = [
    `Subscription: ${plan.context.subscriptionName} (${plan.context.subscriptionId})`,
    `Context resource group: ${plan.context.resourceGroup}`,
    `Scope: ${plan.scope}`,
    "",
    "Remove:",
    ...plan.removed.map((value) => `- ${value}`),
    ...(plan.removed.length ? [] : ["- Nothing provisioned."]),
    "",
    "Retain:",
    ...plan.retained.map((value) => `- ${value}`),
    "",
    "Azure mode: confirmed execution deletes the listed resources."
  ].join("\n");
  if (!plan.canUnprovision) {
    await vscode.window.showErrorMessage(
      "Infrastructure teardown is blocked by dependent VMs. Remove them first or choose Full teardown.",
      { modal: true, detail: `${detail}\n\nBlocking VMs:\n${plan.blockingVms.join("\n")}` }
    );
    return;
  }
  const choice = await vscode.window.showWarningMessage(
    `Unprovision ${plan.context.name}?${mode.includeVms ? " VM disk/NIC delete policies apply." : ""}`,
    { modal: true, detail },
    "Unprovision"
  );
  if (choice !== "Unprovision") return;
  const result = await showProgress(`unprovisioning ${selected.context.name}`, (onProgress) =>
    cli.unprovision(selected.context.name, mode.includeVms, true, { onProgress })
  );
  await vscode.commands.executeCommand("tuxletPoc.refreshAdmin");
  void vscode.window.showInformationMessage(result.message);
}

async function showSubscriptionManagement(
  subscriptionId: string,
  environments: EnvironmentProvider,
  operations: OperationProvider,
  notices: ServiceNotices
): Promise<void> {
  const contexts = await cli.run<Context[]>(["context", "list"]);
  const selected = contexts.find((value) => value.subscriptionId === subscriptionId);
  if (!selected) throw new Error(`Subscription "${subscriptionId}" was not found in your contexts.`);
  let values = await cli.run<Environment[]>(["list", "--subscription", subscriptionId]);
  const panel = vscode.window.createWebviewPanel(
    "tuxletPoc.subscription",
    `${selected.subscriptionName} | Subscription Management`,
    vscode.ViewColumn.Active,
    { enableScripts: true }
  );
  const document = (banner: string) => subscriptionHtml(
    selected, values, panel.webview.cspSource, randomBytes(16).toString("base64"), banner
  );
  await notices.attachPanel(panel, { subscriptionId }, document);
  panel.webview.onDidReceiveMessage(guarded(async (message: { action?: string; resourceId?: string } & NoticeMessage) => {
    if (message.noticeAction) {
      await notices.handleMessage(message, { subscriptionId });
      return;
    }
    switch (message.action) {
      case "refresh":
        values = await cli.run<Environment[]>(["list", "--subscription", subscriptionId]);
        panel.webview.html = document(await notices.subscriptionBanner(subscriptionId));
        await vscode.commands.executeCommand("tuxletPoc.refreshAdmin");
        return;
      case "select-subscription":
        await vscode.commands.executeCommand("tuxletPoc.selectAdminSubscription");
        return;
      case "portal": {
        const opened = await vscode.env.openExternal(
          vscode.Uri.parse(`https://portal.azure.com/#@/resource/subscriptions/${encodeURIComponent(subscriptionId)}/overview`)
        );
        if (!opened) void vscode.window.showErrorMessage("Could not open the subscription in Azure Portal.");
        return;
      }
      case "unprovision":
        await unprovisionInfrastructure(subscriptionId);
        return;
    }
    const environment = values.find((value) => value.id === message.resourceId);
    if (!environment) {
      void vscode.window.showErrorMessage("Select a VM from this subscription before managing it.");
      return;
    }
    const item = new EnvironmentItem(environment);
    switch (message.action) {
      case "details":
        await showEnvironment(item, environments, operations, notices);
        break;
      case "start":
      case "stop":
      case "restart":
        await lifecycle(message.action, item, environments, operations);
        break;
      case "delete":
        await deleteEnvironment(item, environments, operations);
        break;
      default:
        void vscode.window.showErrorMessage(`Unsupported subscription action "${message.action}".`);
    }
  }));
}

async function showEnvironment(
  item: EnvironmentItem | undefined,
  environments: EnvironmentProvider,
  operations: OperationProvider,
  notices: ServiceNotices
): Promise<void> {
  const environment = await requireEnvironment(item);
  const panel = vscode.window.createWebviewPanel(
    "tuxletPoc.environment",
    `${environment.name} | Details`,
    vscode.ViewColumn.Active,
    { enableScripts: true }
  );
  await notices.attachPanel(panel, { resourceId: environment.id }, (banner) =>
    environmentHtml(
      environment,
      panel.webview.cspSource,
      randomBytes(16).toString("base64"),
      banner
    )
  );
  panel.webview.onDidReceiveMessage(guarded(async (message: { action?: string } & NoticeMessage) => {
    if (message.noticeAction) {
      await notices.handleMessage(message, { resourceId: environment.id });
      return;
    }
    const item = new EnvironmentItem(environment);
    switch (message.action) {
      case "portal":
        await vscode.env.openExternal(vscode.Uri.parse(`https://portal.azure.com/#@/resource${environment.id}/overview`));
        break;
      case "connect":
        await connect(item, operations);
        break;
      case "connect-vscode":
        await connectVsCode(item, operations);
        break;
      case "rdp":
        await openRdp(item);
        break;
      case "rdp-yubikey":
        await openRdp(item, true);
        break;
      case "yubikey":
        await forwardYubikey(item);
        break;
      case "stop-yubikey":
        await stopYubikey(item);
        break;
      case "start":
      case "stop":
      case "restart":
        await lifecycle(message.action, item, environments, operations);
        break;
      case "delete":
        await deleteEnvironment(item, environments, operations);
        break;
    }
  }));
}

async function connect(item: EnvironmentItem | undefined, operations: OperationProvider): Promise<void> {
  const environment = await requireEnvironment(item);
  const prepared = await prepareConnection(environment);
  operations.refresh();
  if (!prepared.sshConfigFile) throw new Error("CLI returned no SSH configuration file.");
  const terminal = vscode.window.createTerminal({
    name: `SSH: ${environment.name}`,
    iconPath: new vscode.ThemeIcon("terminal"),
    shellPath: "ssh",
    shellArgs: ["-F", prepared.sshConfigFile, prepared.sshHost]
  });
  terminal.show();
}

async function connectVsCode(item: EnvironmentItem | undefined, operations: OperationProvider): Promise<void> {
  const environment = await requireEnvironment(item);
  const target = await vscode.window.showQuickPick(
    [
      {
        label: "Connect in Current Window",
        description: "Replace this window with the remote VM workspace",
        forceNewWindow: false
      },
      {
        label: "Connect in New Window",
        description: "Keep this window open and launch a separate remote window",
        forceNewWindow: true
      }
    ],
    {
      title: `Connect to ${environment.name} with VS Code`,
      placeHolder: "Choose where to open the Remote SSH session"
    }
  );
  if (!target) return;

  const prepared = await prepareConnection(environment);
  operations.refresh();

  const remoteUri = vscode.Uri.parse(`vscode-remote://ssh-remote+${encodeURIComponent(prepared.sshHost)}/`);
  await vscode.commands.executeCommand(
    "vscode.openFolder",
    remoteUri,
    target.forceNewWindow ? { forceNewWindow: true } : { forceReuseWindow: true }
  );
}

/** Opens (or reuses) the Bastion tunnel and SSH configuration for a VM. */
function prepareConnection(environment: Environment): Thenable<PreparedConnection> {
  return showProgress(`connecting to ${environment.name}`, (onProgress) =>
    cli.run<PreparedConnection>(["connect", environment.id, "--prepare", "--editor", "vscode"], { onProgress })
  );
}

async function selectYubikey(): Promise<string | undefined> {
  const { busIds } = await cli.run<{ busIds: string[] }>(["options", "yubikeys"]);
  if (busIds.length === 0) throw new Error("No supported, shared, unattached YubiKey found.");
  if (busIds.length === 1) return busIds[0];
  const selected = await vscode.window.showQuickPick(
    busIds.map((busId) => ({ label: busId, description: "Shared YubiKey", busId })),
    { title: "Select a YubiKey to forward", placeHolder: "Choose the USB bus ID shown by usbipd list" }
  );
  return selected?.busId;
}

async function forwardYubikey(item?: EnvironmentItem): Promise<void> {
  const environment = await requireEnvironment(item);
  const busId = await selectYubikey();
  if (!busId) return;
  const session = await showProgress(`forwarding a YubiKey to ${environment.name}`, (onProgress) =>
    cli.run<ConnectionSession>(["yubikey", environment.id, "--bus-id", busId], { onProgress })
  );
  await vscode.window.showInformationMessage(
    `YubiKey forwarding is ready for ${environment.name} (USB bus ${busId}, session ${session.id}). Use Stop YubiKey Forwarding for this VM when finished.`
  );
}

async function stopYubikey(item?: EnvironmentItem): Promise<void> {
  const environment = await requireEnvironment(item);
  const sessions = (await cli.run<ConnectionSession[]>(["connections", "list"])).filter(
    (session) => session.kind === "yubikey" && session.resourceId.toLowerCase() === environment.id.toLowerCase()
  );
  if (sessions.length === 0) {
    await vscode.window.showInformationMessage(`No YubiKey forwarding sessions found for ${environment.name}.`);
    return;
  }
  const selected = sessions.length === 1 ? sessions[0] : (await vscode.window.showQuickPick(
    sessions.map((session) => ({ label: session.id, description: session.status, session })),
    { title: `Stop YubiKey forwarding to ${environment.name}`, placeHolder: "Choose the forwarding session to close" }
  ))?.session;
  if (!selected) return;
  await showProgress(`stopping YubiKey forwarding to ${environment.name}`, (onProgress) =>
    cli.run(["connections", "close", selected.id], { onProgress })
  );
  await vscode.window.showInformationMessage(`YubiKey forwarding stopped for ${environment.name} (session ${selected.id}).`);
}

async function openRdp(item?: EnvironmentItem, withYubikey = false): Promise<void> {
  const environment = await requireEnvironment(item);
  const args = ["rdp", environment.id, "--prepare"];
  if (withYubikey) {
    const busId = await selectYubikey();
    if (!busId) return;
    args.push("--yubikey", "--bus-id", busId);
  }
  const prepared = await showProgress(`preparing Remote Desktop to ${environment.name}`, (onProgress) =>
    cli.run<PreparedConnection>(args, { onProgress })
  );
  const address = prepared.address;
  if (!address) throw new Error("CLI returned no RDP address.");
  const forwarding = prepared.yubikey
    ? `YubiKey forwarding session: ${prepared.yubikey.id}. Use Stop YubiKey Forwarding for this VM when finished.`
    : "";
  if (platform() === "win32") {
    log.info(`Launching mstsc.exe for ${address}.`);
    await new Promise<void>((resolve, reject) => {
      // windowsHide also hides MSTSC's connected desktop, not just console windows.
      const client = spawn("mstsc.exe", [`/v:${address}`], { detached: true, stdio: "ignore", windowsHide: false });
      client.once("error", (error) => reject(new Error(
        `Could not launch mstsc.exe: ${error.message}. RDP is ready at ${address}; open your Remote Desktop client manually.`
      )));
      client.once("spawn", () => {
        client.unref();
        resolve();
      });
    });
    await vscode.window.showInformationMessage(
      `Remote Desktop opened for ${environment.name} at ${address}.${forwarding ? ` ${forwarding}` : ""}`
    );
    return;
  }
  await vscode.window.showInformationMessage(
    `RDP is ready at ${address}. Open your Remote Desktop client and sign in with the guest user/password.`,
    {
      modal: true,
      detail: "For first-time guest setup, run `tux rdp VM --setup`, then `tux ssh VM -- sudo passwd GUEST_USER` (default user: tuxlet)." +
        (forwarding ? `\n${forwarding}` : "")
    }
  );
}

async function lifecycle(
  action: "start" | "stop" | "restart",
  item: EnvironmentItem | undefined,
  environments: EnvironmentProvider,
  operations: OperationProvider
): Promise<void> {
  const environment = await requireEnvironment(item);
  const verb = { start: "starting", stop: "stopping", restart: "restarting" }[action];
  const result = await showProgress(`${verb} ${environment.name}`, (onProgress) =>
    cli.run<MutationResult>([action, environment.id], { onProgress })
  );
  await refresh(environments, operations);
  void vscode.window.showInformationMessage(result.message);
}

async function deleteEnvironment(
  item: EnvironmentItem | undefined,
  environments: EnvironmentProvider,
  operations: OperationProvider
): Promise<void> {
  const environment = await requireEnvironment(item);
  const choice = await vscode.window.showWarningMessage(
    `Delete ${environment.name}? Its Azure OS disk, NIC and data disk delete policies apply. Inspect tux delete --dry-run for details.`,
    { modal: true },
    "Delete"
  );
  if (choice !== "Delete") return;
  const result = await showProgress(`deleting ${environment.name}`, (onProgress) =>
    cli.run<MutationResult>(["delete", environment.id, "--yes"], { onProgress })
  );
  await refresh(environments, operations);
  void vscode.window.showInformationMessage(result.message);
}

async function showDoctor(): Promise<void> {
  const result = await showProgress("running doctor checks", (onProgress) => cli.run<DoctorReport>(["doctor"], { onProgress }));
  const detail = result.checks.map((check) => `${check.name}: ${check.status} - ${check.detail}`).join("\n");
  void vscode.window.showInformationMessage(`Tuxlet PoC doctor: ${result.overall}`, { modal: true, detail });
}

async function resumeOperation(item: OperationItem | undefined, operations: OperationProvider): Promise<void> {
  if (!item) return;
  const id = item.operation.id;
  const result = await showProgress(`resuming ${id}`, (onProgress) =>
    cli.run<MutationResult & Partial<Operation>>(["operations", "resume", id], { onProgress })
  );
  operations.refresh();
  void vscode.window.showInformationMessage(result.message ?? `${result.status}: ${result.detail}`);
}

async function requireEnvironment(item?: EnvironmentItem): Promise<Environment> {
  if (item) return item.environment;
  const environments = await cli.run<Environment[]>(["list"]);
  const selected = await vscode.window.showQuickPick(
    environments.map((environment) => ({
      label: environment.name,
      description: environment.powerState,
      environment
    })),
    { title: "Select environment" }
  );
  if (!selected) throw new Error("No environment selected.");
  return selected.environment;
}
