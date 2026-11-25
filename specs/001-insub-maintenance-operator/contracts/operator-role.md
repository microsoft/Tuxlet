# Contract: Operator identity and role

Version 1. This covers FR-018 and FR-019 and constitution II.

The operator runs as a user-assigned managed identity, `tuxlet-maint-operator`. Its permissions
are the same on platform-owned and customer-owned subscriptions.

## Custom role: `Tuxlet Maintenance Operator`

Assignable scope: the hosting subscription. The role is assigned at subscription scope, or at
resource-group scope when the deployment confines VMs to resource groups.

```json
{
  "actions": [
    "Microsoft.Resources/subscriptions/read",
    "Microsoft.Resources/tags/read",
    "Microsoft.Resources/subscriptions/resourceGroups/read",
    "Microsoft.Compute/virtualMachines/read",
    "Microsoft.Compute/virtualMachines/instanceView/read",
    "Microsoft.Compute/virtualMachines/installPatches/action",
    "Microsoft.Compute/virtualMachines/assessPatches/action",
    "Microsoft.Compute/virtualMachines/runCommand/action",
    "Microsoft.Compute/virtualMachines/restart/action",
    "Microsoft.Compute/locations/operations/read"
  ],
  "notActions": [],
  "dataActions": [],
  "notDataActions": []
}
```

Notes:

- The role has no `write`, `delete`, `start`, `deallocate`, `powerOff` or `redeploy` actions. That
  enforces FR-008 at the platform level, not just in code.
- The `runCommand/action` permission can run arbitrary scripts on VMs. This is the most powerful
  permission in the role. The runbook only sends `get-ssh-session-count.sh`, which is
  read-only. This is a recorded residual risk for the threat model refresh.
- Resource Graph queries need only the read actions above.

## Data-plane role: `Tuxlet Maintenance Records Writer`

A custom role assigned to the UAMI **per table** on the operator's own storage account. It
never includes `delete`.

`vmresults` (audit entries, insert-only):

```json
{
  "dataActions": [
    "Microsoft.Storage/storageAccounts/tableServices/tables/entities/read",
    "Microsoft.Storage/storageAccounts/tableServices/tables/entities/add/action"
  ]
}
```

`runs` (run records, lock, health and progress markers):

```json
{
  "dataActions": [
    "Microsoft.Storage/storageAccounts/tableServices/tables/entities/read",
    "Microsoft.Storage/storageAccounts/tableServices/tables/entities/add/action",
    "Microsoft.Storage/storageAccounts/tableServices/tables/entities/update/action"
  ]
}
```

These must be two role definitions, one per table, because a single definition assigned to both
tables would give `vmresults` the `update/action` it must not have. The effective permissions
must match the two blocks above.

Residual risk: the operator can update, but not delete, run-level records in `runs`. Table-scope
enforcement of insert-only behavior is *unverified* until the live run.

## Reader roles (not the operator)

| Actor | Role | Scope | Notes |
|---|---|---|---|
| Subscription administrator | `Storage Table Data Reader` | Operator storage account | Reads runs, results and health. |
| Support | `Storage Table Data Reader` | Operator storage account | Only through an eligible, time-bound assignment (for example a PIM-eligible assignment), with an approver and expiry. Never standing (FR-016). |
| Developer | None | n/a | Developers do not read maintenance records in M1. |

The operator holds no developer, setup, administrator or support permissions, and no stored
secrets.
