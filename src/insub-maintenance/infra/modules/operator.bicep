// Resource-group half of the in-sub maintenance operator (research R7, R16). Deployed by
// ../main.bicep, which owns the subscription-scope role definitions and assignment.

@description('Azure region for every resource.')
param location string

@description('tuxlet-owner, tuxlet-deployment and tuxlet-component tags applied to every taggable resource.')
param tags object

@description('Originating deployment ID, stored in the DeploymentId Automation variable.')
param deploymentId string

@description('Object IDs that get Storage Table Data Reader on the storage account.')
param adminPrincipalIds string[]

@description('Role definition ID of the vmresults records writer (read and add only).')
param vmResultsWriterRoleId string

@description('Role definition ID of the runs records writer (read, add and update).')
param runsWriterRoleId string

param moduleContentUri string
param runbookContentUri string
param planRepo string
param planTag string
param planPath string
param digestIndexPath string
param tagOwnerName string
param tagDeploymentName string
param tagSetupStateName string
param azPackageVersion string
param scheduleStartTime string

@description('Storage account for run state and audit records.')
@minLength(3)
@maxLength(24)
param storageAccountName string = 'tuxmaint${uniqueString(resourceGroup().id)}'

@description('Automation account that hosts the hourly runbook.')
param automationAccountName string = 'aa-tuxlet-maint-${deploymentId}'

var storageTableDataReaderRoleId = subscriptionResourceId(
  'Microsoft.Authorization/roleDefinitions',
  '76199698-9eea-4c19-bc75-cec21354c6b6'
)

resource identity 'Microsoft.ManagedIdentity/userAssignedIdentities@2023-01-31' = {
  name: 'tuxlet-maint-operator'
  location: location
  tags: tags
}

// Identity-only access (R7): shared key disabled. Public endpoint stays reachable because
// Automation cloud jobs have no VNet integration.
resource storage 'Microsoft.Storage/storageAccounts@2024-01-01' = {
  name: storageAccountName
  location: location
  tags: tags
  kind: 'StorageV2'
  sku: {
    name: 'Standard_LRS'
  }
  properties: {
    allowSharedKeyAccess: false
    minimumTlsVersion: 'TLS1_2'
    supportsHttpsTrafficOnly: true
    allowBlobPublicAccess: false
    allowCrossTenantReplication: false
    defaultToOAuthAuthentication: true
    publicNetworkAccess: 'Enabled'
  }
}

resource tableService 'Microsoft.Storage/storageAccounts/tableServices@2024-01-01' = {
  parent: storage
  name: 'default'
}

resource runsTable 'Microsoft.Storage/storageAccounts/tableServices/tables@2024-01-01' = {
  parent: tableService
  name: 'runs'
}

resource vmResultsTable 'Microsoft.Storage/storageAccounts/tableServices/tables@2024-01-01' = {
  parent: tableService
  name: 'vmresults'
}

resource vmResultsWriter 'Microsoft.Authorization/roleAssignments@2022-04-01' = {
  scope: vmResultsTable
  name: guid(vmResultsTable.id, identity.id, vmResultsWriterRoleId)
  properties: {
    roleDefinitionId: vmResultsWriterRoleId
    principalId: identity.properties.principalId
    principalType: 'ServicePrincipal'
    description: 'Tuxlet operator: insert-only audit entries.'
  }
}

resource runsWriter 'Microsoft.Authorization/roleAssignments@2022-04-01' = {
  scope: runsTable
  name: guid(runsTable.id, identity.id, runsWriterRoleId)
  properties: {
    roleDefinitionId: runsWriterRoleId
    principalId: identity.properties.principalId
    principalType: 'ServicePrincipal'
    description: 'Tuxlet operator: run records, lock, health and progress markers.'
  }
}

resource adminReaders 'Microsoft.Authorization/roleAssignments@2022-04-01' = [
  for principalId in adminPrincipalIds: {
    scope: storage
    name: guid(storage.id, principalId, storageTableDataReaderRoleId)
    properties: {
      roleDefinitionId: storageTableDataReaderRoleId
      principalId: principalId
      description: 'Subscription administrator: read Tuxlet maintenance records.'
    }
  }
]

resource automation 'Microsoft.Automation/automationAccounts@2024-10-23' = {
  name: automationAccountName
  location: location
  tags: tags
  identity: {
    type: 'UserAssigned'
    userAssignedIdentities: {
      '${identity.id}': {}
    }
  }
  properties: {
    sku: {
      name: 'Basic'
    }
    disableLocalAuth: true
  }
}

resource runtime 'Microsoft.Automation/automationAccounts/runtimeEnvironments@2024-10-23' = {
  parent: automation
  name: 'tuxlet-powershell-7-4'
  location: location
  tags: tags
  properties: {
    description: 'PowerShell 7.4 runtime for the Tuxlet maintenance runbook.'
    runtime: {
      language: 'PowerShell'
      version: '7.4'
    }
    defaultPackages: {
      Az: azPackageVersion
    }
  }
}

