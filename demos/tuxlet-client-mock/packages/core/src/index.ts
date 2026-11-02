export type PowerState = "running" | "deallocated";
export type OperationStatus = "running" | "succeeded" | "interrupted";

export interface Context {
  name: string;
  subscriptionId: string;
  subscriptionName: string;
  resourceGroup: string;
  region: string;
  provisioned: boolean;
  active?: boolean;
}

export interface Recipe {
  id: string;
  displayName: string;
  description: string;
  operatingSystem: string;
  defaultSize: string;
  sizes: string[];
  regions: string[];
}

export interface Environment {
  id: string;
  name: string;
  context: string;
  resourceGroup: string;
  region: string;
  recipe: string;
  vmSize: string;
  powerState: PowerState;
  createdAt: string;
  expiresAt: string;
  owner: string;
}

export interface Operation {
  id: string;
  command: string;
  target?: string;
  status: OperationStatus;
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

export interface Connection {
  id: string;
  environment: string;
  localPort: number;
  editor?: string;
  status: "ready" | "closed";
  createdAt: string;
}

export interface CreateInput {
  name?: string;
  recipe: string;
  context?: string;
  region?: string;
  vmSize?: string;
  dryRun?: boolean;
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
  schemaVersion: number;
  mock: boolean;
  publishedAt: string | null;
  state: "fresh" | "stale" | "unavailable";
  lastCheckedAt: string | null;
  notices: ServiceNotice[];
}

export const NOTICE_SCENARIOS = [
  "outage", "announcement", "announcement-updated", "resolved", "stale", "unavailable", "clear"
] as const;

const CONTEXTS: Context[] = [
  {
    name: "team-dev",
    subscriptionId: "00000000-0000-0000-0000-000000000101",
    subscriptionName: "Contoso Team Development",
    resourceGroup: "tuxlet-dieter",
    region: "westus3",
    provisioned: true,
    active: true
  },
  {
    name: "personal-lab",
    subscriptionId: "00000000-0000-0000-0000-000000000202",
    subscriptionName: "Personal Engineering Lab",
    resourceGroup: "tuxlet-lab",
    region: "eastus",
    provisioned: false,
    active: false
  }
];

const RECIPES: Recipe[] = [
  {
    id: "ubuntu-dev",
    displayName: "Ubuntu 24.04 Developer",
    description: "General Linux development with common build tools.",
    operatingSystem: "Linux",
    defaultSize: "Standard_D16s_v5",
    sizes: ["Standard_D8s_v5", "Standard_D16s_v5", "Standard_D32s_v5"],
    regions: ["westus3", "eastus", "northeurope"]
  },
  {
    id: "azure-linux-kernel",
    displayName: "Azure Linux Kernel Lab",
    description: "Kernel and systems development environment.",
    operatingSystem: "Linux",
    defaultSize: "Standard_D32s_v5",
    sizes: ["Standard_D16s_v5", "Standard_D32s_v5"],
    regions: ["westus3", "eastus"]
  },
  {
    id: "windows-dev",
    displayName: "Windows 11 Developer",
    description: "Windows desktop development environment.",
    operatingSystem: "Windows",
    defaultSize: "Standard_D16s_v5",
    sizes: ["Standard_D16s_v5", "Standard_D32s_v5"],
    regions: ["westus3"]
  }
];

const ENVIRONMENTS: Environment[] = [
  {
    id: "/subscriptions/00000000-0000-0000-0000-000000000101/resourceGroups/tuxlet-dieter/providers/Microsoft.Compute/virtualMachines/tux-linux-main",
    name: "tux-linux-main",
    context: "team-dev",
    resourceGroup: "tuxlet-dieter",
    region: "westus3",
    recipe: "ubuntu-dev",
    vmSize: "Standard_D16s_v5",
    powerState: "running",
    createdAt: "2026-09-18T16:42:00.000Z",
    expiresAt: "2026-10-18T16:42:00.000Z",
    owner: "you@contoso.example"
  },
  {
    id: "/subscriptions/00000000-0000-0000-0000-000000000101/resourceGroups/tuxlet-dieter/providers/Microsoft.Compute/virtualMachines/tux-kernel-lab",
    name: "tux-kernel-lab",
    context: "team-dev",
    resourceGroup: "tuxlet-dieter",
    region: "westus3",
    recipe: "azure-linux-kernel",
    vmSize: "Standard_D32s_v5",
    powerState: "deallocated",
    createdAt: "2026-09-12T19:05:00.000Z",
    expiresAt: "2026-10-12T19:05:00.000Z",
    owner: "you@contoso.example"
  },
  {
    id: "/subscriptions/00000000-0000-0000-0000-000000000101/resourceGroups/tuxlet-teammate/providers/Microsoft.Compute/virtualMachines/tux-teammate",
    name: "tux-teammate",
    context: "team-dev",
    resourceGroup: "tuxlet-teammate",
    region: "westus3",
    recipe: "ubuntu-dev",
    vmSize: "Standard_D8s_v5",
    powerState: "running",
    createdAt: "2026-09-20T12:00:00.000Z",
    expiresAt: "2026-10-20T12:00:00.000Z",
    owner: "teammate@contoso.example"
  },
  {
    id: "/subscriptions/00000000-0000-0000-0000-000000000101/resourceGroups/build-infra/providers/Microsoft.Compute/virtualMachines/build-runner",
    name: "build-runner",
    context: "unmanaged",
    resourceGroup: "build-infra",
    region: "westus3",
    recipe: "Not Tuxlet-managed",
    vmSize: "Standard_D8s_v5",
    powerState: "running",
    createdAt: "2026-09-01T12:00:00.000Z",
    expiresAt: "Not managed by Tuxlet",
    owner: "build-team@contoso.example"
  }
];

const OPERATIONS: Operation[] = [
  {
    id: "op-create-4512",
    command: "create",
    target: "tux-ai-lab",
    status: "running",
    startedAt: "2026-09-23T21:42:00.000Z",
    detail: "Static example of an Azure deployment in progress.",
    progress: 48,
    currentStep: "Deploying Azure Bastion",
    deploymentName: "tuxlet-create-tux-ai-lab-20260923",
    deploymentId:
      "/subscriptions/00000000-0000-0000-0000-000000000101/resourceGroups/tuxlet-dieter/providers/Microsoft.Resources/deployments/tuxlet-create-tux-ai-lab-20260923",
    steps: [
      {
        label: "Resource group",
        resourceType: "Microsoft.Resources/resourceGroups",
        status: "succeeded",
        detail: "Ready"
      },
      {
        label: "Virtual network",
        resourceType: "Microsoft.Network/virtualNetworks",
        status: "succeeded",
        detail: "Provisioned"
      },
      {
        label: "Bastion public IP",
        resourceType: "Microsoft.Network/publicIPAddresses",
        status: "succeeded",
        detail: "Provisioned"
      },
      {
        label: "Azure Bastion",
        resourceType: "Microsoft.Network/bastionHosts",
        status: "running",
        detail: "Provisioning"
      },
      {
        label: "Network interface",
        resourceType: "Microsoft.Network/networkInterfaces",
        status: "pending",
        detail: "Waiting for network deployment"
      },
      {
        label: "OS disk",
        resourceType: "Microsoft.Compute/disks",
        status: "pending",
        detail: "Waiting for VM deployment"
      },
      {
        label: "Developer VM",
        resourceType: "Microsoft.Compute/virtualMachines",
        status: "pending",
        detail: "Waiting for network deployment"
      },
      {
        label: "User access",
        resourceType: "Microsoft.Authorization/roleAssignments",
        status: "pending",
        detail: "Waiting for VM deployment"
      }
    ]
  },
  {
    id: "op-create-1042",
    command: "create",
    target: "tux-linux-main",
    status: "succeeded",
    startedAt: "2026-09-18T16:40:00.000Z",
    detail: "Static example of a completed create operation.",
    progress: 100,
    currentStep: "Deployment completed",
    deploymentName: "tuxlet-create-tux-linux-main-20260918",
    deploymentId:
      "/subscriptions/00000000-0000-0000-0000-000000000101/resourceGroups/tuxlet-dieter/providers/Microsoft.Resources/deployments/tuxlet-create-tux-linux-main-20260918",
    steps: [
      {
        label: "Resource group",
        resourceType: "Microsoft.Resources/resourceGroups",
        status: "succeeded",
        detail: "Ready"
      },
      {
        label: "Virtual network",
        resourceType: "Microsoft.Network/virtualNetworks",
        status: "succeeded",
        detail: "Provisioned"
      },
      {
        label: "Bastion public IP",
        resourceType: "Microsoft.Network/publicIPAddresses",
        status: "succeeded",
        detail: "Provisioned"
      },
      {
        label: "Azure Bastion",
        resourceType: "Microsoft.Network/bastionHosts",
        status: "succeeded",
        detail: "Provisioned"
      },
      {
        label: "Network interface",
        resourceType: "Microsoft.Network/networkInterfaces",
        status: "succeeded",
        detail: "Provisioned"
      },
      {
        label: "OS disk",
        resourceType: "Microsoft.Compute/disks",
        status: "succeeded",
        detail: "Provisioned"
      },
      {
        label: "Developer VM",
        resourceType: "Microsoft.Compute/virtualMachines",
        status: "succeeded",
        detail: "Running"
      },
      {
        label: "User access",
        resourceType: "Microsoft.Authorization/roleAssignments",
        status: "succeeded",
        detail: "Configured"
      }
    ]
  },
  {
    id: "op-connect-2190",
    command: "connect",
    target: "tux-linux-main",
    status: "succeeded",
    startedAt: "2026-09-22T18:03:00.000Z",
    detail: "Static example of a prepared connection."
  },
  {
    id: "op-create-2381",
    command: "create",
    target: "tux-perf-lab",
    status: "interrupted",
    startedAt: "2026-09-22T19:14:00.000Z",
    detail: "Static interrupted-operation example for recovery UI.",
    progress: 72,
    currentStep: "VM deployment failed",
    deploymentName: "tuxlet-create-tux-perf-lab-20260922",
    deploymentId:
      "/subscriptions/00000000-0000-0000-0000-000000000101/resourceGroups/tuxlet-dieter/providers/Microsoft.Resources/deployments/tuxlet-create-tux-perf-lab-20260922",
    steps: [
      {
        label: "Resource group",
        resourceType: "Microsoft.Resources/resourceGroups",
        status: "succeeded",
        detail: "Ready"
      },
      {
        label: "Virtual network",
        resourceType: "Microsoft.Network/virtualNetworks",
        status: "succeeded",
        detail: "Provisioned"
      },
      {
        label: "Bastion public IP",
        resourceType: "Microsoft.Network/publicIPAddresses",
        status: "succeeded",
        detail: "Provisioned"
      },
      {
        label: "Azure Bastion",
        resourceType: "Microsoft.Network/bastionHosts",
        status: "succeeded",
        detail: "Provisioned"
      },
      {
        label: "Network interface",
        resourceType: "Microsoft.Network/networkInterfaces",
        status: "succeeded",
        detail: "Provisioned"
      },
      {
        label: "OS disk",
        resourceType: "Microsoft.Compute/disks",
        status: "succeeded",
        detail: "Provisioned"
      },
      {
        label: "Developer VM",
        resourceType: "Microsoft.Compute/virtualMachines",
        status: "failed",
        detail: "VM size unavailable in westus3"
      },
      {
        label: "User access",
        resourceType: "Microsoft.Authorization/roleAssignments",
        status: "pending",
        detail: "Not started"
      }
    ]
  }
];

const CONNECTIONS: Connection[] = [
  {
    id: "conn-52190",
    environment: "tux-linux-main",
    localPort: 52190,
    editor: "vscode",
    status: "ready",
    createdAt: "2026-09-22T18:03:00.000Z"
  }
];

export class MockTuxletCore {
  version(): object {
    return { cli: "0.1.0-ui-stub", core: "0.1.0-ui-stub", protocol: "1", mode: "static-ui-stub" };
  }

