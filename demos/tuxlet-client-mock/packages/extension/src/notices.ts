import { randomBytes } from "crypto";
import * as vscode from "vscode";

interface ServiceNotice {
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

interface NoticeFeed {
  state: "fresh" | "stale" | "unavailable";
  lastCheckedAt: string | null;
  notices: ServiceNotice[];
}

export interface NoticeMessage {
  noticeAction?: string;
  id?: string;
  revision?: number;
}

type NoticeScope = { resourceId: string } | { subscriptionId: string };

export const noticeStyles = `
  .notice-banner { margin: 12px 0; padding: 12px; border: 1px solid var(--vscode-panel-border); border-left: 4px solid var(--vscode-editorInfo-foreground); border-radius: 4px; background: var(--vscode-editorWidget-background); overflow-wrap: anywhere; }
  .notice-banner.error { border-left-color: var(--vscode-editorError-foreground); }
  .notice-banner.warning { border-left-color: var(--vscode-editorWarning-foreground); }
  .notice-heading { display: flex; align-items: baseline; gap: 8px; font-weight: 600; }
  .notice-heading .severity { text-transform: uppercase; font-size: 11px; }
  .notice-banner.error .severity { color: var(--vscode-editorError-foreground); }
  .notice-banner.warning .severity { color: var(--vscode-editorWarning-foreground); }
  .notice-banner.info .severity { color: var(--vscode-editorInfo-foreground); }
  .notice-banner p { margin: 8px 0; }
  .notice-meta { color: var(--vscode-descriptionForeground); font-size: 11px; }
  .notice-actions { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 10px; }
  .notice-actions button { padding: 3px 8px; min-height: 26px; border: 1px solid var(--vscode-button-border, transparent); border-radius: 2px; color: var(--vscode-button-secondaryForeground); background: var(--vscode-button-secondaryBackground); font: inherit; cursor: pointer; }
  .notice-actions button:hover { background: var(--vscode-button-secondaryHoverBackground); }
  .notice-actions button:focus-visible { outline: 1px solid var(--vscode-focusBorder); outline-offset: 2px; }
`;

export const noticeScript = `
  function bindNoticeActions(root) {
    root.querySelectorAll("[data-notice-action]").forEach((button) => {
      button.addEventListener("click", () => vscode.postMessage({
        noticeAction: button.dataset.noticeAction,
        id: button.dataset.noticeId,
        revision: Number(button.dataset.noticeRevision)
      }));
    });
  }
  bindNoticeActions(document);
  window.addEventListener("message", (event) => {
    if (event.data?.type !== "service-notices" || typeof event.data.html !== "string") return;
    const container = document.getElementById("service-notices");
    if (!container) return;
    container.innerHTML = event.data.html;
    bindNoticeActions(container);
  });
`;

export class ServiceNotices implements vscode.WebviewViewProvider, vscode.Disposable {
  private view?: vscode.WebviewView;
  private feed?: NoticeFeed;
  private scenario = "outage";
  private subscriptionId?: string;
  private expanded = false;
  private refreshVersion = 0;
  private readonly dismissed = new Map<string, number>();
  private readonly changed = new vscode.EventEmitter<void>();
  readonly onDidChange = this.changed.event;

  constructor(private readonly runCli: <T>(args: string[]) => Promise<T>) {}

  dispose(): void {
    this.changed.dispose();
  }

  resolveWebviewView(view: vscode.WebviewView): void {
    this.view = view;
    view.webview.options = { enableScripts: true };
    view.webview.onDidReceiveMessage((message: NoticeMessage) => {
      void this.handleMessage(message).catch((error: unknown) => {
        void vscode.window.showErrorMessage(`Service notices: ${error instanceof Error ? error.message : String(error)}`);
      });
    });
    this.render();
  }

