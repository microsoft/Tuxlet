# Contract: Administrator settings and provisioning tags

Version 1. All settings are Azure resource tags, read through Resource Graph (research R11).

## Administrator-owned settings

| Scope | Tag | Values | Absent | Invalid |
|---|---|---|---|---|
| Subscription | `tuxlet-maintenance` | `enabled`, `disabled` (case-insensitive) | Enabled (opt-out, FR-009) | Treated as disabled for every VM. Skip reason `disabled:settingInvalid`; the run's `statusReason` reports it. |
| Subscription | `tuxlet-maintenance-window` | `<Day> <HH:mm> <N>h UTC`, where Day is `Sun`–`Sat`, `HH:mm` is 24-hour UTC and N is 1–8. Example: `Sat 02:00 4h UTC` | The plan's `defaultWindow` is used. | The plan's `defaultWindow` is used. Reported as `windowSettingStatus=invalid` (FR-001). |
| VM | `tuxlet-maintenance` | `enabled`, `disabled` | Enabled | Treated as disabled. Skip reason `disabled:settingInvalid`. |

Rules:

- If either scope is `disabled`, the VM is skipped with reason `disabled`. Disabled takes
  precedence over everything else.
- The window setting is a weekly recurrence. It is invalid if the plan's `maxIntervalDays` is less
  than 7, because a weekly window cannot meet the plan's maximum interval.
- Changing a tag takes effect on the next hourly tick.

## Provisioning-owned tags (read-only for this feature)

Provisioning (M1 §6.2) defines these tags. This feature assumes the names below. If the
provisioning spec chooses different names, they are configured through the Automation variables
`TagOwner`, `TagDeployment` and `TagSetupState`.

| Tag | Meaning | Rule used here |
|---|---|---|
| `tuxlet-owner` | The responsible developer, as an Entra object ID | Must be non-empty, or the VM is `unowned`. |
| `tuxlet-deployment` | The originating deployment ID | Must equal this service's `DeploymentId`, or the VM is `unowned`. |
| `tuxlet-setup-state` | The setup or customization status | Must equal `ready`, or the VM is `ineligible:setupIncomplete`. |

## Pin configuration (Automation variables, administrator only)

| Variable | Example | Notes |
|---|---|---|
| `PlanRepo` | `contoso/tuxlet-plans` | Public GitHub `owner/repo`. |
| `PlanTag` | `maintenance-stable` | A protected release tag. |
| `PlanPath` | `plans/linux-patching.json` | |
| `DigestIndexPath` | `plans/digests.json` | |
| `DeploymentId` | `tuxlet-m1-test` | Matched against `tuxlet-deployment`. |
| `OperatorClientId` | GUID | The UAMI client ID used by `Connect-AzAccount -Identity`. |
| `StorageTableEndpoint` | `https://<acct>.table.core.windows.net` | |