  doctor(): object {
    return {
      overall: "ui-stub",
      checks: [
        { name: "Azure authentication", status: "not implemented", detail: "UI placeholder only." },
        { name: "Azure CLI", status: "not implemented", detail: "UI placeholder only." },
        { name: "Bastion extension", status: "not implemented", detail: "UI placeholder only." },
        { name: "Catalog", status: "static fixture", detail: `${RECIPES.length} design-time recipes.` },
        { name: "Context", status: "static fixture", detail: "team-dev" }
      ]
    };
  }

  authStatus(): object {
    return { authenticated: false, account: null, tenant: null, status: "not implemented", mock: true };
  }

  authLogin(): object {
    return stub("auth login", "Authentication is not implemented.");
  }

  listContexts(): Context[] {
    return clone(CONTEXTS);
  }

  listNotices(contextName?: string, subscriptionId?: string, scenario = "outage", now = new Date()): NoticeFeed {
    if (contextName !== undefined && subscriptionId !== undefined) {
      throw new Error("Use either --context or --subscription, not both.");
    }
    const context = subscriptionId === undefined
      ? this.requireContext(contextName)
      : CONTEXTS.find((value) => value.subscriptionId.toLowerCase() === subscriptionId.toLowerCase());
    if (!context) throw new Error(`Subscription "${subscriptionId}" was not found in the static fixtures.`);
    if (!NOTICE_SCENARIOS.some((value) => value === scenario)) {
      throw new Error(`Unknown notice scenario "${scenario}". Choose ${NOTICE_SCENARIOS.join(", ")}.`);
    }
    const timestamp = (minutes: number) => new Date(now.getTime() + minutes * 60_000).toISOString();
    const base = {
      revision: 1,
      startsAt: timestamp(-60),
      updatedAt: timestamp(scenario === "stale" ? -25 : -5),
      expiresAt: timestamp(120),
      detailsUrl: "https://status.example.invalid/tuxlet"
    };
    const outage: ServiceNotice = {
      ...base,
      id: "mock-operator-outage",
      kind: "outage",
      severity: "error",
      status: "active",
      title: "Service incident: automated VM operations delayed",
      message: "The in-sub operator is experiencing delays. Direct VM lifecycle and existing SSH sessions remain available.",
      affectedOperations: ["scheduled maintenance", "automatic cleanup"],
      scope: {}
    };
    const maintenance: ServiceNotice = {
      ...base,
      id: "mock-bastion-maintenance",
      kind: "maintenance",
      severity: "warning",
      status: "active",
      title: "Bastion maintenance in team-dev",
      message: "New connections may be delayed during this maintenance window. Existing sessions are not affected.",
      affectedOperations: ["connect"],
      scope: { subscriptionId: CONTEXTS[0].subscriptionId, context: "team-dev", region: "westus3" }
    };
    const announcement: ServiceNotice = {
      ...base,
      id: "mock-admin-announcement",
      kind: "announcement",
      severity: "info",
      status: "active",
      title: "Subscription administration preview is available",
      message: "Explore the Admin: Subscription VMs pane and infrastructure teardown previews. All actions remain static mocks.",
      affectedOperations: [],
      scope: {},
      detailsUrl: "https://docs.example.invalid/tuxlet/admin"
    };
    let notices: ServiceNotice[];
    switch (scenario) {
      case "unavailable":
      case "clear":
        notices = [];
        break;
      case "announcement":
        notices = [announcement];
        break;
      case "announcement-updated":
        notices = [{ ...announcement, revision: 2, title: "Updated: subscription administration preview" }];
        break;
      case "resolved":
        notices = [{
          ...outage,
          revision: 2,
          status: "resolved",
          severity: "info",
          title: "Service recovered: automated operations are available",
          message: "The incident is resolved. This recovery notice can be dismissed."
        }];
        break;
      default:
        notices = [outage, maintenance, announcement];
    }
    const severity = { error: 0, warning: 1, info: 2 };
    return {
      schemaVersion: 1,
      mock: true,
      publishedAt: scenario === "unavailable" ? null : timestamp(scenario === "stale" ? -25 : -5),
      state: scenario === "unavailable" ? "unavailable" : scenario === "stale" ? "stale" : "fresh",
      lastCheckedAt: scenario === "unavailable" ? null : timestamp(scenario === "stale" ? -20 : 0),
      notices: notices.filter((notice) =>
        Date.parse(notice.startsAt) <= now.getTime() && Date.parse(notice.expiresAt) > now.getTime() &&
        (!notice.scope.subscriptionId || notice.scope.subscriptionId === context.subscriptionId) &&
        (subscriptionId !== undefined || (
          (!notice.scope.context || notice.scope.context === context.name) &&
          (!notice.scope.region || notice.scope.region === context.region)
        ))
      ).sort((left, right) =>
        severity[left.severity] - severity[right.severity] || Date.parse(right.updatedAt) - Date.parse(left.updatedAt)
      )
    };
  }

