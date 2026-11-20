use crate::config::{Config, Image};
use serde_json::{Value, json};

fn template(resources: Vec<Value>) -> Value {
    json!({
        "$schema": "https://schema.management.azure.com/schemas/2019-04-01/deploymentTemplate.json#",
        "contentVersion": "1.0.0.0",
        "resources": resources
    })
}

pub fn tags(config: &Config, owner: Option<&str>, context: Option<&str>) -> Value {
    let mut tags = json!({"TuxletDeployment": config.shared_resource_group});
    if let Some(owner) = owner {
        tags["TuxletOwner"] = json!(owner);
    }
    if let Some(context) = context {
        tags["TuxletContext"] = json!(context);
    }
    tags
}

pub fn network(config: &Config) -> Value {
    let group = config.group_id(&config.shared_resource_group);
    let nsg = format!("{group}/providers/Microsoft.Network/networkSecurityGroups/tuxlet-guests");
    let vnet = format!(
        "{group}/providers/Microsoft.Network/virtualNetworks/{}",
        config.virtual_network
    );
    let pip = format!(
        "{group}/providers/Microsoft.Network/publicIPAddresses/{}-ip",
        config.bastion
    );
    let common = tags(config, None, None);
    let nat = format!("{group}/providers/Microsoft.Network/natGateways/tuxlet-outbound");
    let nat_ip =
        format!("{group}/providers/Microsoft.Network/publicIPAddresses/tuxlet-outbound-ip");
    template(vec![
        json!({"type":"Microsoft.Network/networkSecurityGroups","apiVersion":"2023-09-01","name":"tuxlet-guests","location":config.region,"tags":common,
        "properties":{"securityRules":[
            {"name":"BastionSsh","properties":{"priority":100,"direction":"Inbound","access":"Allow","protocol":"Tcp","sourceAddressPrefix":"10.42.0.0/26","sourcePortRange":"*","destinationAddressPrefix":"*","destinationPortRange":"22"}},
            {"name":"DenyOtherInbound","properties":{"priority":200,"direction":"Inbound","access":"Deny","protocol":"*","sourceAddressPrefix":"*","sourcePortRange":"*","destinationAddressPrefix":"*","destinationPortRange":"*"}}
        ]}}),
        json!({"type":"Microsoft.Network/virtualNetworks","apiVersion":"2023-09-01","name":config.virtual_network,"location":config.region,"tags":common,"dependsOn":[nsg,nat],
        "properties":{"addressSpace":{"addressPrefixes":["10.42.0.0/16"]},"subnets":[
            {"name":"AzureBastionSubnet","properties":{"addressPrefix":"10.42.0.0/26"}},
            {"name":config.subnet,"properties":{"addressPrefix":"10.42.1.0/24","networkSecurityGroup":{"id":nsg},"natGateway":{"id":nat},"defaultOutboundAccess":false}}
        ]}}),
        json!({"type":"Microsoft.Network/publicIPAddresses","apiVersion":"2023-09-01","name":format!("{}-ip",config.bastion),"location":config.region,"tags":common,
            "sku":{"name":"Standard"},"properties":{"publicIPAllocationMethod":"Static"}}),
        json!({"type":"Microsoft.Network/bastionHosts","apiVersion":"2023-09-01","name":config.bastion,"location":config.region,"tags":common,
            "sku":{"name":"Standard"},"dependsOn":[vnet,pip],"properties":{"enableTunneling":true,
                "ipConfigurations":[{"name":"bastion","properties":{"subnet":{"id":format!("{vnet}/subnets/AzureBastionSubnet")},"publicIPAddress":{"id":pip}}}]}}),
        json!({"type":"Microsoft.Network/publicIPAddresses","apiVersion":"2023-09-01","name":"tuxlet-outbound-ip","location":config.region,"tags":common,
            "sku":{"name":"Standard"},"properties":{"publicIPAllocationMethod":"Static"}}),
        json!({"type":"Microsoft.Network/natGateways","apiVersion":"2023-09-01","name":"tuxlet-outbound","location":config.region,"tags":common,
            "sku":{"name":"Standard"},"dependsOn":[nat_ip],"properties":{"publicIpAddresses":[{"id":nat_ip}],"idleTimeoutInMinutes":4}}),
    ])
}

pub fn teardown_resources(
    config: &Config,
    context: &str,
    resources: &[Value],
    vms: &[Value],
    include_vms: bool,
) -> Vec<Value> {
    use std::collections::HashSet;
    let shared = config.group_id(&config.shared_resource_group);
    let mut allowed: HashSet<String> = network(config)["resources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            format!(
                "{shared}/providers/{}/{}",
                r["type"].as_str().unwrap(),
                r["name"].as_str().unwrap()
            )
            .to_ascii_lowercase()
        })
        .collect();
    for vm in vms.iter().filter(|vm| {
        vm["tags"]["TuxletDeployment"] == config.shared_resource_group
            && vm["tags"]["TuxletContext"] == context
    }) {
        if !include_vms {
            continue;
        }
        if let Some(id) = vm["id"].as_str() {
            allowed.insert(id.to_ascii_lowercase());
        }
        for nic in vm["networkProfile"]["networkInterfaces"]
            .as_array()
            .into_iter()
            .flatten()
        {
            if nic["deleteOption"] != "Delete"
                && nic["properties"]["deleteOption"] != "Delete"
                && let Some(id) = nic["id"].as_str()
            {
                allowed.insert(id.to_ascii_lowercase());
            }
        }
    }
    resources
        .iter()
        .filter(|resource| {
            resource["tags"]["TuxletDeployment"] == config.shared_resource_group
                && resource["tags"]["TuxletContext"] == context
                && resource["resourceGroup"].as_str().is_some_and(|group| {
                    !group.eq_ignore_ascii_case(&config.bootstrap_resource_group)
                })
                && resource["id"]
                    .as_str()
                    .is_some_and(|id| allowed.contains(&id.to_ascii_lowercase()))
        })
        .cloned()
        .collect()
}

