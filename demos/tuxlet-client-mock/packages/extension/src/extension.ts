import { execFile } from "child_process";
import { randomBytes } from "crypto";
import * as path from "path";
import { promisify } from "util";
import * as vscode from "vscode";
import { ServiceNotices, escapeHtml, noticeScript, noticeStyles, type NoticeMessage } from "./notices";

const execFileAsync = promisify(execFile);

interface Environment {
  id: string;
  name: string;
  context: string;
  resourceGroup: string;
  region: string;
  recipe: string;
  vmSize: string;
  powerState: "running" | "deallocated";
  createdAt: string;
  expiresAt: string;
  owner: string;
}

interface Operation {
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

interface OperationStep {
  label: string;
  resourceType: string;
  status: "pending" | "running" | "succeeded" | "failed";
  detail: string;
}

interface Context {
  name: string;
  subscriptionId: string;
  subscriptionName: string;
  resourceGroup: string;
  region: string;
  provisioned: boolean;
  active: boolean;
}

interface UnprovisionPlan {
  context: Context;
  scope: string;
  removed: string[];
  retained: string[];
  blockingVms: string[];
  canUnprovision: boolean;
  message: string;
}

interface Recipe {
  id: string;
  displayName: string;
  description: string;
  defaultSize: string;
  sizes: string[];
  regions: string[];
}

interface PreparedConnection {
  nextAction: string;
  sshHost: string;
  localPort: number;
  mock?: boolean;
}

let cli: Cli;

export async function activate(context: vscode.ExtensionContext): Promise<void> {
  cli = new Cli(context.extensionPath);
  const notices = new ServiceNotices(<T>(args: string[]) => cli.run<T>(args));
  const environments = new EnvironmentProvider();
  const adminEnvironments = new EnvironmentProvider(true);
  const adminView = vscode.window.createTreeView("tuxletMock.adminVms", { treeDataProvider: adminEnvironments });
  adminView.description = "Select a subscription";
  const operations = new OperationProvider();
  const status = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 50);
  status.command = "tuxletMock.switchContext";
  status.text = "$(beaker) Tuxlet Mock";
  status.tooltip = "Local mock only. Click to switch context.";
  status.show();

  context.subscriptions.push(
    status,
    notices,
    vscode.window.registerWebviewViewProvider("tuxletMock.notices", notices, {
      webviewOptions: { retainContextWhenHidden: true }
    }),
    vscode.commands.registerCommand("tuxletMock.previewNotices", () => notices.preview()),
    vscode.commands.registerCommand("tuxletMock.refreshNotices", () => notices.refresh()),
    vscode.commands.registerCommand("tuxletMock.resetNoticeDismissals", () => notices.resetDismissals()),
    vscode.commands.registerCommand("tuxletMock.open", () => vscode.commands.executeCommand("workbench.view.extension.tuxletMock")),
    adminView,
    vscode.commands.registerCommand("tuxletMock.selectAdminSubscription", async () => {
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
      await vscode.commands.executeCommand("tuxletMock.manageSubscription", selected.context.subscriptionId);
    }),
    vscode.commands.registerCommand("tuxletMock.manageSubscription", async (subscriptionId?: string) => {
      const selected = subscriptionId ?? adminEnvironments.subscriptionId;
      if (!selected) {
        await vscode.commands.executeCommand("tuxletMock.selectAdminSubscription");
        return;
      }
      await showSubscriptionManagement(selected, environments, operations, notices);
    }),
    vscode.commands.registerCommand("tuxletMock.unprovision", () => unprovisionInfrastructure(adminEnvironments.subscriptionId)),
    vscode.commands.registerCommand("tuxletMock.refreshAdmin", () => adminEnvironments.refresh()),
    vscode.window.registerTreeDataProvider("tuxletMock.environments", environments),
    vscode.window.registerTreeDataProvider("tuxletMock.operations", operations),
    vscode.commands.registerCommand("tuxletMock.refresh", () => refresh(environments, operations)),
    vscode.commands.registerCommand("tuxletMock.switchContext", () => switchContext(environments, operations)),
    vscode.commands.registerCommand("tuxletMock.create", () => createEnvironment(environments, operations)),
    vscode.commands.registerCommand("tuxletMock.show", (item?: EnvironmentItem) => showEnvironment(item, environments, operations, notices)),
    vscode.commands.registerCommand("tuxletMock.connect", (item?: EnvironmentItem) => connect(item, operations)),
    vscode.commands.registerCommand("tuxletMock.connectVsCode", (item?: EnvironmentItem) =>
      connectVsCode(item, operations)
    ),
    vscode.commands.registerCommand("tuxletMock.fix", (item?: EnvironmentItem) => fixEnvironment(item)),
    vscode.commands.registerCommand("tuxletMock.start", (item?: EnvironmentItem) => lifecycle("start", item, environments, operations)),
    vscode.commands.registerCommand("tuxletMock.stop", (item?: EnvironmentItem) => lifecycle("stop", item, environments, operations)),
    vscode.commands.registerCommand("tuxletMock.restart", (item?: EnvironmentItem) => lifecycle("restart", item, environments, operations)),
    vscode.commands.registerCommand("tuxletMock.delete", (item?: EnvironmentItem) => deleteEnvironment(item, environments, operations)),
    vscode.commands.registerCommand("tuxletMock.doctor", () => showDoctor()),
    vscode.commands.registerCommand("tuxletMock.openDeployment", (item?: OperationItem) => openDeployment(item)),
    vscode.commands.registerCommand("tuxletMock.resumeOperation", (item?: OperationItem) => resumeOperation(item, operations))
  );
  await notices.refresh();
}

