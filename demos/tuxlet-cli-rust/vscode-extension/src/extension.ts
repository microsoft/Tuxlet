import { randomBytes } from "crypto";
import * as vscode from "vscode";
import { ServiceNotices, type NoticeMessage } from "./notices";
import { environmentHtml, subscriptionHtml } from "./pages";
import { MockSshTerminal } from "./terminal";
import {
  Tux,
  locateTux,
  summarizeSubscription,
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

export async function activate(context: vscode.ExtensionContext): Promise<void> {
  cli = new Tux(() =>
    locateTux({
      configured: vscode.workspace.getConfiguration("tuxletRust").get<string>("cliPath"),
      extensionPath: context.extensionPath
    })
  );
  const notices = new ServiceNotices(<T>(args: string[]) => cli.run<T>(args));
  const environments = new EnvironmentProvider();
  const adminEnvironments = new EnvironmentProvider(true);
  const adminView = vscode.window.createTreeView("tuxletRust.adminVms", { treeDataProvider: adminEnvironments });
  adminView.description = "Select a subscription";
  const operations = new OperationProvider();
  const status = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 50);
  status.command = "tuxletRust.switchContext";
  status.text = "$(beaker) Tuxlet Mock";
  status.tooltip = "Local mock only, backed by the Rust tux CLI. Click to switch context.";
  status.show();

  context.subscriptions.push(
    status,
    notices,
    vscode.window.registerWebviewViewProvider("tuxletRust.notices", notices, {
      webviewOptions: { retainContextWhenHidden: true }
    }),
    vscode.commands.registerCommand("tuxletRust.previewNotices", () => notices.preview()),
    vscode.commands.registerCommand("tuxletRust.refreshNotices", () => notices.refresh()),
    vscode.commands.registerCommand("tuxletRust.resetNoticeDismissals", () => notices.resetDismissals()),
    vscode.commands.registerCommand("tuxletRust.open", () => vscode.commands.executeCommand("workbench.view.extension.tuxletRust")),
    adminView,
    vscode.commands.registerCommand("tuxletRust.selectAdminSubscription", async () => {
      const contexts = await cli.run<Context[]>(["context", "list"]);
      const subscriptions = [...new Map(contexts.map((value) => [value.subscriptionId, value])).values()];
      const selected = await vscode.window.showQuickPick(
        subscriptions.map((value) => ({
          label: value.subscriptionName,
          description: value.subscriptionId,
          context: value
        })),
        { title: "Admin: Select subscription (static fixtures; no RBAC check)" }
      );
      if (!selected) return;
      adminEnvironments.subscriptionId = selected.context.subscriptionId;
      adminView.description = selected.context.subscriptionName;
      adminEnvironments.refresh();
      await notices.selectSubscription(selected.context.subscriptionId);
      await vscode.commands.executeCommand("tuxletRust.manageSubscription", selected.context.subscriptionId);
    }),
    vscode.commands.registerCommand("tuxletRust.manageSubscription", async (subscriptionId?: string) => {
      const selected = subscriptionId ?? adminEnvironments.subscriptionId;
      if (!selected) {
        await vscode.commands.executeCommand("tuxletRust.selectAdminSubscription");
        return;
      }
      await showSubscriptionManagement(selected, environments, operations, notices);
    }),
    vscode.commands.registerCommand("tuxletRust.unprovision", () => unprovisionInfrastructure(adminEnvironments.subscriptionId)),
    vscode.commands.registerCommand("tuxletRust.refreshAdmin", () => adminEnvironments.refresh()),
    vscode.window.registerTreeDataProvider("tuxletRust.environments", environments),
    vscode.window.registerTreeDataProvider("tuxletRust.operations", operations),
    vscode.commands.registerCommand("tuxletRust.refresh", () => refresh(environments, operations)),
    vscode.commands.registerCommand("tuxletRust.switchContext", () => switchContext(environments, operations)),
    vscode.commands.registerCommand("tuxletRust.create", () => createEnvironment(environments, operations)),
    vscode.commands.registerCommand("tuxletRust.show", (item?: EnvironmentItem) => showEnvironment(item, environments, operations, notices)),
    vscode.commands.registerCommand("tuxletRust.connect", (item?: EnvironmentItem) => connect(item, operations)),
    vscode.commands.registerCommand("tuxletRust.connectVsCode", (item?: EnvironmentItem) =>
      connectVsCode(item, operations)
    ),
    vscode.commands.registerCommand("tuxletRust.fix", (item?: EnvironmentItem) => fixEnvironment(item)),
    vscode.commands.registerCommand("tuxletRust.start", (item?: EnvironmentItem) => lifecycle("start", item, environments, operations)),
    vscode.commands.registerCommand("tuxletRust.stop", (item?: EnvironmentItem) => lifecycle("stop", item, environments, operations)),
    vscode.commands.registerCommand("tuxletRust.restart", (item?: EnvironmentItem) => lifecycle("restart", item, environments, operations)),
    vscode.commands.registerCommand("tuxletRust.delete", (item?: EnvironmentItem) => deleteEnvironment(item, environments, operations)),
    vscode.commands.registerCommand("tuxletRust.doctor", () => showDoctor()),
    vscode.commands.registerCommand("tuxletRust.openDeployment", (item?: OperationItem) => openDeployment(item)),
    vscode.commands.registerCommand("tuxletRust.resumeOperation", (item?: OperationItem) => resumeOperation(item, operations))
  );
  try {
    await notices.refresh();
  } catch (error) {
    const choice = await vscode.window.showErrorMessage(
      `Tuxlet Mock: ${error instanceof Error ? error.message : String(error)}`,
      "Open Settings"
    );
    if (choice) await vscode.commands.executeCommand("workbench.action.openSettings", "tuxletRust.cliPath");
  }
}

