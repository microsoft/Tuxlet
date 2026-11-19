#![cfg(feature = "test-harness")]

use assert_cmd::Command;
use predicates::prelude::*;
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    path::PathBuf,
    sync::mpsc,
    thread,
};

const SUB: &str = "00000000-0000-0000-0000-000000000002";
const TENANT: &str = "00000000-0000-0000-0000-000000000001";
const USER: &str = "00000000-0000-0000-0000-000000000042";
const API_PRINCIPAL: &str = "00000000-0000-0000-0000-000000000077";

/// Loopback stand-in for the administration API. Serves scripted responses in order and
/// records each request; it never forwards anything.
struct FakeApi {
    url: String,
    requests: mpsc::Receiver<Value>,
}

impl FakeApi {
    fn new(responses: Vec<(u16, Value)>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let (sender, requests) = mpsc::channel();
        thread::spawn(move || {
            for (status, body) in responses {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let mut parts = line.split_whitespace();
                let (method, path) = (parts.next().unwrap(), parts.next().unwrap());
                let (mut length, mut authorization) = (0, String::new());
                loop {
                    let mut header = String::new();
                    reader.read_line(&mut header).unwrap();
                    let Some((name, value)) = header.trim_end().split_once(':') else {
                        break;
                    };
                    match name.to_ascii_lowercase().as_str() {
                        "content-length" => length = value.trim().parse().unwrap(),
                        "authorization" => authorization = value.trim().to_owned(),
                        _ => {}
                    }
                }
                let mut bytes = vec![0; length];
                reader.read_exact(&mut bytes).unwrap();
                let request = if length == 0 {
                    Value::Null
                } else {
                    serde_json::from_slice(&bytes).unwrap()
                };
                sender
                    .send(json!({"method":method,"path":path,"authorization":authorization,"body":request}))
                    .unwrap();
                let text = body.to_string();
                write!(
                    stream,
                    "HTTP/1.1 {status} Scripted\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                    text.len()
                )
                .unwrap();
            }
        });
        Self { url, requests }
    }
    fn received(&self) -> Vec<Value> {
        self.requests.try_iter().collect()
    }
}

fn token() -> Value {
    call(
        &[
            "account",
            "get-access-token",
            "--resource",
            "api://tuxlet-test",
        ],
        json!({"accessToken":"api-token"}),
    )
}

struct Fixture {
    temp: tempfile::TempDir,
    calls: usize,
}

fn call(args: &[&str], response: Value) -> Value {
    json!({"args":args,"response":response})
}
fn identity() -> Vec<Value> {
    vec![
        call(
            &["account", "show"],
            json!({"tenantId":TENANT,"id":SUB,"user":{"type":"user"}}),
        ),
        call(
            &["ad", "signed-in-user", "show"],
            json!({"id":USER,"userPrincipalName":"tester@example.invalid"}),
        ),
    ]
}
fn vm() -> Value {
    json!({"id":format!("/subscriptions/{SUB}/resourceGroups/tuxlet-test/providers/Microsoft.Compute/virtualMachines/test-vm"),
        "name":"test-vm","location":"northeurope","powerState":"VM running","hardwareProfile":{"vmSize":"Standard_D8as_v5"},
        "tags":{"TuxletOwner":USER,"TuxletDeployment":"tuxlet-shared","TuxletContext":"poc","TuxletRecipe":"ubuntu-dev"},
        "storageProfile":{"osDisk":{"deleteOption":"Delete"}},"networkProfile":{"networkInterfaces":[]}})
}

impl Fixture {
    fn new(calls: Vec<Value>) -> Self {
        let temp = tempfile::tempdir().unwrap();
        fs::write(
            temp.path().join("config.json"),
            include_str!("../../../config.example.json"),
        )
        .unwrap();
        fs::write(
            temp.path().join("calls.json"),
            serde_json::to_vec(&calls).unwrap(),
        )
        .unwrap();
        fs::write(temp.path().join("position"), "0").unwrap();
        Self {
            temp,
            calls: calls.len(),
        }
    }
    fn root(&self) -> PathBuf {
        self.temp.path().join("state")
    }
    fn admin(&self, url: &str) {
        let path = self.temp.path().join("config.json");
        let mut config: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        config["admin"] =
            json!({"url":url,"audience":"api://tuxlet-test","principalId":API_PRINCIPAL});
        fs::write(path, config.to_string()).unwrap();
    }
    fn standalone(&self) {
        let path = self.temp.path().join("config.json");
        let mut config: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        config["standalone"] = json!(true);
        fs::write(path, config.to_string()).unwrap();
    }
    fn json(&self, args: &[&str]) -> Value {
        let output = self.command().args(args).assert().success();
        serde_json::from_slice(&output.get_output().stdout).unwrap()
    }
    fn command(&self) -> Command {
        let mut command = Command::cargo_bin("tux").unwrap();
        command
            .args(["--output", "json", "--color", "never", "--non-interactive"])
            .env("TUX_POC_CONFIG", self.temp.path().join("config.json"))
            .env("TUX_POC_DATA_DIR", self.root())
            .env("TUX_POC_AZ", assert_cmd::cargo::cargo_bin("tux-fake-azure"))
            .env("TUX_FAKE_SCRIPT", self.temp.path().join("calls.json"))
            .env("TUX_FAKE_POSITION", self.temp.path().join("position"))
            .env_remove("TUX_POC_CATALOG");
        command
    }
    fn context(&self) {
        fs::create_dir_all(self.root()).unwrap();
        fs::write(
            self.root().join("contexts.json"),
            json!([{"name":"poc","subscriptionId":SUB,"subscriptionName":"Test",
            "resourceGroup":"tuxlet-test","region":"northeurope","active":true,"provisioned":true}])
            .to_string(),
        )
        .unwrap();
    }
    fn assert_consumed(&self) {
        assert_eq!(
            fs::read_to_string(self.temp.path().join("position"))
                .unwrap()
                .parse::<usize>()
                .unwrap(),
            self.calls
        );
    }
}