  noticesForEnvironment(selector: string, scenario = "outage"): NoticeFeed {
    const environment = this.showEnvironment(selector);
    const feed = this.listNotices(undefined, environment.id.split("/")[2], scenario);
    return {
      ...feed,
      notices: feed.notices.filter((notice) =>
        (!notice.scope.context || notice.scope.context === environment.context) &&
        (!notice.scope.region || notice.scope.region === environment.region)
      )
    };
  }

  useContext(name: string): object {
    const context = this.requireContext(name);
    return { ...context, status: "stub-only", message: "Context selection was not persisted." };
  }

  configure(input: Partial<Context> & { name: string }): object {
    return {
      status: "stub-only",
      command: "configure",
      submittedValues: input,
      message: "Configuration was not persisted."
    };
  }

  provision(contextName?: string, dryRun = false): object {
    const context = this.requireContext(contextName);
    return mutationStub("provision", context.name, dryRun, [
      "Shared resource group and networking",
      "Standard Bastion",
      "In-sub operator and role assignments"
    ]);
  }

  unprovision(contextName: string, includeVms = false, confirmed = false, dryRun = false) {
    if (!contextName) throw new Error("Unprovision requires an explicit context.");
    const context = this.requireContext(contextName);
    const environments = ENVIRONMENTS.filter((environment) => environment.context === context.name);
    const blockingVms = includeVms ? [] : environments.map((environment) => environment.id);
    const removed = [
      ...(includeVms ? environments.map((environment) => `${environment.id}: VM, NIC, OS disk, data disks`) : []),
      ...(context.provisioned ? [
        "Context-owned shared networking",
        "Standard Bastion and its public IP",
        "In-sub operator and Tuxlet-managed role assignments"
      ] : [])
    ];
    if (!dryRun && blockingVms.length) {
      throw new Error(`Context "${context.name}" has dependent VMs. Remove them first or use --include-vms; preview with --dry-run.`);
    }
    if (!dryRun && !confirmed) throw new Error("Unprovision requires --yes; preview with --dry-run.");
    return {
      ...mutationStub("unprovision", context.name, dryRun, removed),
      context,
      scope: includeVms ? "full" : "infrastructure-only",
      confirmed,
      removed,
      retained: ["Subscription", "Resource groups", "Unrelated resources and role assignments", "Central monitoring"],
      blockingVms,
      canUnprovision: blockingVms.length === 0
    };
  }

