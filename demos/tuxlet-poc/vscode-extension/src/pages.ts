import { escapeHtml, noticeScript, noticeStyles } from "./notices";
import type { Context, Environment } from "./tux";

export function subscriptionHtml(context: Context, environments: Environment[], cspSource: string, nonce: string, banner: string): string {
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
        <td>${escapeHtml(environment.owner ?? "Unknown owner")}</td>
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

export function environmentHtml(environment: Environment, cspSource: string, nonce: string, banner: string): string {
  const rows: Array<[string, string]> = [
    ["Power state", environment.powerState],
    ["Recipe", environment.recipe ?? "Unmanaged"],
    ["VM size", environment.vmSize],
    ["Context", environment.context ?? "Unmanaged"],
    ["Region", environment.region],
    ["Resource group", environment.resourceGroup],
    ["Owner", environment.owner ?? "Unknown"],
    ["Created", environment.createdAt ?? "Not recorded"],
    ["Expires", environment.expiresAt ?? "Not configured"],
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
        <button type="button" class="action-item" data-action="rdp">
          <span class="action-copy"><span class="action-title">Open Remote Desktop</span><span class="action-description">Launch Remote Desktop on Windows, or get its prepared endpoint on other platforms.</span></span>
          <span class="action-arrow" aria-hidden="true">&gt;</span>
        </button>
        <button type="button" class="action-item" data-action="rdp-yubikey">
          <span class="action-copy"><span class="action-title">Open Remote Desktop with YubiKey</span><span class="action-description">Forward a shared YubiKey, then open the Windows RDP client.</span></span>
          <span class="action-arrow" aria-hidden="true">&gt;</span>
        </button>
        <button type="button" class="action-item" data-action="yubikey">
          <span class="action-copy"><span class="action-title">Forward YubiKey</span><span class="action-description">Select a shared Windows YubiKey and install guest prerequisites automatically.</span></span>
          <span class="action-arrow" aria-hidden="true">&gt;</span>
        </button>
        <button type="button" class="action-item" data-action="stop-yubikey">
          <span class="action-copy"><span class="action-title">Stop YubiKey Forwarding</span><span class="action-description">Close a YubiKey session for this VM without closing SSH or Remote Desktop sessions.</span></span>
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
        ${rows.map(([label, value]) => `<div class="row"><div class="label">${escapeHtml(label ?? "")}</div><div class="value">${escapeHtml(value ?? "Not recorded")}</div></div>`).join("")}
      </div>
    </section>
    <section class="danger-zone" aria-labelledby="danger-heading">
      <div class="danger-copy">
        <h2 id="danger-heading">Danger zone</h2>
        <p>Delete this VM using its Azure disk/NIC delete policies; shared infrastructure is retained.</p>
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
