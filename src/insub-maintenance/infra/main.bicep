// In-sub maintenance operator infrastructure (research R16). Experiment only: built and linted
// locally, never deployed from this branch.
//
// Subscription scope because the operator's custom roles are defined and assigned at the
// subscription. Everything else lives in one tagged resource group (modules/operator.bicep).
targetScope = 'subscription'

@description('Entra object ID of the administrator principal responsible for this deployment. Written to the tuxlet-owner tag (constitution VII).')
@minLength(1)
param ownerId string

@description('Originating deployment ID. Written to the tuxlet-deployment tag and the DeploymentId Automation variable; maintained VMs must carry the same tuxlet-deployment tag.')
@minLength(1)
@maxLength(34)
param deploymentId string

@description('Azure region for the resource group and its resources.')
param location string = deployment().location

@description('Name of the resource group created for the operator.')
param resourceGroupName string = 'rg-tuxlet-maint-${deploymentId}'

@description('Object IDs of subscription administrators who get standing Storage Table Data Reader on the operator storage account. Support access is time-bound and granted out of band (FR-016).')
param adminPrincipalIds string[] = []

@description('Immutable, Automation-reachable HTTPS URI of the ZIP produced by New-MaintenancePackage.ps1.')
param moduleContentUri string

@description('Immutable HTTPS URI of runbooks/Start-TuxletMaintenance.ps1 (commit SHA or versioned release, never a branch URL).')
param runbookContentUri string

@description('Public GitHub owner/repo that publishes maintenance plans (Automation variable PlanRepo).')
param planRepo string

@description('Protected release tag pinned for plans (Automation variable PlanTag).')
param planTag string

@description('Plan path in the repository (Automation variable PlanPath).')
param planPath string = 'plans/linux-patching.json'

@description('Digest index path in the repository (Automation variable DigestIndexPath).')
param digestIndexPath string = 'plans/digests.json'

@description('Optional override for the provisioning owner tag name (Automation variable TagOwner). Empty means the module default.')
param tagOwnerName string = ''

@description('Optional override for the provisioning deployment tag name (Automation variable TagDeployment). Empty means the module default.')
param tagDeploymentName string = ''

@description('Optional override for the provisioning setup-state tag name (Automation variable TagSetupState). Empty means the module default.')
param tagSetupStateName string = ''

@description('Base Az bundle for PowerShell 7.4. The runtime explicitly imports the tested Accounts, Compute, ResourceGraph and Resources versions over this base.')
param azPackageVersion string = '12.3.0'

@description('First run of the hourly schedule. Automation requires it to be at least 5 minutes in the future.')
param scheduleStartTime string = dateTimeAdd(utcNow('yyyy-MM-ddTHH:mm:ssZ'), 'PT1H')

@description('Attach the hourly schedule to the runbook. Leave false until imports, RBAC and a manual tick pass. False does not remove an existing attachment on incremental redeployment.')
param scheduleEnabled bool = false

var tags = {
  'tuxlet-owner': ownerId
  'tuxlet-deployment': deploymentId
  'tuxlet-component': 'insub-maintenance'
}

// Actions must equal contracts/operator-role.md exactly; tests/Contract/Infra.Tests.ps1 checks it.
resource operatorRole 'Microsoft.Authorization/roleDefinitions@2022-04-01' = {
  name: guid(subscription().id, 'tuxlet-maint-operator', deploymentId)
  properties: {
    roleName: 'Tuxlet Maintenance Operator (${deploymentId})'
    description: 'Tuxlet in-sub maintenance operator: read, patch, assess, session check and restart VMs. No write, delete, start or deallocate.'
    type: 'CustomRole'
    permissions: [
      {
        actions: [
          'Microsoft.Resources/subscriptions/read'
          'Microsoft.Resources/tags/read'
          'Microsoft.Resources/subscriptions/resourceGroups/read'
          'Microsoft.Compute/virtualMachines/read'
          'Microsoft.Compute/virtualMachines/instanceView/read'
          'Microsoft.Compute/virtualMachines/installPatches/action'
          'Microsoft.Compute/virtualMachines/assessPatches/action'
          'Microsoft.Compute/virtualMachines/runCommand/action'
          'Microsoft.Compute/virtualMachines/restart/action'
          'Microsoft.Compute/locations/operations/read'
        ]
        notActions: []
        dataActions: []
        notDataActions: []
      }
    ]
    assignableScopes: [
      subscription().id
    ]
  }
}