  onboardUser(alias: string, contextName?: string, dryRun = false): object {
    const context = this.requireContext(contextName);
    return {
      ...mutationStub("onboard-user", alias, dryRun, [`Per-user resource group in ${context.name}`, "RG-scoped access"]),
      alias,
      context: context.name
    };
  }

  listEnvironments(contextName?: string, subscriptionId?: string): Environment[] {
    if (subscriptionId !== undefined) {
      if (contextName !== undefined) throw new Error("Use either --context or --subscription, not both.");
      if (!CONTEXTS.some((context) => context.subscriptionId.toLowerCase() === subscriptionId.toLowerCase())) {
        throw new Error(`Subscription "${subscriptionId}" was not found in the static fixtures.`);
      }
      return clone(ENVIRONMENTS.filter((environment) =>
        environment.id.toLowerCase().startsWith(`/subscriptions/${subscriptionId.toLowerCase()}/`)
      ));
    }
    const context = this.requireContext(contextName);
    return clone(ENVIRONMENTS.filter((environment) =>
      environment.context === context.name && environment.resourceGroup === context.resourceGroup
    ));
  }

  showEnvironment(selector: string): Environment {
    const matches = ENVIRONMENTS.filter(
      (candidate) => candidate.name.toLowerCase() === selector.toLowerCase() || candidate.id === selector
    );
    if (matches.length > 1) throw new Error(`Environment "${selector}" is ambiguous. Use a full resource ID.`);
    const [environment] = matches;
    if (!environment) throw new Error(`Environment "${selector}" was not found in the static fixtures.`);
    return clone(environment);
  }