class EnvironmentItem extends vscode.TreeItem {
  constructor(readonly environment: Environment) {
    super(environment.name, vscode.TreeItemCollapsibleState.Collapsed);
    this.id = environment.id;
    this.description = `${environment.powerState} - ${environment.recipe ?? "unmanaged"}`;
    this.tooltip = `${environment.name}\n${environment.vmSize}\n${environment.region}\n${environment.resourceGroup}`;
    this.iconPath = new vscode.ThemeIcon(environment.powerState === "running" ? "vm-running" : "vm");
    this.contextValue = "tuxletRustEnvironment";
  }
}

class EnvironmentDetailItem extends vscode.TreeItem {
  constructor(environment: Environment, key: string, label: string, value: string, icon: vscode.ThemeIcon) {
    super(label, vscode.TreeItemCollapsibleState.None);
    this.id = `${environment.id}:${key}`;
    this.description = value;
    this.tooltip = `${label}: ${value}`;
    this.iconPath = icon;
    this.contextValue = "tuxletRustEnvironmentDetail";
  }
}

class AdminSubscriptionItem extends vscode.TreeItem {
  constructor(subscriptionId: string) {
    super("Open Subscription Management", vscode.TreeItemCollapsibleState.None);
    this.id = `subscription:${subscriptionId}`;
    this.description = "VM table and admin actions";
    this.tooltip = `Manage all VMs in subscription ${subscriptionId}`;
    this.iconPath = new vscode.ThemeIcon("table");
    this.command = { command: "tuxletRust.manageSubscription", title: "Open Subscription Management", arguments: [subscriptionId] };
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
    this.contextValue = "tuxletRustAdminStatistic";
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
    new EnvironmentDetailItem(environment, "recipe", "Recipe", environment.recipe ?? "None", new vscode.ThemeIcon("package")),
    new EnvironmentDetailItem(environment, "region", "Region", environment.region, new vscode.ThemeIcon("globe")),
    new EnvironmentDetailItem(
      environment,
      "resource-group",
      "Resource group",
      environment.resourceGroup,
      new vscode.ThemeIcon("folder")
    ),
    new EnvironmentDetailItem(environment, "owner", "Owner", environment.owner, new vscode.ThemeIcon("account")),
    new EnvironmentDetailItem(environment, "expires", "Expires", environment.expiresAt ?? "None", new vscode.ThemeIcon("calendar")),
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
      operation.status === "succeeded" ? "pass" : operation.status === "interrupted" ? "warning" : "loading~spin"
    );
    this.contextValue = operation.deploymentId
      ? operation.status === "interrupted"
        ? "tuxletRustInterruptedDeploymentOperation"
        : "tuxletRustDeploymentOperation"
      : operation.status === "interrupted"
        ? "tuxletRustInterruptedOperation"
        : "tuxletRustOperation";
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
    this.contextValue = "tuxletRustOperationStep";
  }
}

