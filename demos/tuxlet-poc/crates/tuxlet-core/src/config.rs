use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Config {
    pub schema_version: u32,
    pub tenant_id: String,
    pub subscription_id: String,
    pub region: String,
    pub bootstrap_resource_group: String,
    pub shared_resource_group: String,
    pub virtual_network: String,
    pub subnet: String,
    pub bastion: String,
    pub ssh_user: String,
    #[serde(default)]
    pub standalone: bool,
    pub admin: Option<Admin>,
    #[serde(default)]
    pub enterprise: Enterprise,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Admin {
    pub url: String,
    pub audience: String,
    /// Object ID of the administration API's managed identity, recorded by bootstrap.
    /// Onboarding grants it VM read and run-command rights on each user resource group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub principal_id: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Enterprise {
    pub application_insights_key: Option<String>,
    pub application_insights_connection_string: Option<String>,
    pub notices_url: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Recipe {
    pub id: String,
    pub display_name: String,
    pub description: String,
    pub default_size: String,
    pub sizes: Vec<String>,
    pub regions: Vec<String>,
    pub image: Image,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Image {
    pub publisher: String,
    pub offer: String,
    pub sku: String,
    pub version: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Catalog {
    schema_version: u32,
    recipes: Vec<Recipe>,
}

pub fn https(value: &str) -> Result<reqwest::Url> {
    let url = reqwest::Url::parse(value)?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        bail!("Integration URLs must be HTTPS, without user information or fragments.");
    }
    Ok(url)
}

/// Administration API URL. Test-harness builds also accept loopback HTTP for a local fake API.
pub fn admin_url(value: &str) -> Result<reqwest::Url> {
    #[cfg(feature = "test-harness")]
    if let Ok(url) = reqwest::Url::parse(value)
        && url.scheme() == "http"
        && url.host_str() == Some("127.0.0.1")
    {
        return Ok(url);
    }
    https(value)
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let config: Self = serde_json::from_slice(&fs::read(path)
            .with_context(|| format!("Read configuration {}. Copy config.example.json and supply your deployment values.", path.display()))?)?;
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> Result<()> {
        if self.schema_version != 1 {
            bail!("Unsupported configuration schemaVersion.");
        }
        if self.standalone && self.admin.is_some() {
            bail!(
                "standalone=true requires admin=null. Use a separate standalone configuration; a configured administration API must not be bypassed."
            );
        }
        Uuid::parse_str(&self.tenant_id).context("tenantId must be a GUID")?;
        Uuid::parse_str(&self.subscription_id).context("subscriptionId must be a GUID")?;
        for value in [
            &self.region,
            &self.bootstrap_resource_group,
            &self.shared_resource_group,
            &self.virtual_network,
            &self.subnet,
            &self.bastion,
            &self.ssh_user,
        ] {
            crate::name(value)?;
        }
        if self
            .bootstrap_resource_group
            .eq_ignore_ascii_case(&self.shared_resource_group)
        {
            bail!("Bootstrap/API resources must be in a separate resource group.");
        }
        if !self
            .ssh_user
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
            || !self.ssh_user.as_bytes()[0].is_ascii_lowercase()
            || self.ssh_user == "root"
        {
            bail!("sshUser must be a non-root Linux user name.");
        }
        if let Some(admin) = &self.admin {
            admin_url(&admin.url)?;
            if admin.audience.trim().is_empty() {
                bail!("admin.audience is required.");
            }
            if let Some(id) = &admin.principal_id {
                Uuid::parse_str(id).context("admin.principalId must be a GUID")?;
            }
        }
        Ok(())
    }

    pub fn group_id(&self, group: &str) -> String {
        format!(
            "/subscriptions/{}/resourceGroups/{group}",
            self.subscription_id
        )
    }

    pub fn subnet_id(&self) -> String {
        format!(
            "{}/providers/Microsoft.Network/virtualNetworks/{}/subnets/{}",
            self.group_id(&self.shared_resource_group),
            self.virtual_network,
            self.subnet
        )
    }

    pub fn validate_vm_id(&self, id: &str) -> Result<()> {
        let parts: Vec<_> = id.split('/').collect();
        if parts.len() != 9
            || !parts[1].eq_ignore_ascii_case("subscriptions")
            || !parts[2].eq_ignore_ascii_case(&self.subscription_id)
            || !parts[3].eq_ignore_ascii_case("resourceGroups")
            || !parts[5].eq_ignore_ascii_case("providers")
            || !parts[6].eq_ignore_ascii_case("Microsoft.Compute")
            || !parts[7].eq_ignore_ascii_case("virtualMachines")
        {
            bail!("The VM ID must belong to the configured central subscription.");
        }
        // Existing resources follow Azure's naming rules, not the stricter PoC creation rules.
        if !azure_group_name(parts[4]) || !azure_vm_name(parts[8]) {
            bail!("The VM ID has an invalid resource group or VM name.");
        }
        Ok(())
    }
}

/// Azure resource group: 1-90 letters, digits, `_`, `-`, `.`, `(`, `)`; not ending in `.`.
fn azure_group_name(value: &str) -> bool {
    (1..=90).contains(&value.chars().count())
        && !value.ends_with('.')
        && value
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '(' | ')'))
}

/// Azure VM: 1-64 characters without whitespace, controls, or reserved punctuation;
/// not starting with `_` or ending in `.` or `-`.
fn azure_vm_name(value: &str) -> bool {
    const RESERVED: &str = "~!@#$%^&*()=+[]{}\\|;:'\",<>/?`";
    (1..=64).contains(&value.chars().count())
        && !value.starts_with('_')
        && !value.ends_with(['.', '-'])
        && value
            .chars()
            .all(|c| !c.is_whitespace() && !c.is_control() && !RESERVED.contains(c))
}

pub fn data_root() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("TUX_POC_DATA_DIR") {
        return Ok(path.into());
    }
    Ok(dirs::data_local_dir()
        .context("Cannot locate the user data directory")?
        .join("TuxletPoc"))
}