  listRecipes(): Recipe[] {
    return clone(RECIPES);
  }

  showRecipe(id: string): Recipe {
    const recipe = RECIPES.find((candidate) => candidate.id === id);
    if (!recipe) throw new Error(`Recipe "${id}" was not found in the static fixtures.`);
    return clone(recipe);
  }

  createOptions(contextName?: string): object {
    const context = this.requireContext(contextName);
    return {
      context,
      recipes: this.listRecipes().filter((recipe) => recipe.regions.includes(context.region)),
      defaults: { region: context.region, expirationDays: 30 },
      policies: [
        "Maximum 2 active environments per user (design placeholder).",
        "Windows recipes are limited to westus3 (design placeholder)."
      ],
      status: "static-fixture"
    };
  }

  createEnvironment(input: CreateInput): object {
    const context = this.requireContext(input.context);
    const recipe = this.showRecipe(input.recipe);
    return {
      ...mutationStub("create", input.name ?? "auto-generated-name", Boolean(input.dryRun), [
        `One ${input.vmSize ?? recipe.defaultSize} VM`,
        "NIC and OS disk",
        "Connection preparation"
      ]),
      resolvedInputs: {
        name: input.name ?? "tux-<generated>",
        recipe: recipe.id,
        context: context.name,
        region: input.region ?? context.region,
        vmSize: input.vmSize ?? recipe.defaultSize
      }
    };
  }