type OperationTreeItem = OperationItem | OperationStepItem;

class OperationProvider implements vscode.TreeDataProvider<OperationTreeItem> {
  private readonly changed = new vscode.EventEmitter<void>();
  readonly onDidChangeTreeData = this.changed.event;

  refresh(): void {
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
    const values = await cli.run<Operation[]>(["operations", "list"]);
    return values.slice(0, 8).map((value) => new OperationItem(value));
  }
}

async function refresh(environments: EnvironmentProvider, operations: OperationProvider): Promise<void> {
  environments.refresh();
  operations.refresh();
  await vscode.commands.executeCommand("tuxletRust.refreshAdmin");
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
    { title: "Tuxlet Mock: Select context" }
  );
  if (!selected) return;
  await cli.run(["context", "use", selected.context.name]);
  await refresh(environments, operations);
  void vscode.window.showInformationMessage(
    `Tuxlet Mock stub: previewed context ${selected.context.name}; selection was not persisted.`
  );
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
    validateInput: (value) =>
      /^(?=.{3,40}$)[a-z][a-z0-9-]*[a-z0-9]$/u.test(value)
        ? undefined
        : "Use 3-40 lowercase letters, numbers, or hyphens, starting with a letter and not ending with a hyphen."
  });
  if (!name) return;
  const size = await vscode.window.showQuickPick(recipe.recipe.sizes, {
    title: "Create Environment: VM size",
    placeHolder: recipe.recipe.defaultSize
  });
  if (!size) return;
  await vscode.window.withProgress(
    { location: vscode.ProgressLocation.Notification, title: `Tuxlet Mock: creating ${name}`, cancellable: false },
    () => cli.run(["create", "--recipe", recipe.recipe.id, "--name", name, "--size", size])
  );
  await refresh(environments, operations);
  void vscode.window.showInformationMessage(
    `Tuxlet Mock stub: captured the create flow for ${name}; no state or resource was changed.`
  );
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
    { title: "Admin: Unprovision infrastructure (static mock)" }
  );
  if (!selected) return;
  const mode = await vscode.window.showQuickPick(
    [
      { label: "Infrastructure only", detail: "Blocked while dependent VMs exist.", includeVms: false },
      { label: "Full teardown", detail: "Also remove context-owned VMs, NICs, OS disks, and data disks.", includeVms: true }
    ],
    { title: `Unprovision ${selected.context.name}: Choose scope` }
  );
  if (!mode) return;
  const plan = await cli.unprovision(selected.context.name, mode.includeVms, false);
  const detail = [
    `Subscription: ${plan.context.subscriptionName} (${plan.context.subscriptionId})`,
    `Context resource group: ${plan.context.resourceGroup}`,
    `Scope: ${plan.scope}`,
    "",
    "Remove:",
    ...plan.removed.map((value) => `- ${value}`),
    ...(plan.removed.length ? [] : ["- Nothing provisioned in this static fixture."]),
    "",
    "Retain:",
    ...plan.retained.map((value) => `- ${value}`),
    "",
    "Static mock only: no resources will actually change."
  ].join("\n");
  if (!plan.canUnprovision) {
    await vscode.window.showErrorMessage(
      "Infrastructure teardown is blocked by dependent VMs. Remove them first or choose Full teardown.",
      { modal: true, detail: `${detail}\n\nBlocking VMs:\n${plan.blockingVms.join("\n")}` }
    );
    return;
  }
  const choice = await vscode.window.showWarningMessage(
    `Unprovision ${plan.context.name}?${mode.includeVms ? " Full teardown includes data disk deletion." : ""}`,
    { modal: true, detail },
    "Unprovision"
  );
  if (choice !== "Unprovision") return;
  const result = await cli.unprovision(selected.context.name, mode.includeVms, true);
  await vscode.commands.executeCommand("tuxletRust.refreshAdmin");
  void vscode.window.showInformationMessage(`Tuxlet Mock stub: ${result.message}`);
}