pub fn catalog(path: Option<&Path>) -> Result<Vec<Recipe>> {
    let text = match path {
        Some(path) => {
            fs::read_to_string(path).with_context(|| format!("Read catalog {}", path.display()))?
        }
        None => include_str!("../../../recipes.json").to_owned(),
    };
    let catalog: Catalog = serde_json::from_str(&text).context("Invalid local recipe catalog")?;
    if catalog.schema_version != 1 || catalog.recipes.is_empty() {
        bail!("Catalog requires schemaVersion 1 and at least one recipe.");
    }
    let mut ids = std::collections::HashSet::new();
    for recipe in &catalog.recipes {
        crate::name(&recipe.id)?;
        if !ids.insert(&recipe.id)
            || !recipe.sizes.contains(&recipe.default_size)
            || recipe.regions.is_empty()
        {
            bail!(
                "Recipe {} has a duplicate ID, invalid default size, or no regions.",
                recipe.id
            );
        }
        for value in recipe.sizes.iter().chain(&recipe.regions) {
            crate::name(value)?;
        }
        if recipe.display_name.trim().is_empty()
            || recipe.image.publisher != "Canonical"
            || recipe.image.offer != "ubuntu-24_04-lts"
            || recipe.image.sku != "server"
            || recipe.image.version.is_empty()
            || !recipe
                .image
                .version
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.')
        {
            bail!("PoC recipes support the public Canonical Ubuntu 24.04 server image only.");
        }
    }
    Ok(catalog.recipes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standalone_requires_explicit_opt_in_and_no_admin_configuration() {
        let mut value: serde_json::Value =
            serde_json::from_str(include_str!("../../../config.example.json")).unwrap();
        value.as_object_mut().unwrap().remove("standalone");
        let config: Config = serde_json::from_value(value.clone()).unwrap();
        config.validate().unwrap();
        assert!(!config.standalone);

        value["standalone"] = serde_json::json!(true);
        let config: Config = serde_json::from_value(value.clone()).unwrap();
        config.validate().unwrap();
        assert!(config.standalone);

        value["admin"] = serde_json::json!({
            "url":"https://admin.example.invalid","audience":"api://test"
        });
        let config: Config = serde_json::from_value(value.clone()).unwrap();
        assert!(
            config
                .validate()
                .unwrap_err()
                .to_string()
                .contains("standalone=true requires admin=null")
        );

        value["standalone"] = serde_json::json!(false);
        let config: Config = serde_json::from_value(value).unwrap();
        config.validate().unwrap();
        assert!(!config.standalone);
    }

    #[test]
    fn standalone_rejects_non_boolean_values() {
        let mut value: serde_json::Value =
            serde_json::from_str(include_str!("../../../config.example.json")).unwrap();
        for invalid in [
            serde_json::json!("true"),
            serde_json::json!(1),
            serde_json::Value::Null,
        ] {
            value["standalone"] = invalid;
            assert!(serde_json::from_value::<Config>(value.clone()).is_err());
        }
    }

    #[test]
    fn example_and_catalog_are_valid() {
        let config: Config =
            serde_json::from_str(include_str!("../../../config.example.json")).unwrap();
        config.validate().unwrap();
        assert_eq!(catalog(None).unwrap().len(), 1);
        config
            .validate_vm_id(&format!(
                "{}/providers/Microsoft.Compute/virtualMachines/demo",
                config.group_id("user-rg")
            ))
            .unwrap();
        assert!(config.validate_vm_id("/subscriptions/other/resourceGroups/rg/providers/Microsoft.Compute/virtualMachines/vm").is_err());
        let vm_id = |group: &str, vm: &str| {
            format!(
                "{}/providers/Microsoft.Compute/virtualMachines/{vm}",
                config.group_id(group)
            )
        };
        let long_group = "g".repeat(90);
        let long_vm = "v".repeat(64);
        for (group, vm) in [
            ("rg_(core).v2", "vm.build-01"),
            (long_group.as_str(), long_vm.as_str()),
        ] {
            config.validate_vm_id(&vm_id(group, vm)).unwrap();
        }
        let too_long_group = "g".repeat(91);
        let too_long_vm = "v".repeat(65);
        for (group, vm) in [
            ("rg.", "vm"),
            ("rg;x", "vm"),
            (too_long_group.as_str(), "vm"),
            ("rg", too_long_vm.as_str()),
            ("rg", "_vm"),
            ("rg", "vm-"),
            ("rg", "vm&x"),
            ("rg", "vm x"),
        ] {
            assert!(
                config.validate_vm_id(&vm_id(group, vm)).is_err(),
                "{group}/{vm}"
            );
        }
        assert!(https("http://example.test").is_err());
        assert!(https("https://user:password@example.test").is_err());
    }
}
