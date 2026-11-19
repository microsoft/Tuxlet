param location string = resourceGroup().location
param containerImage string
param tenantId string
param subscriptionId string = subscription().subscriptionId
@description('Client ID of the single-tenant API application exposing user_impersonation.')
param apiAudience string
param name string = 'tuxlet-admin'
@description('Bootstrap resource group name; the API refuses to start without it.')
@minLength(1)
param deploymentTag string
@description('Set both registryServer and pullIdentityId for private ACR pulls.')
param registryServer string = ''
param pullIdentityId string = ''

resource environment 'Microsoft.App/managedEnvironments@2024-03-01' = {
  name: '${name}-env'
  location: location
  tags: { TuxletDeployment: deploymentTag }
  properties: {}
}

// The API's own Azure identity: Reader here (policy tags), plus per-user-RG VM read and
// run-command rights granted by `tux onboard-user`. No subscription-wide access.
resource apiIdentity 'Microsoft.ManagedIdentity/userAssignedIdentities@2023-01-31' = {
  name: '${name}-api'
  location: location
  tags: { TuxletDeployment: deploymentTag }
}

var readerRole = subscriptionResourceId('Microsoft.Authorization/roleDefinitions', 'acdd72a7-3385-48ef-bd42-f606fba81ae7')

resource policyReader 'Microsoft.Authorization/roleAssignments@2022-04-01' = {
  name: guid(resourceGroup().id, apiIdentity.id, readerRole)
  properties: {
    roleDefinitionId: readerRole
    principalId: apiIdentity.properties.principalId
    principalType: 'ServicePrincipal'
  }
}

resource app 'Microsoft.App/containerApps@2024-03-01' = {
  name: name
  location: location
  tags: { TuxletDeployment: deploymentTag }
  identity: {
    type: 'UserAssigned'
    userAssignedIdentities: union({ '${apiIdentity.id}': {} }, empty(pullIdentityId) ? {} : { '${pullIdentityId}': {} })
  }
  properties: {
    managedEnvironmentId: environment.id
    configuration: {
      activeRevisionsMode: 'Single'
      registries: empty(registryServer) ? [] : [{
        server: registryServer
        identity: pullIdentityId
      }]
      ingress: {
        external: true
        targetPort: 8080
        transport: 'http'
        allowInsecure: false
      }
    }
    template: {
      containers: [{
        name: 'admin'
        image: containerImage
        resources: { cpu: json('0.25'), memory: '0.5Gi' }
        env: [
          { name: 'TUX_TENANT_ID', value: tenantId }
          { name: 'TUX_SUBSCRIPTION_ID', value: subscriptionId }
          { name: 'TUX_API_AUDIENCE', value: apiAudience }
          { name: 'TUX_DEPLOYMENT', value: deploymentTag }
          { name: 'TUX_POLICY_RESOURCE_GROUP', value: resourceGroup().name }
          { name: 'AZURE_CLIENT_ID', value: apiIdentity.properties.clientId }
        ]
        probes: [{
          type: 'Readiness'
          httpGet: { path: '/healthz', port: 8080 }
          initialDelaySeconds: 2
          periodSeconds: 10
        }]
      }]
      // One replica: VM admission is serialized in-process and maintenance runs on one scheduler.
      scale: { minReplicas: 1, maxReplicas: 1 }
    }
  }
  dependsOn: [policyReader]
}

output adminUrl string = 'https://${app.properties.configuration.ingress.fqdn}'
output apiPrincipalId string = apiIdentity.properties.principalId