#[test]
fn live_version_catalog_and_disabled_notices_are_offline_and_do_not_create_state() {
    let f = Fixture::new(vec![]);
    let result = f.command().arg("version").output().unwrap();
    assert!(result.status.success());
    let version: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(version["mode"], "azure");
    assert_eq!(version["protocol"], "2");
    assert_eq!(version["capabilities"]["standalone"], true);
    assert_eq!(version["capabilities"]["progressEvents"], true);
    f.command()
        .args(["catalog", "list"])
        .assert()
        .success()
        .stdout(predicate::str::contains("ubuntu-24_04-lts"));
    f.command()
        .args(["notices", "list"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"disabled\""));
    assert!(!f.root().exists());
    f.assert_consumed();
}

#[test]
fn missing_configuration_and_failed_auth_fail_without_output() {
    let f = Fixture::new(vec![
        json!({"args":["account","show"],"error":"AUTH_REQUIRED"}),
    ]);
    f.command()
        .args(["auth", "status"])
        .assert()
        .failure()
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("AUTH_REQUIRED"));
    f.assert_consumed();
    f.command()
        .env("TUX_POC_CONFIG", f.temp.path().join("missing.json"))
        .arg("list")
        .assert()
        .failure()
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("Read configuration"));
    assert!(!f.root().exists());
}