class Cli {
  private readonly entryPoint: string;

  constructor(extensionPath: string) {
    this.entryPoint = path.resolve(extensionPath, "..", "cli", "dist", "index.js");
  }

  async run<T>(args: string[]): Promise<T> {
    const { stdout, stderr } = await execFileAsync(process.execPath, [this.entryPoint, ...args, "--output", "json"], {
      windowsHide: true,
      env: { ...process.env, ELECTRON_RUN_AS_NODE: "1" }
    });
    if (stderr.trim()) throw new Error(stderr.trim());
    return JSON.parse(stdout) as T;
  }
}

class MockSshTerminal implements vscode.Pseudoterminal {
  private readonly writeEmitter = new vscode.EventEmitter<string>();
  readonly onDidWrite = this.writeEmitter.event;

  private readonly closeEmitter = new vscode.EventEmitter<void>();
  readonly onDidClose = this.closeEmitter.event;

  private readonly prompt: string;
  private input = "";

  constructor(
    private readonly environment: Environment,
    private readonly connection: PreparedConnection
  ) {
    this.prompt = `${environment.owner.split("@")[0]}@${environment.name}:~$ `;
  }

  open(): void {
    this.writeEmitter.fire(
      [
        `Preparing SSH connection to ${this.environment.name} through Azure Bastion...`,
        `ssh -p ${this.connection.localPort} ${this.environment.owner.split("@")[0]}@${this.connection.sshHost}`,
        "",
        "Tuxlet UI mock: no Bastion tunnel, network connection, or SSH process was started.",
        'Enter "exit" to close this mock terminal.',
        "",
        this.prompt
      ].join("\r\n")
    );
  }

  close(): void {}