pub struct Vm<'a> {
    pub name: &'a str,
    pub owner: &'a str,
    pub context: &'a str,
    pub recipe: &'a str,
    pub size: &'a str,
    pub image: &'a Image,
    pub public_key: &'a str,
}

pub fn vm(config: &Config, spec: Vm<'_>) -> Value {
    let mut tags = tags(config, Some(spec.owner), Some(spec.context));
    tags["TuxletRecipe"] = json!(spec.recipe);
    let nic = format!("{}-nic", spec.name);
    let nic_id = format!("[resourceId('Microsoft.Network/networkInterfaces', '{nic}')]");
    template(vec![
        json!({"type":"Microsoft.Network/networkInterfaces","apiVersion":"2023-09-01","name":nic,"location":config.region,"tags":tags,
            "properties":{"ipConfigurations":[{"name":"private","properties":{"privateIPAllocationMethod":"Dynamic","subnet":{"id":config.subnet_id()}}}]}}),
        json!({"type":"Microsoft.Compute/virtualMachines","apiVersion":"2024-03-01","name":spec.name,"location":config.region,"tags":tags,"dependsOn":[nic_id],
        "properties":{
            "hardwareProfile":{"vmSize":spec.size},
            "storageProfile":{"imageReference":spec.image,"osDisk":{"createOption":"FromImage","deleteOption":"Delete","managedDisk":{"storageAccountType":"Premium_LRS"}}},
            "osProfile":{"computerName":spec.name,"adminUsername":config.ssh_user,
                "linuxConfiguration":{"disablePasswordAuthentication":true,
                    "ssh":{"publicKeys":[{"path":format!("/home/{}/.ssh/authorized_keys",config.ssh_user),"keyData":spec.public_key}]}}},
            "networkProfile":{"networkInterfaces":[{"id":nic_id,"properties":{"deleteOption":"Delete"}}]},
            "diagnosticsProfile":{"bootDiagnostics":{"enabled":true}}
        }}),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn teardown_preserves_unknown_resources_disks_bootstrap_and_cascaded_nics() {
        let config: Config =
            serde_json::from_str(include_str!("../../../config.example.json")).unwrap();
        let prefix = format!("{}/providers", config.group_id("tuxlet-test"));
        let vm_id = format!("{prefix}/Microsoft.Compute/virtualMachines/test");
        let nic_id = format!("{prefix}/Microsoft.Network/networkInterfaces/test-nic");
        let resource = |id: &str, group: &str| json!({"id":id,"resourceGroup":group,"tags":{"TuxletDeployment":config.shared_resource_group,"TuxletContext":"poc"}});
        let mut vm = resource(&vm_id, "tuxlet-test");
        vm["networkProfile"] = json!({"networkInterfaces":[{"id":nic_id,"deleteOption":"Delete"}]});
        let mut resources = vec![
            vm.clone(),
            resource(&nic_id, "tuxlet-test"),
            resource(
                &format!("{prefix}/Microsoft.Compute/disks/data"),
                "tuxlet-test",
            ),
            resource(
                &format!("{prefix}/Microsoft.Storage/storageAccounts/keep"),
                "tuxlet-test",
            ),
        ];
        let shared = format!(
            "{}/providers/Microsoft.Network/virtualNetworks/{}",
            config.group_id(&config.shared_resource_group),
            config.virtual_network
        );
        resources.push(resource(&shared, &config.shared_resource_group));
        resources.push(resource(&shared, &config.bootstrap_resource_group));
        let selected = teardown_resources(&config, "poc", &resources, &[vm.clone()], true);
        assert_eq!(selected.len(), 2);
        assert!(
            selected
                .iter()
                .all(|r| r["id"] == vm_id || r["id"] == shared)
        );
        assert_eq!(
            teardown_resources(&config, "poc", &resources, &[vm.clone()], false).len(),
            1
        );
        vm["networkProfile"]["networkInterfaces"][0]["deleteOption"] = json!("Detach");
        assert_eq!(
            teardown_resources(&config, "poc", &resources, &[vm], true).len(),
            3
        );
        assert!(teardown_resources(&config, "other", &resources, &[], true).is_empty());
    }
    #[test]
    fn templates_keep_guests_private_and_preserve_bootstrap() {
        let config: Config =
            serde_json::from_str(include_str!("../../../config.example.json")).unwrap();
        let network = network(&config);
        assert_eq!(network["resources"][3]["sku"]["name"], "Standard");
        assert_eq!(
            network["resources"][3]["properties"]["enableTunneling"],
            true
        );
        assert_eq!(
            network["resources"][0]["properties"]["securityRules"][1]["properties"]["access"],
            "Deny"
        );
        let image = crate::config::catalog(None).unwrap().remove(0).image;
        let vm = vm(
            &config,
            Vm {
                name: "test",
                owner: "owner",
                context: "dev",
                recipe: "ubuntu-dev",
                size: "Standard_D8as_v5",
                image: &image,
                public_key: "ssh-ed25519 test",
            },
        );
        assert!(!vm.to_string().contains("publicIPAddress"));
        assert!(!vm.to_string().contains(&config.bootstrap_resource_group));
        assert_eq!(
            vm["resources"][1]["properties"]["osProfile"]["linuxConfiguration"]["disablePasswordAuthentication"],
            true
        );
    }
}