#[test]
fn wrong_tenant_and_out_of_deployment_ids_stop_before_vm_calls() {
    let f = Fixture::new(vec![call(
        &["account", "show"],
        json!({"tenantId":"other","id":SUB,"user":{"type":"user"}}),
    )]);
    f.command()
        .args(["show", "test-vm"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("configured tenant"));
    f.assert_consumed();
    let f = Fixture::new(identity());
    f.command()
        .args([
            "show",
            "/subscriptions/other/resourceGroups/rg/providers/Microsoft.Compute/virtualMachines/vm",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("configured central subscription"));
    f.assert_consumed();
}

#[test]
fn connection_dry_run_never_creates_keys_state_or_a_tunnel() {
    let mut calls = identity();
    calls.push(call(&["vm", "show"], vm()));
    calls.extend(identity());
    let f = Fixture::new(calls);
    f.command()
        .args(["connect", vm()["id"].as_str().unwrap(), "--dry-run"])
        .assert()
        .success();
    assert!(!f.root().exists());
    f.assert_consumed();
}

const API: &str = "00000000-0000-0000-0000-000000000003";

fn bootstrap_preflight(exists: bool) -> Vec<Value> {
    let mut calls = identity();
    calls.extend([
        call(&["rest", "--method", "get"], json!({"value":[{"actions":["*"]}]})),
        call(&["ad", "app", "show", "--id", API], json!({
            "appId":API,"signInAudience":"AzureADMyOrg","identifierUris":[format!("api://{API}")],
            "api":{"requestedAccessTokenVersion":2,"oauth2PermissionScopes":[{"value":"user_impersonation","isEnabled":true}]}
        })),
        call(&["group", "exists"], json!(exists)),
    ]);
    if exists {
        calls.extend([
            call(
                &["group", "show"],
                json!({"tags":{"TuxletDeployment":"tuxlet-shared"}}),
            ),
            call(&["resource", "list"], json!([])),
        ]);
    }
    calls
}

fn source() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

#[test]
fn bootstrap_preview_needs_no_api_and_never_mutates_or_saves_config() {
    for exists in [false, true] {
        let f = Fixture::new(bootstrap_preflight(exists));
        let before = fs::read(f.temp.path().join("config.json")).unwrap();
        f.command()
            .args(["bootstrap", "--api-client-id", API, "--source"])
            .arg(source())
            .arg("--dry-run")
            .assert()
            .success()
            .stdout(predicate::str::contains("dry-run"));
        assert!(!f.root().exists());
        assert_eq!(before, fs::read(f.temp.path().join("config.json")).unwrap());
        f.assert_consumed();
    }
}

#[test]
fn bootstrap_denies_reader_contributor_and_paginated_permissions_before_mutation() {
    for permission in [
        json!({"value":[{"actions":["*/read"]}]}),
        json!({"value":[{"actions":["*"],"notActions":["Microsoft.Authorization/*/write"]}]}),
        json!({"value":[{"actions":["*"]}],"nextLink":"next"}),
    ] {
        let mut calls = identity();
        calls.push(call(&["rest"], permission));
        let f = Fixture::new(calls);
        f.command()
            .args(["bootstrap", "--api-client-id", API, "--source"])
            .arg(source())
            .arg("--yes")
            .assert()
            .failure();
        assert!(!f.root().exists());
        f.assert_consumed();
    }
}

#[test]
fn bootstrap_refuses_existing_unowned_resources() {
    let mut calls = bootstrap_preflight(true);
    calls.last_mut().unwrap()["response"] = json!([{"id":"unrelated-resource","tags":{}}]);
    let f = Fixture::new(calls);
    f.command()
        .args(["bootstrap", "--api-client-id", API, "--source"])
        .arg(source())
        .arg("--yes")
        .assert()
        .failure()
        .stderr(predicate::str::contains("unowned"));
    assert!(!f.root().exists());
    f.assert_consumed();
}

#[test]
fn bootstrap_requires_confirmation_and_valid_tenant_app() {
    let f = Fixture::new(bootstrap_preflight(false));
    f.command()
        .args(["bootstrap", "--api-client-id", API, "--source"])
        .arg(source())
        .assert()
        .failure()
        .stderr(predicate::str::contains("--yes"));
    assert!(!f.root().exists());
    f.assert_consumed();
    let mut calls = bootstrap_preflight(false);
    calls.pop();
    calls.last_mut().unwrap()["response"]["signInAudience"] = json!("AzureADMultipleOrgs");
    let f = Fixture::new(calls);
    f.command()
        .args(["bootstrap", "--api-client-id", API, "--source"])
        .arg(source())
        .arg("--yes")
        .assert()
        .failure()
        .stderr(predicate::str::contains("single-tenant"));
    f.assert_consumed();
}

fn bootstrap_execution(build_status: &str) -> Vec<Value> {
    let mut calls = bootstrap_preflight(false);
    calls.extend(bootstrap_preflight(false));
    for provider in [
        "Microsoft.App",
        "Microsoft.ContainerRegistry",
        "Microsoft.ManagedIdentity",
        "Microsoft.Network",
        "Microsoft.Compute",
    ] {
        calls.push(call(
            &["provider", "register", "--namespace", provider, "--wait"],
            json!(null),
        ));
    }
    let registry = tuxlet_core::bootstrap::registry_name(SUB);
    calls.extend([
        call(&["group","exists"], json!(false)),
        call(&["group","create"], json!({})),
        call(&["deployment","group","create"], json!({"properties":{"provisioningState":"Succeeded","outputs":{
            "registryServer":{"value":format!("{registry}.azurecr.io")},
            "pullIdentityId":{"value":format!("/subscriptions/{SUB}/resourceGroups/tuxlet-core/providers/Microsoft.ManagedIdentity/userAssignedIdentities/tuxlet-admin-pull")}
        }}})),
        json!({"args":["acr","build"],"response":{"runId":"test-run"},"inspectBuild":true}),
        call(&["acr","task","show-run"], json!({"status":build_status})),
    ]);
    if build_status == "Succeeded" {
        calls.push(call(
            &["deployment", "group", "create"],
            json!({"properties":{"provisioningState":"Succeeded","outputs":{
                "adminUrl":{"value":"https://test.azurecontainerapps.io"},
                "apiPrincipalId":{"value":API_PRINCIPAL}
            }}}),
        ));
    }
    calls
}

#[test]
fn bootstrap_builds_private_image_and_saves_endpoint_only_after_success() {
    let f = Fixture::new(bootstrap_execution("Succeeded"));
    f.command()
        .args(["bootstrap", "--api-client-id", API, "--source"])
        .arg(source())
        .arg("--yes")
        .assert()
        .success()
        .stdout(predicate::str::contains("\"succeeded\""));
    let config: Value =
        serde_json::from_slice(&fs::read(f.temp.path().join("config.json")).unwrap()).unwrap();
    assert_eq!(config["admin"]["url"], "https://test.azurecontainerapps.io");
    assert_eq!(config["admin"]["audience"], format!("api://{API}"));
    assert_eq!(config["admin"]["principalId"], API_PRINCIPAL);
    f.assert_consumed();
}

#[test]
fn bootstrap_failed_build_preserves_configuration_and_stops_before_api_deploy() {
    let f = Fixture::new(bootstrap_execution("Failed"));
    let before = fs::read(f.temp.path().join("config.json")).unwrap();
    f.command()
        .args(["bootstrap", "--api-client-id", API, "--source"])
        .arg(source())
        .arg("--yes")
        .assert()
        .failure()
        .stderr(predicate::str::contains("no API deployment"));
    assert_eq!(before, fs::read(f.temp.path().join("config.json")).unwrap());
    assert!(f.root().join("bootstrap/build.json").is_file());
    f.assert_consumed();
}

#[test]
fn yubikey_setup_preview_includes_broker_without_enrollment_or_installation() {
    let mut calls = identity();
    calls.push(call(&["vm", "show"], vm()));
    calls.extend(identity());
    let f = Fixture::new(calls);
    f.command()
        .args([
            "yubikey",
            vm()["id"].as_str().unwrap(),
            "--setup",
            "--dry-run",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("3.0.3-noble"));
    assert!(!f.root().exists());
    f.assert_consumed();
}

#[test]
fn yubikey_forwarding_preview_never_discovers_or_attaches_host_hardware() {
    for (options, expected) in [
        (vec![], "Auto-select one eligible Windows YubiKey"),
        (
            vec!["--bus-id", "1-2"],
            "Forward only the explicitly selected Windows YubiKey",
        ),
    ] {
        let mut calls = identity();
        calls.push(call(&["vm", "show"], vm()));
        calls.extend(identity());
        let f = Fixture::new(calls);
        f.command()
            .args(["yubikey", vm()["id"].as_str().unwrap(), "--dry-run"])
            .args(options)
            .assert()
            .success()
            .stdout(predicate::str::contains(expected));
        assert!(!f.root().exists());
        f.assert_consumed();
    }
}

#[test]
fn rdp_yubikey_preview_supports_both_flags_and_explicit_selection_without_hardware() {
    for (options, expected) in [
        (
            vec!["--yubikey"],
            "Auto-select one eligible Windows YubiKey",
        ),
        (vec!["-y"], "Auto-select one eligible Windows YubiKey"),
        (
            vec!["-y", "--bus-id", "1-2", "--prepare"],
            "Forward only the explicitly selected Windows YubiKey",
        ),
    ] {
        let mut calls = identity();
        calls.push(call(&["vm", "show"], vm()));
        calls.extend(identity());
        let f = Fixture::new(calls);
        f.command()
            .args(["rdp", vm()["id"].as_str().unwrap(), "--dry-run"])
            .args(options)
            .assert()
            .success()
            .stdout(predicate::str::contains(expected))
            .stdout(predicate::str::contains("3.0.3-noble"))
            .stdout(predicate::str::contains("RDP"));
        assert!(!f.root().exists());
        f.assert_consumed();
    }
}

#[test]
fn rdp_yubikey_failure_does_not_prepare_rdp_or_enroll_guest_keys() {
    let mut calls = identity();
    calls.push(call(&["vm", "show"], vm()));
    let f = Fixture::new(calls);
    f.command()
        .args([
            "rdp",
            vm()["id"].as_str().unwrap(),
            "-y",
            "--bus-id",
            "invalid",
            "--prepare",
        ])
        .assert()
        .failure()
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains(if cfg!(windows) {
            "USB bus ID must look like"
        } else {
            "Windows to Linux only"
        }));
    assert!(!f.root().exists());
    f.assert_consumed();
}

#[test]
fn rdp_yubikey_preview_rejects_another_users_vm() {
    let mut target = vm();
    target["tags"]["TuxletOwner"] = json!("another-user");
    let mut calls = identity();
    calls.push(call(&["vm", "show"], target));
    calls.extend(identity());
    let f = Fixture::new(calls);
    f.command()
        .args(["rdp", vm()["id"].as_str().unwrap(), "-y", "--dry-run"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("owning Tuxlet user"));
    assert!(!f.root().exists());
    f.assert_consumed();
}

#[test]
fn another_users_vm_never_gets_guest_key_enrollment() {
    let mut target = vm();
    target["tags"]["TuxletOwner"] = json!("another-user");
    let mut calls = identity();
    calls.push(call(&["vm", "show"], target));
    calls.extend(identity());
    let f = Fixture::new(calls);
    f.command()
        .args(["connect", vm()["id"].as_str().unwrap(), "--dry-run"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("owning Tuxlet user"));
    assert!(!f.root().exists());
    f.assert_consumed();
}

fn create_validation() -> Vec<Value> {
    create_validation_with_skus(
        json!([{"name":"Standard_D8as_v5","resourceType":"virtualMachines","restrictions":[]}]),
    )
}

fn create_validation_with_skus(skus: Value) -> Vec<Value> {
    let mut calls = identity();
    calls.extend([
        call(
            &["group", "show"],
            json!({"tags":{"TuxletOwner":USER,"TuxletDeployment":"tuxlet-shared"}}),
        ),
        call(&["vm", "list"], json!([])),
        call(&["vm", "list-skus"], skus),
        call(&["vm", "image", "show"], json!({"name":"24.04.202601010"})),
    ]);
    calls
}

#[test]
fn create_accepts_zone_only_restrictions_without_selecting_a_zone() {
    for dry_run in [true, false] {
        let mut calls = create_validation_with_skus(json!([{
            "name":"Standard_D32as_v5",
            "resourceType":"virtualMachines",
            "restrictions":[{
                "type":"Zone",
                "values":["northeurope"],
                "restrictionInfo":{"locations":["northeurope"],"zones":["1","2"]},
                "reasonCode":"NotAvailableForSubscription"
            }]
        }]));
        if !dry_run {
            calls.push(call(&["deployment", "group", "create"], Value::Null));
        }
        let f = Fixture::new(calls);
        f.standalone();
        f.context();
        let mut args = vec![
            "create",
            "--recipe",
            "ubuntu-dev",
            "--name",
            "test-vm",
            "--size",
            "Standard_D32as_v5",
        ];
        if dry_run {
            args.push("--dry-run");
        }
        let result = f.json(&args);
        assert_eq!(result["standalone"], true);
        if dry_run {
            assert_eq!(result["status"], "dry-run");
            assert_eq!(result["vmSize"], "Standard_D32as_v5");
            assert_eq!(fs::read_dir(f.root()).unwrap().count(), 1);
        } else {
            assert_eq!(result["status"], "running");
            let operation = result["operationId"].as_str().unwrap();
            let template: Value = serde_json::from_slice(
                &fs::read(
                    f.root()
                        .join("operations")
                        .join(format!("{operation}.template.json")),
                )
                .unwrap(),
            )
            .unwrap();
            let vm = template["resources"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["type"] == "Microsoft.Compute/virtualMachines")
                .unwrap();
            assert_eq!(
                vm["properties"]["hardwareProfile"]["vmSize"],
                "Standard_D32as_v5"
            );
            assert!(vm.get("zones").is_none());
        }
        f.assert_consumed();
    }
}

#[test]
fn create_rejects_location_unknown_and_missing_sku_restrictions_before_mutation() {
    let sku = |restrictions| {
        json!([{
            "name":"Standard_D8as_v5","resourceType":"virtualMachines","restrictions":restrictions
        }])
    };
    for skus in [
        sku(
            json!([{"type":"Location","values":["northeurope"],"reasonCode":"NotAvailableForSubscription"}]),
        ),
        sku(json!([{"type":"Zone"},{"type":"Location","values":["northeurope"]}])),
        sku(json!([{"type":"Unknown"}])),
        sku(json!([{}])),
        sku(Value::Null),
        json!([{"name":"Standard_D8as_v5","resourceType":"virtualMachines"}]),
        json!([{"name":"Standard_D32as_v5","resourceType":"virtualMachines","restrictions":[]}]),
        json!([{"name":"Standard_D8as_v5","resourceType":"disks","restrictions":[]}]),
        json!([]),
    ] {
        for dry_run in [true, false] {
            let mut calls = create_validation_with_skus(skus.clone());
            calls.pop(); // Rejected SKUs must not reach image resolution.
            let f = Fixture::new(calls);
            f.standalone();
            f.context();
            let mut command = f.command();
            command.args(["create", "--recipe", "ubuntu-dev", "--name", "test-vm"]);
            if dry_run {
                command.arg("--dry-run");
            }
            command.assert().failure().stderr(predicate::str::contains(
                "VM SKU is restricted or unavailable in this region/subscription.",
            ));
            assert_eq!(fs::read_dir(f.root()).unwrap().count(), 1);
            f.assert_consumed();
        }
    }
}

fn limits(used: u32, remaining: u32) -> Value {
    json!({"principalId":USER,"subscriptionId":SUB,"limit":used + remaining,"used":used,
        "remaining":remaining,"resourceGroups":["tuxlet-test"]})
}

#[test]
fn create_dry_run_validates_real_inputs_and_limit_without_a_key_or_mutation() {
    let api = FakeApi::new(vec![(200, limits(1, 1))]);
    let mut calls = create_validation();
    calls.extend(identity());
    calls.push(token());
    let f = Fixture::new(calls);
    f.admin(&api.url);
    f.context();
    let output = f
        .command()
        .args([
            "create",
            "--recipe",
            "ubuntu-dev",
            "--name",
            "test-vm",
            "--dry-run",
        ])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let value: Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(value["image"]["version"], "24.04.202601010");
    assert_eq!(value["vmLimit"]["remaining"], 1);
    let requests = api.received();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0]["method"], "GET");
    assert_eq!(requests[0]["path"], "/v1/limits/me");
    assert_eq!(requests[0]["authorization"], "Bearer api-token");
    assert_eq!(fs::read_dir(f.root()).unwrap().count(), 1);
    f.assert_consumed();
}

#[test]
fn create_dry_run_reports_an_exhausted_limit_and_needs_the_api() {
    let api = FakeApi::new(vec![(200, limits(2, 0))]);
    let mut calls = create_validation();
    calls.extend(identity());
    calls.push(token());
    let f = Fixture::new(calls);
    f.admin(&api.url);
    f.context();
    f.command()
        .args([
            "create",
            "--recipe",
            "ubuntu-dev",
            "--name",
            "test-vm",
            "--dry-run",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("VM limit reached (2 of 2 used)"));
    f.assert_consumed();

    let f = Fixture::new(create_validation());
    f.context();
    f.command()
        .args([
            "create",
            "--recipe",
            "ubuntu-dev",
            "--name",
            "test-vm",
            "--dry-run",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "administration API is not configured",
        ));
    f.assert_consumed();
}

#[test]
fn refused_admission_creates_no_key_and_no_deployment() {
    for (status, body, message) in [
        (
            409,
            json!({"error":"VM limit reached.","admitted":false,"limit":2,"used":2}),
            "VM limit reached.",
        ),
        (
            503,
            json!({"error":"Policy unavailable."}),
            "Policy unavailable.",
        ),
        (
            200,
            json!({"admitted":true,"vmName":"other-vm","resourceGroup":"tuxlet-test"}),
            "did not admit this VM",
        ),
    ] {
        let api = FakeApi::new(vec![(status, body)]);
        let mut calls = create_validation();
        calls.push(token());
        let f = Fixture::new(calls);
        f.admin(&api.url);
        f.context();
        f.command()
            .args(["create", "--recipe", "ubuntu-dev", "--name", "test-vm"])
            .assert()
            .failure()
            .stderr(predicate::str::contains(message))
            .stderr(predicate::str::contains("no VM was created"));
        let requests = api.received();
        assert_eq!(requests[0]["method"], "POST");
        assert_eq!(requests[0]["path"], "/v1/vm-admissions");
        assert_eq!(
            requests[0]["body"],
            json!({"vmName":"test-vm","resourceGroup":"tuxlet-test"})
        );
        assert!(!f.root().join("keys").exists());
        f.assert_consumed();
    }
}

#[test]
fn configured_api_connection_failure_never_enables_standalone_mode() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    drop(listener);
    let mut calls = create_validation();
    calls.push(token());
    let f = Fixture::new(calls);
    f.admin(&url);
    f.context();
    f.command()
        .args(["create", "--recipe", "ubuntu-dev", "--name", "test-vm"])
        .assert()
        .failure()
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("Administration API unavailable"))
        .stderr(predicate::str::contains("no VM was created"));
    assert!(!f.root().join("keys").exists());
    assert!(!f.root().join("operations").exists());
    f.assert_consumed();
}

#[test]
fn managed_create_still_requires_admission_before_deploying() {
    let api = FakeApi::new(vec![(
        200,
        json!({"admitted":true,"principalId":USER,"vmName":"test-vm","resourceGroup":"tuxlet-test",
            "limit":2,"used":0,"remaining":1}),
    )]);
    let mut calls = create_validation();
    calls.push(token());
    calls.push(call(&["deployment", "group", "create"], Value::Null));
    let f = Fixture::new(calls);
    f.admin(&api.url);
    f.context();
    let result = f.json(&["create", "--recipe", "ubuntu-dev", "--name", "test-vm"]);
    assert_eq!(result["standalone"], false);
    assert_eq!(result["status"], "running");
    assert_eq!(
        result["vmLimit"],
        json!({"enabled":true,"limit":2,"used":0,"remaining":1})
    );
    assert_eq!(api.received().len(), 1);
    f.assert_consumed();
}

#[test]
fn limits_show_rejects_answers_for_another_user() {
    let mut other = limits(0, 3);
    other["principalId"] = json!("00000000-0000-0000-0000-000000000099");
    for (body, ok) in [(limits(1, 2), true), (other, false)] {
        let api = FakeApi::new(vec![(200, body)]);
        let mut calls = identity();
        calls.push(token());
        let f = Fixture::new(calls);
        f.admin(&api.url);
        let assert = f.command().args(["limits", "show"]).assert();
        if ok {
            assert
                .success()
                .stdout(predicate::str::contains("\"remaining\": 2"));
        } else {
            assert
                .failure()
                .stderr(predicate::str::contains("different user"));
        }
        f.assert_consumed();
    }
}

fn policy_group(tags: Value) -> Vec<Value> {
    let mut calls = identity();
    calls.push(call(
        &["group", "show", "--name", "tuxlet-core"],
        json!({"tags":tags}),
    ));
    calls
}

#[test]
fn limits_set_verifies_the_user_and_writes_only_one_policy_tag() {
    for dry_run in [true, false] {
        let mut calls = vec![call(
            &["ad", "user", "show", "--id", USER],
            json!({"id":USER}),
        )];
        calls.extend(policy_group(json!({"TuxletDeployment":"tuxlet-shared"})));
        if !dry_run {
            calls.push(call(
                &[
                    "tag",
                    "update",
                    "--resource-id",
                    &format!("/subscriptions/{SUB}/resourceGroups/tuxlet-core"),
                    "--operation",
                    "Merge",
                    "--tags",
                    &format!("TuxletVmLimit-{USER}=3"),
                ],
                json!({}),
            ));
        }
        let f = Fixture::new(calls);
        let mut command = f.command();
        command.args(["limits", "set", "--user", USER, "--max", "3"]);
        if dry_run {
            command.arg("--dry-run");
        }
        command.assert().success();
        f.assert_consumed();
    }
    let f = Fixture::new(vec![]);
    for args in [
        ["limits", "set", "--user", "alias", "--max", "1"],
        ["limits", "set", "--user", "default", "--max", "1001"],
    ] {
        f.command().args(args).assert().failure();
    }
    f.assert_consumed();
}

#[test]
fn policy_writes_refuse_an_unowned_bootstrap_group() {
    let f = Fixture::new(policy_group(json!({})));
    f.command()
        .args(["limits", "set", "--user", "default", "--max", "2"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("not owned by this deployment"));
    f.assert_consumed();
}

#[test]
fn clearing_policy_deletes_the_stored_key_or_changes_nothing() {
    let mut calls = policy_group(json!({"TuxletDeployment":"tuxlet-shared","tuxletvmlimit":"2"}));
    calls.push(call(
        &[
            "tag",
            "update",
            "--resource-id",
            &format!("/subscriptions/{SUB}/resourceGroups/tuxlet-core"),
            "--operation",
            "Delete",
            "--tags",
            "tuxletvmlimit=2",
        ],
        json!({}),
    ));
    let f = Fixture::new(calls);
    f.command()
        .args(["limits", "clear", "--user", "default"])
        .assert()
        .success();
    f.assert_consumed();
    let f = Fixture::new(policy_group(json!({"TuxletDeployment":"tuxlet-shared"})));
    f.command()
        .args(["maintenance", "disable"])
        .assert()
        .success()
        .stdout(predicate::str::contains("already disabled"));
    f.assert_consumed();
}

#[test]
fn limits_list_flags_values_the_api_would_reject() {
    let f = Fixture::new(policy_group(json!({
        "TuxletDeployment":"tuxlet-shared","TuxletVmLimit":"2",format!("TuxletVmLimit-{USER}"):"abc"
    })));
    let output = f
        .command()
        .args(["limits", "list"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let value: Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(value["default"]["limit"], 2);
    assert_eq!(value["users"][0]["user"], USER);
    assert_eq!(value["users"][0]["valid"], false);
    f.assert_consumed();
}

#[test]
fn maintenance_schedule_is_a_policy_tag_and_status_comes_from_the_api() {
    let mut calls = policy_group(json!({"TuxletDeployment":"tuxlet-shared"}));
    calls.push(call(
        &[
            "tag",
            "update",
            "--resource-id",
            &format!("/subscriptions/{SUB}/resourceGroups/tuxlet-core"),
            "--operation",
            "Merge",
            "--tags",
            "TuxletAptUpdateHours=24",
        ],
        json!({}),
    ));
    let f = Fixture::new(calls);
    f.command()
        .args(["maintenance", "set", "--apt-update-hours", "24"])
        .assert()
        .success()
        .stdout(predicate::str::contains("no upgrades"));
    f.assert_consumed();
    f.command()
        .args(["maintenance", "set", "--apt-update-hours", "0"])
        .assert()
        .failure();

    let api = FakeApi::new(vec![
        (
            200,
            json!({"aptUpdate":{"enabled":true,"intervalHours":24,"policyError":null,"running":false,"lastRun":null,"nextRunAt":null}}),
        ),
        (503, json!({"error":"Maintenance policy unavailable."})),
    ]);
    let f = Fixture::new(vec![token(), token()]);
    f.admin(&api.url);
    f.command()
        .args(["maintenance", "show"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"intervalHours\": 24"));
    f.command()
        .args(["maintenance", "show"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("Maintenance policy unavailable."));
    assert!(
        api.received()
            .iter()
            .all(|r| r["path"] == "/v1/maintenance")
    );
    f.assert_consumed();
}

#[test]
fn admin_option_is_an_azure_permission_hint() {
    for (permissions, admin) in [
        (json!({"value":[{"actions":["*"]}]}), true),
        (
            json!({"value":[{"actions":["*"],"notActions":["Microsoft.Authorization/*/write"]}]}),
            false,
        ),
    ] {
        let mut calls = identity();
        calls.push(call(&["rest", "--method", "get"], permissions));
        let f = Fixture::new(calls);
        let output = f
            .command()
            .args(["options", "admin"])
            .assert()
            .success()
            .get_output()
            .stdout
            .clone();
        let value: Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(value["admin"], admin);
        f.assert_consumed();
    }
}

fn onboarding_calls(alias: &str, with_api: bool) -> Vec<Value> {
    let group_name = format!("tuxlet-{alias}");
    let group = format!("/subscriptions/{SUB}/resourceGroups/{group_name}");
    let shared =
        format!("/subscriptions/{SUB}/resourceGroups/tuxlet-shared/providers/Microsoft.Network");
    let role = |name: &str| {
        format!("/subscriptions/{SUB}/providers/Microsoft.Authorization/roleDefinitions/{name}")
    };
    let mut calls = identity();
    calls.extend([
        call(&["ad", "user", "show", "--id", USER], json!({"id":USER})),
        call(&["group", "exists", "--name", &group_name], json!(false)),
        call(&["group", "create", "--name", &group_name], json!({})),
    ]);
    if with_api {
        calls.extend([
            call(
                &[
                    "role",
                    "definition",
                    "list",
                    "--name",
                    "Tuxlet admin API 00000000",
                ],
                json!([]),
            ),
            call(&["role", "definition", "create"], json!({"id":role("api")})),
        ]);
    }
    for (principal, kind, scope, definition) in [
        (
            USER,
            "User",
            group.clone(),
            "9980e02c-c2be-4d73-94e8-173b1dc7cf3c".to_owned(),
        ),
        (
            API_PRINCIPAL,
            "ServicePrincipal",
            group.clone(),
            role("api"),
        ),
        (
            USER,
            "User",
            format!("{shared}/virtualNetworks/tuxlet-vnet/subnets/developers"),
            "9980e02c-c2be-4d73-94e8-173b1dc7cf3c".to_owned(),
        ),
        (
            USER,
            "User",
            format!("{shared}/bastionHosts/tuxlet-bastion"),
            "acdd72a7-3385-48ef-bd42-f606fba81ae7".to_owned(),
        ),
        (
            USER,
            "User",
            format!("{shared}/virtualNetworks/tuxlet-vnet"),
            "acdd72a7-3385-48ef-bd42-f606fba81ae7".to_owned(),
        ),
    ] {
        if principal == API_PRINCIPAL && !with_api {
            continue;
        }
        calls.push(call(
            &["role", "assignment", "list", "--scope", &scope],
            json!([]),
        ));
        calls.push(call(
            &[
                "role",
                "assignment",
                "create",
                "--assignee-object-id",
                principal,
                "--assignee-principal-type",
                kind,
                "--role",
                &definition,
                "--scope",
                &scope,
            ],
            json!({"id":format!("{scope}/assignment"),"roleDefinitionId":definition}),
        ));
    }
    calls
}

#[test]
fn onboarding_grants_the_api_identity_only_vm_read_and_run_command_on_the_user_group() {
    let f = Fixture::new(vec![]);
    f.command()
        .args(["onboard-user", "alice", "--object-id", USER])
        .assert()
        .failure()
        .stderr(predicate::str::contains("admin.principalId"));
    f.assert_consumed();

    let f = Fixture::new(onboarding_calls("alice", true));
    f.admin("https://admin.example.invalid");
    f.command()
        .args(["onboard-user", "alice", "--object-id", USER])
        .assert()
        .success();
    let definition: Value =
        serde_json::from_slice(&fs::read(f.root().join("custom-role.json")).unwrap()).unwrap();
    assert_eq!(
        definition["Actions"],
        json!([
            "Microsoft.Resources/subscriptions/resourceGroups/read",
            "Microsoft.Compute/virtualMachines/read",
            "Microsoft.Compute/virtualMachines/runCommands/read",
            "Microsoft.Compute/virtualMachines/runCommands/write"
        ])
    );
    assert_eq!(
        definition["AssignableScopes"],
        json!([format!("/subscriptions/{SUB}")])
    );
    f.assert_consumed();
}

#[test]
fn standalone_setup_onboarding_create_and_connection_preview_need_no_api() {
    let mut calls = identity();
    calls.extend([
        call(
            &["group", "exists", "--name", "tuxlet-shared"],
            json!(false),
        ),
        call(&["group", "create", "--name", "tuxlet-shared"], json!({})),
        call(&["deployment", "group", "create"], Value::Null),
        call(
            &[
                "deployment",
                "group",
                "show",
                "--resource-group",
                "tuxlet-shared",
            ],
            json!({"properties":{"provisioningState":"Succeeded"}}),
        ),
    ]);
    calls.extend(onboarding_calls("test", false));
    calls.extend(identity());
    calls.push(call(
        &["group", "show", "--name", "tuxlet-test"],
        json!({"tags":{"TuxletOwner":USER,"TuxletDeployment":"tuxlet-shared","TuxletContext":"poc"}}),
    ));
    calls.extend(create_validation());
    calls.extend([
        call(&["deployment", "group", "create"], Value::Null),
        call(
            &[
                "deployment",
                "group",
                "show",
                "--resource-group",
                "tuxlet-test",
            ],
            json!({"properties":{"provisioningState":"Succeeded"}}),
        ),
    ]);
    calls.extend(identity());
    calls.push(call(&["vm", "show"], vm()));
    calls.extend(identity());
    let f = Fixture::new(calls);
    f.standalone();

    let provision = f.json(&["provision", "--context", "poc"]);
    assert_eq!(provision["status"], "running");
    assert_eq!(
        f.json(&[
            "operations",
            "show",
            provision["operationId"].as_str().unwrap()
        ])["status"],
        "succeeded"
    );
    let onboard = f.json(&[
        "onboard-user",
        "test",
        "--object-id",
        USER,
        "--context",
        "poc",
    ]);
    assert_eq!(onboard["standalone"], true);
    assert_eq!(onboard["status"], "succeeded");
    let assignments: Value =
        serde_json::from_slice(&fs::read(f.root().join("role-bindings.json")).unwrap()).unwrap();
    assert_eq!(assignments.as_array().unwrap().len(), 4);
    assert!(
        assignments
            .as_array()
            .unwrap()
            .iter()
            .all(|a| a["principalId"] == USER)
    );
    let subnet = assignments
        .as_array()
        .unwrap()
        .iter()
        .find(|a| {
            a["scope"]
                .as_str()
                .unwrap()
                .ends_with("/subnets/developers")
        })
        .unwrap();
    assert_eq!(
        subnet["roleDefinitionId"],
        "9980e02c-c2be-4d73-94e8-173b1dc7cf3c"
    );
    assert!(!f.root().join("custom-role.json").exists());

    f.json(&[
        "configure",
        "--context",
        "poc",
        "--resource-group",
        "tuxlet-test",
    ]);
    assert_eq!(f.json(&["options", "create"])["standalone"], true);
    let created = f.json(&["create", "--recipe", "ubuntu-dev", "--name", "test-vm"]);
    assert_eq!(created["standalone"], true);
    assert_eq!(created["vmLimit"], json!({"enabled":false}));
    assert_eq!(created["status"], "running");
    let operation = created["operationId"].as_str().unwrap();
    let template: Value = serde_json::from_slice(
        &fs::read(
            f.root()
                .join("operations")
                .join(format!("{operation}.template.json")),
        )
        .unwrap(),
    )
    .unwrap();
    let resources = template["resources"].as_array().unwrap();
    let vm = resources
        .iter()
        .find(|r| r["type"] == "Microsoft.Compute/virtualMachines")
        .unwrap();
    assert_eq!(vm["tags"]["TuxletOwner"], USER);
    assert_eq!(
        vm["properties"]["storageProfile"]["imageReference"]["version"],
        "24.04.202601010"
    );
    assert!(
        vm["properties"]["osProfile"]["linuxConfiguration"]["ssh"]["publicKeys"][0]["keyData"]
            .as_str()
            .unwrap()
            .starts_with("ssh-ed25519 ")
    );
    assert_eq!(
        f.json(&["operations", "show", operation])["status"],
        "succeeded"
    );
    let connection = f.json(&[
        "connect",
        &format!("/subscriptions/{SUB}/resourceGroups/tuxlet-test/providers/Microsoft.Compute/virtualMachines/test-vm"),
        "--dry-run",
    ]);
    assert_eq!(connection["status"], "dry-run");
    assert!(connection.get("mock").is_none());
    assert!(!f.root().join("bootstrap").exists());
    f.assert_consumed();
}

#[test]
fn standalone_previews_validate_inputs_without_api_calls_or_mutations() {
    let mut calls = identity();
    calls.extend(identity());
    calls.push(call(
        &["ad", "user", "show", "--id", USER],
        json!({"id":USER}),
    ));
    calls.extend(create_validation());
    let f = Fixture::new(calls);
    f.standalone();
    f.context();
    assert_eq!(
        f.json(&["provision", "--context", "poc", "--dry-run"])["status"],
        "dry-run"
    );
    let onboard = f.json(&["onboard-user", "test", "--object-id", USER, "--dry-run"]);
    assert_eq!(onboard["standalone"], true);
    assert_eq!(onboard["status"], "dry-run");
    assert!(
        onboard["consequences"]
            .to_string()
            .contains("no administration API identity grant")
    );
    let created = f.json(&[
        "create",
        "--recipe",
        "ubuntu-dev",
        "--name",
        "test-vm",
        "--dry-run",
    ]);
    assert_eq!(created["standalone"], true);
    assert_eq!(created["vmLimit"], json!({"enabled":false}));
    assert_eq!(created["image"]["version"], "24.04.202601010");
    assert_eq!(fs::read_dir(f.root()).unwrap().count(), 1);
    f.assert_consumed();
}

#[test]
fn standalone_rejects_admin_commands_before_any_external_call_or_state_write() {
    let f = Fixture::new(vec![]);
    f.standalone();
    for args in [
        vec![
            "bootstrap",
            "--api-client-id",
            API,
            "--source",
            ".",
            "--yes",
        ],
        vec![
            "bootstrap",
            "--api-client-id",
            API,
            "--source",
            ".",
            "--dry-run",
        ],
        vec!["limits", "show"],
        vec!["limits", "list"],
        vec!["limits", "set", "--user", USER, "--max", "2"],
        vec![
            "limits",
            "set",
            "--user",
            "default",
            "--max",
            "2",
            "--dry-run",
        ],
        vec!["limits", "clear", "--user", USER],
        vec!["limits", "clear", "--user", "default", "--dry-run"],
        vec!["maintenance", "show"],
        vec!["maintenance", "set", "--apt-update-hours", "24"],
        vec![
            "maintenance",
            "set",
            "--apt-update-hours",
            "24",
            "--dry-run",
        ],
        vec!["maintenance", "disable"],
        vec!["maintenance", "disable", "--dry-run"],
    ] {
        f.command()
            .args(args)
            .assert()
            .failure()
            .stdout(predicate::str::is_empty())
            .stderr(predicate::str::contains("unavailable in standalone mode"));
    }
    assert!(!f.root().exists());
    f.assert_consumed();
}

#[test]
fn standalone_cannot_silently_override_configured_administration() {
    let f = Fixture::new(vec![]);
    f.admin("https://admin.example.invalid");
    f.standalone();
    f.command()
        .args(["create", "--recipe", "ubuntu-dev", "--name", "test-vm"])
        .assert()
        .failure()
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains(
            "standalone=true requires admin=null",
        ));
    assert!(!f.root().exists());
    f.assert_consumed();
}

#[test]
fn standalone_creation_preserves_azure_identity_and_ownership_checks() {
    let mut wrong_owner = identity();
    wrong_owner.push(call(
        &["group", "show"],
        json!({"tags":{"TuxletOwner":"another-user","TuxletDeployment":"tuxlet-shared"}}),
    ));
    for (calls, message) in [
        (
            vec![json!({"args":["account","show"],"error":"AUTH_REQUIRED"})],
            "AUTH_REQUIRED",
        ),
        (
            wrong_owner,
            "Creation requires your onboarded resource group",
        ),
    ] {
        let f = Fixture::new(calls);
        f.standalone();
        f.context();
        f.command()
            .args(["create", "--recipe", "ubuntu-dev", "--name", "test-vm"])
            .assert()
            .failure()
            .stdout(predicate::str::is_empty())
            .stderr(predicate::str::contains(message));
        assert_eq!(fs::read_dir(f.root()).unwrap().count(), 1);
        f.assert_consumed();
    }
}

#[test]
fn destructive_execution_needs_explicit_confirmation() {
    let mut calls = identity();
    calls.push(call(&["vm", "show"], vm()));
    let f = Fixture::new(calls);
    f.command()
        .args(["delete", vm()["id"].as_str().unwrap()])
        .assert()
        .failure()
        .stderr(predicate::str::contains("requires --yes"));
    assert!(!f.root().exists());
    f.assert_consumed();
}

#[test]
fn a_context_is_persisted_for_a_separate_process_without_tokens() {
    let mut calls = identity();
    calls.push(call(&["group","show"],json!({"tags":{"TuxletOwner":USER,"TuxletDeployment":"tuxlet-shared","TuxletContext":"poc"}})));
    let f = Fixture::new(calls);
    f.command()
        .args([
            "configure",
            "--context",
            "poc",
            "--resource-group",
            "tuxlet-test",
        ])
        .assert()
        .success();
    f.command()
        .args(["context", "list"])
        .assert()
        .success()
        .stdout(predicate::str::contains("tuxlet-test"));
    let state = fs::read_to_string(f.root().join("contexts.json")).unwrap();
    assert!(!state.contains("Token"));
    f.assert_consumed();
}

#[test]
fn synchronous_mutations_persist_success_and_operation_identity() {
    for (command, verb) in [
        ("start", "start"),
        ("stop", "deallocate"),
        ("restart", "restart"),
        ("delete", "delete"),
    ] {
        let mut calls = identity();
        calls.push(call(&["vm", "show"], vm()));
        calls.push(call(&["vm", verb], Value::Null));
        let f = Fixture::new(calls);
        let target = vm();
        let mut invocation = f.command();
        invocation.args([command, target["id"].as_str().unwrap()]);
        if command == "delete" {
            invocation.arg("--yes");
        }
        let output = invocation.assert().success().get_output().stdout.clone();
        let value: Value = serde_json::from_slice(&output).unwrap();
        let id = value["operationId"].as_str().unwrap();
        let journal: Value = serde_json::from_str(
            &fs::read_to_string(f.root().join("operations").join(format!("{id}.json"))).unwrap(),
        )
        .unwrap();
        assert_eq!(journal["status"], "succeeded");
        assert_eq!(journal["target"], target["id"]);
        f.command()
            .args(["operations", "resume", id])
            .assert()
            .success();
        f.assert_consumed();
    }
}

#[test]
fn lost_action_response_reconciles_without_replaying_and_restart_stays_unknown() {
    for command in ["start", "restart"] {
        let mut calls = identity();
        calls.push(call(&["vm", "show"], vm()));
        calls.push(json!({"args":["vm",command],"error":"lost response"}));
        calls.extend(identity());
        if command == "start" {
            calls.push(call(&["vm", "list"], json!([vm()])));
        }
        let f = Fixture::new(calls);
        f.command()
            .args([command, vm()["id"].as_str().unwrap()])
            .assert()
            .failure()
            .stderr(predicate::str::contains("needs reconciliation"));
        let path = fs::read_dir(f.root().join("operations"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let journal: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(journal["status"], "unknown");
        let output = f
            .command()
            .args(["operations", "resume", journal["id"].as_str().unwrap()])
            .assert()
            .success()
            .get_output()
            .stdout
            .clone();
        let resumed: Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(
            resumed["status"],
            if command == "start" {
                "succeeded"
            } else {
                "unknown"
            }
        );
        f.assert_consumed();
    }
}