  setPowerState(selector: string, powerState: PowerState, dryRun = false): object {
    const environment = this.showEnvironment(selector);
    return {
      ...mutationStub(powerState === "running" ? "start" : "stop", environment.name, dryRun, ["VM power state"]),
      currentState: environment.powerState,
      requestedState: powerState
    };
  }

  restartEnvironment(selector: string, dryRun = false): object {
    const environment = this.showEnvironment(selector);
    return {
      ...mutationStub("restart", environment.name, dryRun, ["VM power state"]),
      currentState: environment.powerState,
      requestedState: "running"
    };
  }

  deleteEnvironment(selector: string, confirmed: boolean, dryRun = false): object {
    const environment = this.showEnvironment(selector);
    return {
      ...mutationStub("delete", environment.name, dryRun, ["VM", "NIC", "OS disk"]),
      confirmed,
      retained: ["Data disks", "Shared network", "Bastion"]
    };
  }

  connect(selector: string, options: { prepare?: boolean; editor?: string } = {}): object {
    const environment = this.showEnvironment(selector);
    return {
      status: "stub-only",
      command: "connect",
      environment: environment.name,
      prepare: Boolean(options.prepare),
      editor: options.editor ?? "terminal",
      sshHost: `tuxlet-${environment.name}`,
      localPort: 55022,
      nextAction: "No tunnel or editor was opened. This response exists only to design the handoff UI.",
      mock: true
    };
  }

  listConnections(): Connection[] {
    return clone(CONNECTIONS);
  }

  showConnection(id: string): Connection {
    const connection = CONNECTIONS.find((candidate) => candidate.id === id);
    if (!connection) throw new Error(`Connection "${id}" was not found in the static fixtures.`);
    return clone(connection);
  }

  closeConnection(id: string): object {
    return { ...this.showConnection(id), status: "stub-only", message: "Connection state was not changed." };
  }

  listOperations(): Operation[] {
    return clone(OPERATIONS);
  }

  showOperation(id: string): Operation {
    const operation = OPERATIONS.find((candidate) => candidate.id === id);
    if (!operation) throw new Error(`Operation "${id}" was not found in the static fixtures.`);
    return clone(operation);
  }

  resumeOperation(id: string): object {
    return { ...this.showOperation(id), status: "stub-only", message: "Operation state was not changed." };
  }

  reset(): object {
    return stub("mock reset", "There is no persisted state to reset.");
  }

  private requireContext(name?: string): Context {
    const selected = name ?? "team-dev";
    const context = CONTEXTS.find((candidate) => candidate.name === selected);
    if (!context) throw new Error(`Context "${selected}" was not found in the static fixtures.`);
    return clone(context);
  }
}

function mutationStub(command: string, target: string, dryRun: boolean, consequences: string[]): object {
  return {
    status: "stub-only",
    mode: dryRun ? "dry-run" : "interactive-design",
    command,
    target,
    consequences,
    message: "No state or external resource was changed."
  };
}

function stub(command: string, message: string): object {
  return { status: "stub-only", command, message };
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}
