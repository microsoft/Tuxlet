use serde_json::Value;
use std::net::IpAddr;
use std::path::Path;
use tuxlet_core::azure::{Account, AzCli};

const RESOURCE_GROUP_LOCATION: &str = "westus";

fn required_env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("set {name} before running this test"))
}

fn is_loopback_endpoint(endpoint: &str) -> bool {
    let Some((scheme, address)) = endpoint.split_once("://") else {
        return false;
    };
    if !matches!(scheme, "http" | "https") {
        return false;
    }

    let authority = address.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return false;
    }

    if let Some(ipv6) = authority.strip_prefix('[') {
        let Some((host, suffix)) = ipv6.split_once(']') else {
            return false;
        };
        if !suffix.is_empty()
            && !suffix
                .strip_prefix(':')
                .is_some_and(|port| port.parse::<u16>().is_ok())
        {
            return false;
        }
        return host
            .parse::<IpAddr>()
            .is_ok_and(|address| address.is_loopback());
    }

    if let Ok(address) = authority.parse::<IpAddr>() {
        return address.is_loopback();
    }

    let host = match authority.rsplit_once(':') {
        Some((host, port)) if port.parse::<u16>().is_ok() => host,
        Some(_) => return false,
        None => authority,
    };
    host.parse::<IpAddr>()
        .is_ok_and(|address| address.is_loopback())
        || host.eq_ignore_ascii_case("localhost")
        || host
            .get(host.len().saturating_sub(".localhost".len())..)
            .is_some_and(|suffix| suffix.eq_ignore_ascii_case(".localhost"))
}

fn normalized_endpoint(endpoint: &str) -> &str {
    endpoint.trim_end_matches('/')
}

#[test]
#[ignore = "needs the Azure CLI signed in to a local Azure Double; run by the Integration workflow, see src/crates/tux/README.md"]
fn real_azure_cli_uses_local_azure_double() {
    let endpoint = required_env("AZURE_DOUBLE_RESOURCE_MANAGER_ENDPOINT");
    assert!(
        is_loopback_endpoint(&endpoint),
        "refusing to call a non-loopback Resource Manager endpoint: {endpoint}"
    );

    let config_dir = required_env("AZURE_CONFIG_DIR");
    assert!(
        Path::new(&config_dir).is_dir(),
        "AZURE_CONFIG_DIR must point to the prepared isolated CLI profile"
    );

    let program = std::env::var_os("AZURE_CLI_PATH").unwrap_or_else(|| {
        if cfg!(windows) {
            "az.cmd".into()
        } else {
            "az".into()
        }
    });
    let cli = AzCli::with_program(program)
        .with_env("AZURE_CONFIG_DIR", &config_dir)
        .with_env("AZURE_CORE_INSTANCE_DISCOVERY", "false");

    let cloud: Value = cli
        .run_json(&["cloud", "show", "--output", "json"])
        .expect("read the configured Azure CLI cloud");
    let authority = cloud
        .pointer("/endpoints/activeDirectory")
        .and_then(Value::as_str)
        .expect("configured cloud has a sign-in authority endpoint");
    assert!(
        is_loopback_endpoint(authority),
        "refusing to use a non-loopback sign-in authority endpoint: {authority}"
    );
    let configured_endpoint = cloud
        .pointer("/endpoints/resourceManager")
        .and_then(Value::as_str)
        .expect("configured cloud has a Resource Manager endpoint");
    assert_eq!(
        normalized_endpoint(configured_endpoint),
        normalized_endpoint(&endpoint),
        "the selected Azure CLI cloud must point to the configured local Azure Double"
    );

    let expected_tenant = required_env("AZURE_DOUBLE_TENANT_ID");
    let expected_subscription = required_env("AZURE_DOUBLE_SUBSCRIPTION_ID");
    let account: Account = cli
        .account()
        .expect("read the Azure CLI account from the local tenant");
    assert!(
        account.tenant_id.eq_ignore_ascii_case(&expected_tenant),
        "Azure CLI tenant {} does not match AZURE_DOUBLE_TENANT_ID",
        account.tenant_id
    );
    assert!(
        account.id.eq_ignore_ascii_case(&expected_subscription),
        "Azure CLI subscription {} does not match AZURE_DOUBLE_SUBSCRIPTION_ID",
        account.id
    );

    let group_name = required_env("AZURE_DOUBLE_RESOURCE_GROUP_NAME");
    let create_args = [
        "group",
        "create",
        "--name",
        &group_name,
        "--location",
        RESOURCE_GROUP_LOCATION,
        "--subscription",
        &expected_subscription,
        "--output",
        "json",
    ];
    let created: Value = cli
        .run_json(&create_args)
        .expect("create a resource group in the local Azure Double");
    let shown: Value = cli
        .run_json(&[
            "group",
            "show",
            "--name",
            &group_name,
            "--subscription",
            &expected_subscription,
            "--output",
            "json",
        ])
        .expect("read the resource group from the local Azure Double");

    let expected_id = format!("/subscriptions/{expected_subscription}/resourceGroups/{group_name}");
    for (operation, group) in [("create", created), ("show", shown)] {
        let id = group
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_else(|| panic!("az group {operation} returned no resource ID: {group}"));
        assert!(
            id.eq_ignore_ascii_case(&expected_id),
            "az group {operation} returned unexpected resource ID {id}"
        );
    }
}

#[test]
fn loopback_endpoint_guard_accepts_only_local_addresses() {
    for endpoint in [
        "http://localhost:7401",
        "https://127.0.0.1:7401/",
        "https://[::1]:7401/",
        "https://azure-double.localhost:7401",
    ] {
        assert!(is_loopback_endpoint(endpoint), "{endpoint}");
    }

    for endpoint in [
        "https://management.azure.com",
        "https://192.0.2.1:7401",
        "https://localhost.example.com",
        "https://user@localhost:7401",
        "file://localhost",
        "https://[2001:db8::1]:7401",
    ] {
        assert!(!is_loopback_endpoint(endpoint), "{endpoint}");
    }
}

#[test]
fn endpoint_normalization_removes_only_trailing_slashes() {
    assert_eq!(
        normalized_endpoint("https://localhost:7401///"),
        "https://localhost:7401"
    );
}