async function showSubscriptionManagement(
  subscriptionId: string,
  environments: EnvironmentProvider,
  operations: OperationProvider,
  notices: ServiceNotices
): Promise<void> {
  const contexts = await cli.run<Context[]>(["context", "list"]);
  const selected = contexts.find((value) => value.subscriptionId === subscriptionId);
  if (!selected) throw new Error(`Subscription "${subscriptionId}" was not found in the static fixtures.`);
  let values = await cli.run<Environment[]>(["list", "--subscription", subscriptionId]);
  const panel = vscode.window.createWebviewPanel(
    "tuxletRust.subscription",
    `${selected.subscriptionName} | Subscription Management`,
    vscode.ViewColumn.Active,
    { enableScripts: true }
  );
  const document = (banner: string) => subscriptionHtml(
    selected, values, panel.webview.cspSource, randomBytes(16).toString("base64"), banner
  );
  await notices.attachPanel(panel, { subscriptionId }, document);
  panel.webview.onDidReceiveMessage(reportFailures(async (message: { action?: string; resourceId?: string } & NoticeMessage) => {
    if (message.noticeAction) {
      await notices.handleMessage(message, { subscriptionId });
      return;
    }
    switch (message.action) {
      case "refresh":
        values = await cli.run<Environment[]>(["list", "--subscription", subscriptionId]);
        panel.webview.html = document(await notices.subscriptionBanner(subscriptionId));
        await vscode.commands.executeCommand("tuxletRust.refreshAdmin");
        return;
      case "select-subscription":
        await vscode.commands.executeCommand("tuxletRust.selectAdminSubscription");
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

/** Webview message handlers run outside a command, so report their failures instead of dropping them. */
function reportFailures<T>(handler: (message: T) => Promise<void>): (message: T) => Promise<void> {
  return async (message) => {
    try {
      await handler(message);
    } catch (error) {
      void vscode.window.showErrorMessage(`Tuxlet Mock: ${error instanceof Error ? error.message : String(error)}`);
    }
  };
}

async function showEnvironment(
  item: EnvironmentItem | undefined,
  environments: EnvironmentProvider,
  operations: OperationProvider,
  notices: ServiceNotices
): Promise<void> {
  const environment = await requireEnvironment(item);
  const panel = vscode.window.createWebviewPanel(
    "tuxletRust.environment",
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
  panel.webview.onDidReceiveMessage(reportFailures(async (message: { action?: string } & NoticeMessage) => {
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
      case "fix":
        await fixEnvironment(item);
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
  const prepared = await cli.run<PreparedConnection>([
    "connect",
    environment.id,
    "--prepare",
    "--editor",
    "vscode"
  ]);
  operations.refresh();
  const terminal = vscode.window.createTerminal({
    name: `SSH: ${environment.name}`,
    iconPath: new vscode.ThemeIcon("terminal"),
    pty: new MockSshTerminal(environment, prepared)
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

  const prepared = await cli.run<PreparedConnection>([
    "connect",
    environment.id,
    "--prepare",
    "--editor",
    "vscode"
  ]);
  operations.refresh();

  const remoteUri = vscode.Uri.parse(`vscode-remote://ssh-remote+${encodeURIComponent(prepared.sshHost)}/`);
  if (prepared.mock) {
    void vscode.window.showInformationMessage(
      `Tuxlet Mock: would open ${environment.name} in ${target.forceNewWindow ? "a new" : "the current"} VS Code window.`
    );
    return;
  }

  await vscode.commands.executeCommand(
    "vscode.openFolder",
    remoteUri,
    target.forceNewWindow ? { forceNewWindow: true } : { forceReuseWindow: true }
  );
}

async function fixEnvironment(item?: EnvironmentItem): Promise<void> {
  const environment = await requireEnvironment(item);
  const problem = await vscode.window.showQuickPick(
    [
      "Cannot connect to the VM",
      "VM will not start",
      "VM is slow or unresponsive",
      "Development tools are not working",
      "Disk or storage problem",
      "Another problem"
    ],
    {
      title: `Fix ${environment.name}`,
      placeHolder: "What is the main problem?"
    }
  );
  if (!problem) return;

  const details = await vscode.window.showInputBox({
    title: `Fix ${environment.name}`,
    prompt: "Describe what happened, including any errors and what you expected.",
    placeHolder: "For example: SSH times out after the VM was restarted.",
    validateInput: (value) => (value.trim() ? undefined : "Describe the VM problem.")
  });
  if (!details) return;

  const prompt = [
    `Help me fix the Tuxlet VM "${environment.name}".`,
    "",
    `Problem: ${problem}`,
    `Details: ${details.trim()}`,
    "",
    "VM context:",
    `- Power state: ${environment.powerState}`,
    `- Recipe: ${environment.recipe ?? "None"}`,
    `- VM size: ${environment.vmSize}`,
    `- Region: ${environment.region}`,
    `- Resource group: ${environment.resourceGroup}`,
    `- Resource ID: ${environment.id}`,
    "",
    "Diagnose the likely cause, explain the checks you would run, and ask for confirmation before any disruptive repair."
  ].join("\n");

  await vscode.commands.executeCommand("workbench.action.chat.open", {
    query: prompt,
    isPartialQuery: true
  });
  void vscode.window.showInformationMessage(
    "VM context has been drafted in Chat. Select Tuxlet VM Doctor from the agent picker, review the prompt, and submit it."
  );
}

async function lifecycle(
  action: "start" | "stop" | "restart",
  item: EnvironmentItem | undefined,
  environments: EnvironmentProvider,
  operations: OperationProvider
): Promise<void> {
  const environment = await requireEnvironment(item);
  const result = await cli.run<MutationResult>([action, environment.id]);
  await refresh(environments, operations);
  void vscode.window.showInformationMessage(`Tuxlet Mock stub: ${result.message}`);
}

async function deleteEnvironment(
  item: EnvironmentItem | undefined,
  environments: EnvironmentProvider,
  operations: OperationProvider
): Promise<void> {
  const environment = await requireEnvironment(item);
  const choice = await vscode.window.showWarningMessage(
    `Are you sure you want to delete ${environment.name}? The VM, NIC, and OS disk will be removed; data disks will be retained.`,
    { modal: true },
    "Delete"
  );
  if (choice !== "Delete") return;
  const result = await cli.run<MutationResult>(["delete", environment.id, "--yes"]);
  await refresh(environments, operations);
  void vscode.window.showInformationMessage(`Tuxlet Mock stub: ${result.message}`);
}

async function showDoctor(): Promise<void> {
  const result = await cli.run<DoctorReport>(["doctor"]);
  const detail = result.checks.map((check) => `${check.name}: ${check.status} - ${check.detail}`).join("\n");
  void vscode.window.showInformationMessage(`Tuxlet Mock doctor: ${result.overall}`, { modal: true, detail });
}

async function resumeOperation(item: OperationItem | undefined, operations: OperationProvider): Promise<void> {
  if (!item) return;
  const result = await cli.run<MutationResult>(["operations", "resume", item.operation.id]);
  operations.refresh();
  void vscode.window.showInformationMessage(`Tuxlet Mock stub: ${result.message}`);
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
