// Kept separate so the subscription-scope operator assignment can complete before activation.
param automationAccountName string
param subscriptionId string

resource automation 'Microsoft.Automation/automationAccounts@2024-10-23' existing = {
  name: automationAccountName
}

resource hourlyJob 'Microsoft.Automation/automationAccounts/jobSchedules@2024-10-23' = {
  parent: automation
  name: guid(automation.id, 'Start-TuxletMaintenance', 'tuxlet-maint-hourly')
  properties: {
    runbook: {
      name: 'Start-TuxletMaintenance'
    }
    schedule: {
      name: 'tuxlet-maint-hourly'
    }
    parameters: {
      SubscriptionId: subscriptionId
    }
  }
}