resource azAccountsPackage 'Microsoft.Automation/automationAccounts/runtimeEnvironments/packages@2024-10-23' = {
  parent: runtime
  name: 'Az.Accounts'
  properties: {
    contentLink: {
      uri: 'https://www.powershellgallery.com/api/v2/package/Az.Accounts/5.5.3'
    }
  }
}

// Match the versions used by local and CI validation, rather than relying on the base bundle.
var azDependencies = [
  { name: 'Az.Compute', version: '11.9.0' }
  { name: 'Az.ResourceGraph', version: '1.3.0' }
  { name: 'Az.Resources', version: '10.2.0' }
]

resource azPackages 'Microsoft.Automation/automationAccounts/runtimeEnvironments/packages@2024-10-23' = [for package in azDependencies: {
  parent: runtime
  name: package.name
  properties: {
    contentLink: {
      uri: 'https://www.powershellgallery.com/api/v2/package/${package.name}/${package.version}'
    }
  }
  dependsOn: [
    azAccountsPackage
  ]
}]

resource modulePackage 'Microsoft.Automation/automationAccounts/runtimeEnvironments/packages@2024-10-23' = {
  parent: runtime
  name: 'Tuxlet.Maintenance'
  properties: {
    contentLink: {
      uri: moduleContentUri
    }
  }
  dependsOn: [
    azPackages
  ]
}

resource runbook 'Microsoft.Automation/automationAccounts/runbooks@2024-10-23' = {
  parent: automation
  name: 'Start-TuxletMaintenance'
  location: location
  tags: tags
  properties: {
    description: 'Hourly Tuxlet maintenance tick. Decides whether a run is due.'
    runbookType: 'PowerShell'
    runtimeEnvironment: runtime.name
    publishContentLink: {
      uri: runbookContentUri
    }
    logProgress: false
    logVerbose: false
  }
  dependsOn: [
    modulePackage
  ]
}

// Automation variables read by runbooks/Start-TuxletMaintenance.ps1 (contracts/admin-settings.md).
// Values are JSON-encoded strings, as Automation requires.
resource planRepoVariable 'Microsoft.Automation/automationAccounts/variables@2024-10-23' = {
  parent: automation
  name: 'PlanRepo'
  properties: {
    isEncrypted: false
    value: '"${planRepo}"'
  }
}

resource planTagVariable 'Microsoft.Automation/automationAccounts/variables@2024-10-23' = {
  parent: automation
  name: 'PlanTag'
  properties: {
    isEncrypted: false
    value: '"${planTag}"'
  }
}

resource planPathVariable 'Microsoft.Automation/automationAccounts/variables@2024-10-23' = {
  parent: automation
  name: 'PlanPath'
  properties: {
    isEncrypted: false
    value: '"${planPath}"'
  }
}

resource digestIndexPathVariable 'Microsoft.Automation/automationAccounts/variables@2024-10-23' = {
  parent: automation
  name: 'DigestIndexPath'
  properties: {
    isEncrypted: false
    value: '"${digestIndexPath}"'
  }
}

resource deploymentIdVariable 'Microsoft.Automation/automationAccounts/variables@2024-10-23' = {
  parent: automation
  name: 'DeploymentId'
  properties: {
    isEncrypted: false
    value: '"${deploymentId}"'
  }
}

resource operatorClientIdVariable 'Microsoft.Automation/automationAccounts/variables@2024-10-23' = {
  parent: automation
  name: 'OperatorClientId'
  properties: {
    isEncrypted: false
    value: '"${identity.properties.clientId}"'
  }
}

resource storageTableEndpointVariable 'Microsoft.Automation/automationAccounts/variables@2024-10-23' = {
  parent: automation
  name: 'StorageTableEndpoint'
  properties: {
    isEncrypted: false
    value: '"${storage.properties.primaryEndpoints.table}"'
  }
}

resource tagOwnerVariable 'Microsoft.Automation/automationAccounts/variables@2024-10-23' = if (!empty(tagOwnerName)) {
  parent: automation
  name: 'TagOwner'
  properties: {
    isEncrypted: false
    value: '"${tagOwnerName}"'
  }
}

resource tagDeploymentVariable 'Microsoft.Automation/automationAccounts/variables@2024-10-23' = if (!empty(tagDeploymentName)) {
  parent: automation
  name: 'TagDeployment'
  properties: {
    isEncrypted: false
    value: '"${tagDeploymentName}"'
  }
}

resource tagSetupStateVariable 'Microsoft.Automation/automationAccounts/variables@2024-10-23' = if (!empty(tagSetupStateName)) {
  parent: automation
  name: 'TagSetupState'
  properties: {
    isEncrypted: false
    value: '"${tagSetupStateName}"'
  }
}

resource hourly 'Microsoft.Automation/automationAccounts/schedules@2024-10-23' = {
  parent: automation
  name: 'tuxlet-maint-hourly'
  properties: {
    description: 'Hourly tick; the runbook decides whether a maintenance run is due.'
    frequency: 'Hour'
    interval: 1
    startTime: scheduleStartTime
    timeZone: 'UTC'
  }
}

output operatorPrincipalId string = identity.properties.principalId
output operatorClientId string = identity.properties.clientId
output storageAccountName string = storage.name
output automationAccountName string = automation.name