  async refresh(): Promise<void> {
    const version = ++this.refreshVersion;
    const developer = await this.load(["--context", "team-dev"]);
    const admin = this.subscriptionId ? await this.load(["--subscription", this.subscriptionId]) : undefined;
    if (version !== this.refreshVersion) return;
    const notices = new Map(developer.notices.map((notice) => [notice.id, notice]));
    for (const notice of admin?.notices ?? []) notices.set(notice.id, notice);
    this.feed = { ...developer, notices: [...notices.values()] };
    await this.update();
  }

  async selectSubscription(subscriptionId: string): Promise<void> {
    this.subscriptionId = subscriptionId;
    await this.refresh();
  }

  async preview(): Promise<void> {
    const choice = await vscode.window.showQuickPick(
      [
        { label: "Outage + maintenance + announcement", scenario: "outage" },
        { label: "Announcement", scenario: "announcement" },
        { label: "Updated announcement", scenario: "announcement-updated" },
        { label: "Resolved outage", scenario: "resolved" },
        { label: "Stale cached status", scenario: "stale" },
        { label: "Status unavailable", scenario: "unavailable" },
        { label: "No notices", scenario: "clear" }
      ],
      { title: "Tuxlet Mock: Preview Service Notices", placeHolder: "Static fixtures only; no service or network calls." }
    );
    if (!choice) return;
    this.scenario = choice.scenario;
    this.expanded = false;
    await this.refresh();
  }

  async resetDismissals(): Promise<void> {
    this.dismissed.clear();
    await this.update();
  }

  async environmentBanner(resourceId: string): Promise<string> {
    return this.banner(await this.load(["--id", resourceId]));
  }

  async subscriptionBanner(subscriptionId: string): Promise<string> {
    return this.banner(await this.load(["--subscription", subscriptionId]));
  }

  async attachPanel(panel: vscode.WebviewPanel, scope: NoticeScope, document: (banner: string) => string): Promise<void> {
    let version = 0;
    let initialized = false;
    const render = async () => {
      const current = ++version;
      const banner = this.banner(await this.loadScope(scope));
      if (current !== version) return;
      if (initialized) {
        await panel.webview.postMessage({ type: "service-notices", html: banner });
      } else {
        panel.webview.html = document(banner);
        initialized = true;
      }
    };
    const changed = this.onDidChange(() => {
      void render().catch((error: unknown) => {
        void vscode.window.showErrorMessage(`Service notices: ${error instanceof Error ? error.message : String(error)}`);
      });
    });
    panel.onDidDispose(() => {
      version += 1;
      changed.dispose();
    });
    await render();
  }

  async handleMessage(message: NoticeMessage, scope?: NoticeScope): Promise<void> {
    switch (message.noticeAction) {
      case "preview":
        await this.preview();
        break;
      case "retry":
        await this.refresh();
        break;
      case "expand":
        this.expanded = !this.expanded;
        await this.update();
        break;
      case "dismiss": {
        const feed = scope ? await this.loadScope(scope) : this.feed;
        const notice = feed?.notices.find((value) => value.id === message.id && value.revision === message.revision);
        if (notice && (notice.kind === "announcement" || notice.status === "resolved")) {
          this.dismissed.set(notice.id, notice.revision);
          await this.update();
        }
        break;
      }
      case "details": {
        const feed = scope ? await this.loadScope(scope) : this.feed;
        const notice = feed?.notices.find((value) => value.id === message.id);
        if (notice) {
          await vscode.window.showInformationMessage(
            `Tuxlet Mock: ${notice.title}`,
            { modal: true, detail: `${notice.message}\n\nPlaceholder link: ${notice.detailsUrl}\nNo browser or network connection is opened.` }
          );
        }
        break;
      }
    }
  }

  private load(scope: string[]): Promise<NoticeFeed> {
    return this.runCli<NoticeFeed>(["notices", "list", ...scope, "--scenario", this.scenario]);
  }

  private loadScope(scope: NoticeScope): Promise<NoticeFeed> {
    return this.load("resourceId" in scope ? ["--id", scope.resourceId] : ["--subscription", scope.subscriptionId]);
  }