  handleInput(data: string): void {
    for (const character of data) {
      if (character === "\r") {
        const command = this.input.trim();
        this.input = "";
        this.writeEmitter.fire("\r\n");
        if (command === "exit") {
          this.writeEmitter.fire("Mock SSH session closed.\r\n");
          this.closeEmitter.fire();
          return;
        }
        if (command) {
          this.writeEmitter.fire(`Tuxlet mock: "${command}" was not executed.\r\n`);
        }
        this.writeEmitter.fire(this.prompt);
      } else if (character === "\u007f") {
        if (this.input) {
          this.input = this.input.slice(0, -1);
          this.writeEmitter.fire("\b \b");
        }
      } else if (character === "\u0003") {
        this.input = "";
        this.writeEmitter.fire(`^C\r\n${this.prompt}`);
      } else {
        this.input += character;
        this.writeEmitter.fire(character);
      }
    }
  }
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
    this.command = { command: "tuxletMock.manageSubscription", title: "Open Subscription Management", arguments: [subscriptionId] };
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
    const subscriptionId = this.subscriptionId;
    if (this.admin && !subscriptionId) return [];
    if (this.admin && subscriptionId) {
      const values = await cli.run<Environment[]>(["list", "--subscription", subscriptionId]);
      const owners = new Set(values.map((value) => value.owner.trim().toLowerCase()).filter(Boolean));
      return [
        new AdminStatisticItem("Virtual machines", values.length, subscriptionId),
        new AdminStatisticItem("Users", owners.size, subscriptionId),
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
    new EnvironmentDetailItem(environment, "recipe", "Recipe", environment.recipe, new vscode.ThemeIcon("package")),
    new EnvironmentDetailItem(environment, "region", "Region", environment.region, new vscode.ThemeIcon("globe")),
    new EnvironmentDetailItem(
      environment,
      "resource-group",
      "Resource group",
      environment.resourceGroup,
      new vscode.ThemeIcon("folder")
    ),
    new EnvironmentDetailItem(environment, "owner", "Owner", environment.owner, new vscode.ThemeIcon("account")),
    new EnvironmentDetailItem(environment, "expires", "Expires", environment.expiresAt, new vscode.ThemeIcon("calendar")),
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
        ? "tuxletInterruptedDeploymentOperation"
        : "tuxletDeploymentOperation"
      : operation.status === "interrupted"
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
  await vscode.commands.executeCommand("tuxletMock.refreshAdmin");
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
    validateInput: (value) => (/^[a-z][a-z0-9-]{2,40}$/u.test(value) ? undefined : "Use 3-41 lowercase letters, numbers, or hyphens.")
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
  const args = ["unprovision", "--context", selected.context.name];
  if (mode.includeVms) args.push("--include-vms");
  const plan = await cli.run<UnprovisionPlan>([...args, "--dry-run"]);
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
  const result = await cli.run<UnprovisionPlan>([...args, "--yes"]);
  await vscode.commands.executeCommand("tuxletMock.refreshAdmin");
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
    "tuxletMock.subscription",
    `${selected.subscriptionName} | Subscription Management`,
    vscode.ViewColumn.Active,
    { enableScripts: true }
  );
  const document = (banner: string) => subscriptionHtml(
    selected, values, panel.webview.cspSource, randomBytes(16).toString("base64"), banner
  );
  await notices.attachPanel(panel, { subscriptionId }, document);
  panel.webview.onDidReceiveMessage(async (message: { action?: string; resourceId?: string } & NoticeMessage) => {
    if (message.noticeAction) {
      await notices.handleMessage(message, { subscriptionId });
      return;
    }
    switch (message.action) {
      case "refresh":
        values = await cli.run<Environment[]>(["list", "--subscription", subscriptionId]);
        panel.webview.html = document(await notices.subscriptionBanner(subscriptionId));
        await vscode.commands.executeCommand("tuxletMock.refreshAdmin");
        return;
      case "select-subscription":
        await vscode.commands.executeCommand("tuxletMock.selectAdminSubscription");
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
  });
}

async function showEnvironment(
  item: EnvironmentItem | undefined,
  environments: EnvironmentProvider,
  operations: OperationProvider,
  notices: ServiceNotices
): Promise<void> {
  const environment = await requireEnvironment(item);
  const panel = vscode.window.createWebviewPanel(
    "tuxletMock.environment",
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
  panel.webview.onDidReceiveMessage(async (message: { action?: string } & NoticeMessage) => {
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
  });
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
    `- Recipe: ${environment.recipe}`,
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
  const result = await cli.run<{ message: string }>([action, environment.id]);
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
  const result = await cli.run<{ message: string }>(["delete", environment.id, "--yes"]);
  await refresh(environments, operations);
  void vscode.window.showInformationMessage(`Tuxlet Mock stub: ${result.message}`);
}

async function showDoctor(): Promise<void> {
  const result = await cli.run<{ overall: string; checks: Array<{ name: string; status: string; detail: string }> }>([
    "doctor"
  ]);
  const detail = result.checks.map((check) => `${check.name}: ${check.status} - ${check.detail}`).join("\n");
  void vscode.window.showInformationMessage(`Tuxlet Mock doctor: ${result.overall}`, { modal: true, detail });
}

async function resumeOperation(item: OperationItem | undefined, operations: OperationProvider): Promise<void> {
  if (!item) return;
  const result = await cli.run<{ message: string }>(["operations", "resume", item.operation.id]);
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

function subscriptionHtml(context: Context, environments: Environment[], cspSource: string, nonce: string, banner: string): string {
  const columns = ["VM", "State", "Owner", "Resource group", "Size", "Region"];
  return `<!doctype html>
<html lang="en"><head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src ${cspSource} 'unsafe-inline'; script-src 'nonce-${nonce}';">
  <style>
    * { box-sizing: border-box; }
    body { margin: 0; padding: 24px 32px; color: var(--vscode-foreground); background: var(--vscode-editor-background); font-family: var(--vscode-font-family); font-size: var(--vscode-font-size); line-height: 1.4; }
    h1 { margin: 0 0 6px; font-size: 24px; }
    h2 { margin: 24px 0 12px; font-size: 16px; }
    .scope { color: var(--vscode-descriptionForeground); overflow-wrap: anywhere; }
    .toolbar, .row-actions { display: flex; flex-wrap: wrap; gap: 8px; }
    .toolbar { margin: 18px 0; }
    button { min-height: 28px; padding: 4px 10px; color: var(--vscode-button-secondaryForeground); background: var(--vscode-button-secondaryBackground); border: 1px solid var(--vscode-button-border, transparent); border-radius: 2px; font: inherit; cursor: pointer; }
    button:hover { background: var(--vscode-button-secondaryHoverBackground); }
    button:focus-visible { outline: 1px solid var(--vscode-focusBorder); outline-offset: 2px; }
    button.danger { color: var(--vscode-errorForeground); border-color: var(--vscode-inputValidation-errorBorder); background: transparent; }
    .table-container { overflow-x: auto; }
    table { width: 100%; border-collapse: collapse; text-align: left; }
    th, td { padding: 10px 12px; border-bottom: 1px solid var(--vscode-panel-border); vertical-align: top; }
    th { color: var(--vscode-descriptionForeground); font-weight: 600; white-space: nowrap; }
    th button { padding: 0; color: inherit; background: transparent; border: 0; font-weight: inherit; }
    th button:hover { background: transparent; color: var(--vscode-foreground); }
    .sort-indicator { display: inline-block; min-width: 14px; }
    .search { display: flex; flex-wrap: wrap; align-items: center; gap: 10px; margin: 18px 0; }
    .search input { flex: 1; min-width: 180px; max-width: 480px; padding: 6px 8px; color: var(--vscode-input-foreground); background: var(--vscode-input-background); border: 1px solid var(--vscode-input-border, transparent); font: inherit; }
    .search input:focus { outline: 1px solid var(--vscode-focusBorder); }
    tbody tr:hover { background: var(--vscode-list-hoverBackground); }
    .row-actions { min-width: 270px; }
    .state { white-space: nowrap; }
    ${noticeStyles}
  </style>
</head><body data-subscription-id="${escapeHtml(context.subscriptionId)}">
  <h1>Subscription Management</h1>
  <div class="scope">${escapeHtml(context.subscriptionName)} - ${escapeHtml(context.subscriptionId)}</div>
  <div class="toolbar" role="toolbar" aria-label="Subscription actions">
    <button data-action="select-subscription">Switch subscription</button>
    <button data-action="refresh">Refresh VMs</button>
    <button data-action="portal">Open Subscription in Azure Portal</button>
    <button class="danger" data-action="unprovision">Unprovision Infrastructure</button>
  </div>
  <div class="search">
    <label for="vm-search">Search VMs</label>
    <input id="vm-search" type="search" placeholder="Name, owner, resource group, state, size, or region">
  </div>
  <h2 id="subscription-vms-heading">Virtual machines (<span id="vm-count" aria-live="polite">${environments.length} of ${environments.length}</span>)</h2>
  <div class="table-container">
    <table aria-labelledby="subscription-vms-heading">
      <thead><tr>${columns.map((label, index) => `<th scope="col" aria-sort="${index === 0 ? "ascending" : "none"}"><button type="button" data-sort-column="${index}" data-sort-label="${escapeHtml(label)}">${escapeHtml(label)} <span class="sort-indicator" aria-hidden="true">${index === 0 ? "&#8593;" : ""}</span></button></th>`).join("")}<th scope="col">Actions</th></tr></thead>
      <tbody id="vm-rows">${environments.map((environment) => `<tr data-vm-id="${escapeHtml(environment.id)}" data-search="${escapeHtml([environment.name, environment.powerState, environment.owner, environment.resourceGroup, environment.vmSize, environment.region].join(" ").toLowerCase())}">
        <td>${escapeHtml(environment.name)}</td>
        <td class="state">${escapeHtml(environment.powerState)}</td>
        <td>${escapeHtml(environment.owner)}</td>
        <td>${escapeHtml(environment.resourceGroup)}</td>
        <td>${escapeHtml(environment.vmSize)}</td>
        <td>${escapeHtml(environment.region)}</td>
        <td><div class="row-actions" role="group" aria-label="${escapeHtml(environment.name)} actions">
          ${["details", "start", "stop", "restart", "delete"].map((action) =>
            `<button${action === "delete" ? ' class="danger"' : ""} data-action="${action}" data-vm-id="${escapeHtml(environment.id)}">${action[0].toUpperCase()}${action.slice(1)}</button>`
          ).join("")}
        </div></td>
      </tr>`).join("")}<tr id="empty-vms"${environments.length ? " hidden" : ""}><td colspan="7">${environments.length ? "No VMs match your search." : "No VMs in this subscription."}</td></tr></tbody>
    </table>
  </div>
  <div id="service-notices">${banner}</div>
  <script nonce="${nonce}">
    const vscode = acquireVsCodeApi();
    ${noticeScript}
    document.querySelectorAll("[data-action]").forEach((button) => {
      button.addEventListener("click", () => vscode.postMessage({
        action: button.dataset.action, resourceId: button.dataset.vmId
      }));
    });
    const subscriptionId = document.body.dataset.subscriptionId;
    const saved = vscode.getState();
    const state = saved?.subscriptionId === subscriptionId ? saved : {};
    const search = document.getElementById("vm-search");
    const count = document.getElementById("vm-count");
    const empty = document.getElementById("empty-vms");
    const body = document.getElementById("vm-rows");
    const rows = Array.from(document.querySelectorAll("tbody tr[data-vm-id]"));
    const headers = Array.from(document.querySelectorAll("button[data-sort-column]"));
    const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });
    let sortColumn = Number.isInteger(state.sortColumn) && state.sortColumn >= 0 && state.sortColumn < headers.length ? state.sortColumn : 0;
    let sortDirection = state.sortDirection === "descending" ? "descending" : "ascending";
    search.value = typeof state.query === "string" ? state.query : "";
    function updateTable() {
      const terms = search.value.trim().toLowerCase().split(/\\s+/).filter(Boolean);
      rows.sort((left, right) =>
        collator.compare(left.cells[sortColumn].textContent.trim(), right.cells[sortColumn].textContent.trim()) * (sortDirection === "ascending" ? 1 : -1) ||
        left.dataset.vmId.localeCompare(right.dataset.vmId)
      );
      let visible = 0;
      for (const row of rows) {
        row.hidden = !terms.every((term) => row.dataset.search.includes(term));
        if (!row.hidden) visible += 1;
        body.append(row);
      }
      body.append(empty);
      empty.hidden = visible !== 0;
      count.textContent = visible + " of " + rows.length;
      for (const header of headers) {
        const selected = Number(header.dataset.sortColumn) === sortColumn;
        header.closest("th").setAttribute("aria-sort", selected ? sortDirection : "none");
        header.querySelector(".sort-indicator").textContent = selected ? (sortDirection === "ascending" ? "\\u2191" : "\\u2193") : "";
        header.setAttribute("aria-label", "Sort by " + header.dataset.sortLabel + (selected ? ", currently " + sortDirection : ""));
      }
      vscode.setState({ subscriptionId, query: search.value, sortColumn, sortDirection });
    }
    search.addEventListener("input", updateTable);
    for (const header of headers) {
      header.addEventListener("click", () => {
        const column = Number(header.dataset.sortColumn);
        sortDirection = column === sortColumn && sortDirection === "ascending" ? "descending" : "ascending";
        sortColumn = column;
        updateTable();
      });
    }
    updateTable();
  </script>
</body></html>`;
}

function environmentHtml(environment: Environment, cspSource: string, nonce: string, banner: string): string {
  const rows: Array<[string, string]> = [
    ["Power state", environment.powerState],
    ["Recipe", environment.recipe],
    ["VM size", environment.vmSize],
    ["Context", environment.context],
    ["Region", environment.region],
    ["Resource group", environment.resourceGroup],
    ["Owner", environment.owner],
    ["Created", environment.createdAt],
    ["Expires", environment.expiresAt],
    ["Resource ID", environment.id]
  ];
  return `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src ${cspSource} 'unsafe-inline'; script-src 'nonce-${nonce}';">
  <style>
    * { box-sizing: border-box; }
    body { margin: 0; padding: 0 32px 32px; color: var(--vscode-foreground); background: var(--vscode-editor-background); font-family: var(--vscode-font-family); font-size: var(--vscode-font-size); line-height: 1.4; }
    main { width: 100%; max-width: 960px; margin: 0 auto; }
    h1 { margin: 0; font-size: 26px; font-weight: 600; line-height: 1.2; }
    h2 { margin: 0 0 10px; font-size: 13px; font-weight: 600; }
    p { margin: 0; }
    ${noticeStyles}
    .title { display: flex; align-items: center; min-width: 0; gap: 10px; }
    .header { display: flex; align-items: center; justify-content: space-between; gap: 24px; min-height: 82px; border-bottom: 1px solid var(--vscode-panel-border); }
    .actions { display: flex; flex-wrap: wrap; gap: 8px; }
    button { min-height: 28px; border: 1px solid var(--vscode-button-border, transparent); border-radius: 2px; padding: 4px 12px; color: var(--vscode-button-foreground); background: var(--vscode-button-background); font: inherit; cursor: pointer; }
    button:hover { background: var(--vscode-button-hoverBackground); }
    button:focus-visible { outline: 1px solid var(--vscode-focusBorder); outline-offset: 2px; }
    button.secondary { color: var(--vscode-button-secondaryForeground); background: var(--vscode-button-secondaryBackground); }
    button.secondary:hover { background: var(--vscode-button-secondaryHoverBackground); }
    button.danger { color: var(--vscode-errorForeground); background: transparent; border-color: var(--vscode-inputValidation-errorBorder, var(--vscode-errorForeground)); }
    button.danger:hover { background: var(--vscode-toolbar-hoverBackground); }
    .state { display: inline-block; width: 10px; min-width: 10px; height: 10px; flex: 0 0 10px; border-radius: 50%; background: ${environment.powerState === "running" ? "var(--vscode-testing-iconPassed, #73c991)" : "var(--vscode-disabledForeground, #8c8c8c)"}; }
    .section { padding: 22px 0; border-bottom: 1px solid var(--vscode-panel-border); }
    .action-list { display: grid; border: 1px solid var(--vscode-panel-border); border-radius: 2px; overflow: hidden; }
    button.action-item { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 16px; width: 100%; min-height: 52px; padding: 9px 12px; text-align: left; color: var(--vscode-foreground); background: var(--vscode-editor-background); border: 0; border-bottom: 1px solid var(--vscode-panel-border); border-radius: 0; }
    button.action-item:last-child { border-bottom: 0; }
    button.action-item:hover { background: var(--vscode-list-hoverBackground); }
    .action-copy { display: grid; gap: 2px; min-width: 0; }
    .action-title { font-weight: 600; }
    .action-description { color: var(--vscode-descriptionForeground); }
    .action-arrow { align-self: center; color: var(--vscode-descriptionForeground); font-size: 16px; }
    .card { width: 100%; }
    .row { display: grid; grid-template-columns: 160px minmax(0, 1fr); gap: 20px; padding: 10px 0; border-bottom: 1px solid var(--vscode-panel-border); }
    .row:last-child { border-bottom: 0; }
    .label { color: var(--vscode-descriptionForeground); }
    .value { overflow-wrap: anywhere; }
    .danger-zone { display: flex; align-items: center; justify-content: space-between; gap: 24px; padding: 22px 0; }
    .danger-copy { display: grid; gap: 4px; }
    .danger-zone h2 { margin: 0; color: var(--vscode-errorForeground); }
    .danger-zone p { color: var(--vscode-descriptionForeground); }
    @media (max-width: 720px) {
      body { padding: 0 20px 24px; }
      .header { align-items: flex-start; flex-direction: column; gap: 14px; padding: 20px 0; }
      .row { grid-template-columns: 1fr; gap: 2px; }
      .danger-zone { align-items: flex-start; flex-direction: column; }
    }
  </style>
</head>
<body>
  <main>
    <div class="header">
      <div class="title"><span class="state" aria-hidden="true"></span><h1>${escapeHtml(environment.name)}</h1></div>
      <div class="actions" role="toolbar" aria-label="Virtual machine actions">
        <button type="button" data-action="connect-vscode">Connect with VS Code</button>
        <button type="button" class="secondary" data-action="start">Start</button>
        <button type="button" class="secondary" data-action="stop">Stop</button>
        <button type="button" class="secondary" data-action="restart">Restart</button>
      </div>
    </div>
    <section class="section" aria-labelledby="common-actions-heading">
      <h2 id="common-actions-heading">Common actions</h2>
      <div class="action-list">
        <button type="button" class="action-item" data-action="connect">
          <span class="action-copy"><span class="action-title">Open SSH Terminal</span><span class="action-description">Start a terminal session prepared for this VM.</span></span>
          <span class="action-arrow" aria-hidden="true">&gt;</span>
        </button>
        <button type="button" class="action-item" data-action="fix">
          <span class="action-copy"><span class="action-title">Fix VM</span><span class="action-description">Launch the guided Copilot troubleshooting experience.</span></span>
          <span class="action-arrow" aria-hidden="true">&gt;</span>
        </button>
        <button type="button" class="action-item" data-action="portal">
          <span class="action-copy"><span class="action-title">View in Azure Portal</span><span class="action-description">Open the Azure resource overview for this VM.</span></span>
          <span class="action-arrow" aria-hidden="true">&gt;</span>
        </button>
      </div>
    </section>
    <div id="service-notices">${banner}</div>
    <section class="section" aria-labelledby="details-heading">
      <h2 id="details-heading">VM details</h2>
      <div class="card">
        ${rows.map(([label, value]) => `<div class="row"><div class="label">${escapeHtml(label)}</div><div class="value">${escapeHtml(value)}</div></div>`).join("")}
      </div>
    </section>
    <section class="danger-zone" aria-labelledby="danger-heading">
      <div class="danger-copy">
        <h2 id="danger-heading">Danger zone</h2>
        <p>Delete this VM while retaining its data disks and shared infrastructure.</p>
      </div>
      <button type="button" class="danger" data-action="delete">Delete VM</button>
    </section>
  </main>
  <script nonce="${nonce}">
    const vscode = acquireVsCodeApi();
    ${noticeScript}
    document.querySelectorAll("[data-action]").forEach((button) => {
      button.addEventListener("click", () => vscode.postMessage({ action: button.dataset.action }));
    });
  </script>
</body>
</html>`;
}