// Data-plane "Tuxlet Maintenance Records Writer", split in two definitions so each table gets
// exactly its contract permissions. Neither includes delete.
resource vmResultsWriterRole 'Microsoft.Authorization/roleDefinitions@2022-04-01' = {
  name: guid(subscription().id, 'tuxlet-maint-records-vmresults', deploymentId)
  properties: {
    roleName: 'Tuxlet Maintenance Records Writer - vmresults (${deploymentId})'
    description: 'Insert-only access to the Tuxlet maintenance audit table: read and add entities. No update or delete.'
    type: 'CustomRole'
    permissions: [
      {
        actions: []
        notActions: []
        dataActions: [
          'Microsoft.Storage/storageAccounts/tableServices/tables/entities/read'
          'Microsoft.Storage/storageAccounts/tableServices/tables/entities/add/action'
        ]
        notDataActions: []
      }
    ]
    assignableScopes: [
      subscription().id
    ]
  }
}

resource runsWriterRole 'Microsoft.Authorization/roleDefinitions@2022-04-01' = {
  name: guid(subscription().id, 'tuxlet-maint-records-runs', deploymentId)
  properties: {
    roleName: 'Tuxlet Maintenance Records Writer - runs (${deploymentId})'
    description: 'Access to the Tuxlet maintenance run-state table: read, add and update entities. No delete.'
    type: 'CustomRole'
    permissions: [
      {
        actions: []
        notActions: []
        dataActions: [
          'Microsoft.Storage/storageAccounts/tableServices/tables/entities/read'
          'Microsoft.Storage/storageAccounts/tableServices/tables/entities/add/action'
          'Microsoft.Storage/storageAccounts/tableServices/tables/entities/update/action'
        ]
        notDataActions: []
      }
    ]
    assignableScopes: [
      subscription().id
    ]
  }
}

resource rg 'Microsoft.Resources/resourceGroups@2024-03-01' = {
  name: resourceGroupName
  location: location
  tags: tags
}

module operator 'modules/operator.bicep' = {
  name: 'tuxlet-maint-${deploymentId}'
  scope: rg
  params: {
    location: location
    tags: tags
    deploymentId: deploymentId
    adminPrincipalIds: adminPrincipalIds
    vmResultsWriterRoleId: vmResultsWriterRole.id
    runsWriterRoleId: runsWriterRole.id
    moduleContentUri: moduleContentUri
    runbookContentUri: runbookContentUri
    planRepo: planRepo
    planTag: planTag
    planPath: planPath
    digestIndexPath: digestIndexPath
    tagOwnerName: tagOwnerName
    tagDeploymentName: tagDeploymentName
    tagSetupStateName: tagSetupStateName
    azPackageVersion: azPackageVersion
    scheduleStartTime: scheduleStartTime
  }
}

resource operatorAssignment 'Microsoft.Authorization/roleAssignments@2022-04-01' = {
  name: guid(subscription().id, operatorRole.id, 'tuxlet-maint-operator', deploymentId)
  properties: {
    roleDefinitionId: operatorRole.id
    principalId: operator.outputs.operatorPrincipalId
    principalType: 'ServicePrincipal'
    description: 'Tuxlet in-sub maintenance operator (${deploymentId}).'
  }
}

// Attach the schedule only after package imports, settings and all role assignments exist.
// RBAC propagation still needs to be verified during the authorized integration trial.
module schedule 'modules/schedule.bicep' = if (scheduleEnabled) {
  name: 'tuxlet-maint-schedule-${deploymentId}'
  scope: rg
  params: {
    automationAccountName: operator.outputs.automationAccountName
    subscriptionId: subscription().subscriptionId
  }
  dependsOn: [
    operatorAssignment
  ]
}

output resourceGroupName string = rg.name
output operatorClientId string = operator.outputs.operatorClientId
output operatorPrincipalId string = operator.outputs.operatorPrincipalId
output storageAccountName string = operator.outputs.storageAccountName
output automationAccountName string = operator.outputs.automationAccountName