  private visible(feed: NoticeFeed): ServiceNotice[] {
    return feed.notices.filter((notice) => this.dismissed.get(notice.id) !== notice.revision);
  }

  private async update(): Promise<void> {
    await vscode.commands.executeCommand(
      "setContext", "tuxletMock.hasNotices",
      Boolean(this.feed && (this.visible(this.feed).length || this.feed.state !== "fresh"))
    );
    this.render();
    this.changed.fire();
  }

  private banner(feed: NoticeFeed): string {
    const notices = this.visible(feed);
    const shown = this.expanded ? notices : notices.slice(0, 1);
    const freshness = feed.state === "fresh" ? "" : `<section class="notice-banner warning" role="status">
      <div class="notice-heading">${feed.state === "stale" ? "Cached - status may have changed" : "Service status unavailable"}</div>
      <p>${feed.state === "stale" ? "This is cached incident information, not a current health check." : "No usable cached feed. Service health is unknown, not necessarily an outage."}</p>
      <div class="notice-meta">Last successful check: ${escapeHtml(feed.lastCheckedAt ?? "none")}</div>
      <div class="notice-actions"><button data-notice-action="retry">Retry</button></div>
    </section>`;
    return `${freshness}${shown.map((notice) => `<section class="notice-banner ${notice.severity}" role="status" aria-live="polite">
      <div class="notice-heading"><span class="severity">${notice.severity === "error" ? "(!) Outage" : notice.severity === "warning" ? "(!) Maintenance" : "(i) Information"}</span></div>
      <strong>${escapeHtml(notice.title)}</strong>
      <p>${escapeHtml(notice.message)}</p>
      <div class="notice-meta">Scope: ${escapeHtml(notice.scope.context ?? notice.scope.subscriptionId ?? "Global")}</div>
      ${notice.affectedOperations.length ? `<p class="notice-meta">Affected: ${escapeHtml(notice.affectedOperations.join(", "))}</p>` : ""}
      <div class="notice-meta">Updated: ${escapeHtml(notice.updatedAt)}</div>
      ${notice.kind === "maintenance" ? `<div class="notice-meta">Window: ${escapeHtml(notice.startsAt)} to ${escapeHtml(notice.expiresAt)}</div>` : ""}
      <div class="notice-actions">
        <button data-notice-action="details" data-notice-id="${escapeHtml(notice.id)}">${notice.kind === "announcement" ? "Learn more" : "View status"}</button>
        ${notice.kind === "announcement" || notice.status === "resolved" ? `<button data-notice-action="dismiss" data-notice-id="${escapeHtml(notice.id)}" data-notice-revision="${notice.revision}">Dismiss</button>` : ""}
      </div>
    </section>`).join("")}${notices.length > 1 ? `<div class="notice-actions"><button data-notice-action="expand">${this.expanded ? "Show less" : `View all notices (${notices.length})`}</button></div>` : ""}`;
  }

  private render(): void {
    if (!this.view || !this.feed) return;
    const nonce = randomBytes(16).toString("base64");
    this.view.webview.html = `<!doctype html>
<html lang="en"><head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; script-src 'nonce-${nonce}';">
  <style>
    body { margin: 0; padding: 0 12px 12px; color: var(--vscode-foreground); background: var(--vscode-sideBar-background); font-family: var(--vscode-font-family); font-size: var(--vscode-font-size); line-height: 1.4; }
    ${noticeStyles}
  </style>
</head><body>
  ${this.banner(this.feed)}
  <div class="notice-actions"><button data-notice-action="preview">Change preview</button></div>
  <script nonce="${nonce}">const vscode = acquireVsCodeApi(); ${noticeScript}</script>
</body></html>`;
  }
}

export function escapeHtml(value: string): string {
  return value.replace(/&/gu, "&amp;").replace(/</gu, "&lt;").replace(/>/gu, "&gt;")
    .replace(/"/gu, "&quot;").replace(/'/gu, "&#39;");
}
