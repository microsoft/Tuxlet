mod support;

use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};
use support::FakeAz;
use tuxlet_core::azure::AZ_PATH_ENV;

const TENANT: &str = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa";
const DEV: &str = "11111111-1111-1111-1111-111111111111";
const TEAM: &str = "22222222-2222-2222-2222-222222222222";

fn tux(path: &Path, args: &[&str], calls: Value, exit: i32) -> Value {
    let fake = FakeAz::new(calls);
    let mut command = Command::new(env!("CARGO_BIN_EXE_tux"));
    fake.configure(&mut command);
    let output = command
        .arg("--config")
        .arg(path)
        .args(args)
        .arg("--output=json")
        .output()
        .unwrap();
    fake.assert_consumed();
    assert_eq!(output.status.code(), Some(exit), "{args:?}: {output:?}");
    if exit == 0 {
        assert!(output.stderr.is_empty(), "{output:?}");
        serde_json::from_slice(&output.stdout).unwrap()
    } else {
        assert!(output.stdout.is_empty(), "{output:?}");
        let error: Value = serde_json::from_slice(&output.stderr).unwrap();
        let code = if exit == 1 {
            "runtime_error"
        } else {
            "usage_error"
        };
        let message = error["error"]["message"].as_str().unwrap();
        assert_eq!(error, json!({"error": {"code": code, "message": message}}));
        json!(message)
    }
}

fn configure(path: &Path, name: &str, subscription: &str) -> Value {
    let args = [
        "configure",
        "--context",
        name,
        "--tenant",
        TENANT,
        "--subscription",
        subscription,
    ];
    let result = tux(path, &args, json!([]), 0);
    let context = json!({"name":name, "tenantId":TENANT, "subscriptionId":subscription});
    assert_eq!(result, json!({"context": context}));
    context
}

fn account(subscription: &str) -> Value {
    json!({
        "args": ["account", "show", "--subscription", subscription, "--output", "json"],
        "response": {"id": subscription, "tenantId": TENANT.to_uppercase(), "name": "Test",
                     "state": "Enabled", "user": {"name": "developer@example.org"}}
    })
}

fn sign_in(subscription: &str) -> Value {
    json!({"args": ["account", "get-access-token", "--subscription", subscription, "--output", "none"]})
}

#[test]
fn default_config_is_in_the_user_profile() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join(".tuxlet").join("config.json");
    configure(&path, "dev", DEV);
    let fake = FakeAz::new(json!([]));
    let mut command = Command::new(env!("CARGO_BIN_EXE_tux"));
    fake.configure(&mut command);
    let output = command
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .args(["context", "list"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(
        text.contains("dev") && text.contains(DEV) && !text.contains('*'),
        "{text}"
    );
}

#[test]
fn incomplete_or_conflicting_selectors_are_usage_errors() {
    let dir = tempfile::tempdir().unwrap();
    let path = &dir.path().join("config.json");
    for (args, detail) in [
        (
            &["configure", "--context", "dev", "--tenant", TENANT][..],
            "--subscription",
        ),
        (&["doctor", "--config=other.json"], "--config"),
        (
            &["auth", "status", "--context", "dev", "--context", "team"],
            "--context",
        ),
    ] {
        let error = tux(path, args, json!([]), 2);
        assert!(error.as_str().unwrap().contains(detail), "{error}");
        assert!(!path.exists());
    }
}

#[test]
fn checks_require_configuration_and_an_explicit_choice_even_for_one_context() {
    let dir = tempfile::tempdir().unwrap();
    let path = &dir.path().join("nested").join("config.json");
    let error = tux(path, &["doctor"], json!([]), 1);
    assert!(error.as_str().unwrap().contains("tux configure"), "{error}");
    assert!(!path.exists());

    configure(path, "dev", DEV);
    let error = tux(path, &["auth", "status"], json!([]), 1);
    assert!(error.as_str().unwrap().contains("--context"), "{error}");
    configure(path, "team", TEAM);
    let error = tux(path, &["doctor"], json!([]), 1);
    assert!(
        error.as_str().unwrap().contains("tux context use"),
        "{error}"
    );
    assert!(tux(path, &["context", "list"], json!([]), 0)["currentContext"].is_null());
}

#[test]
fn an_override_never_changes_the_saved_context_or_uses_the_azure_default() {
    let dir = tempfile::tempdir().unwrap();
    let path = &dir.path().join("config.json");
    let dev = configure(path, "dev", DEV);
    let team = configure(path, "team", TEAM);
    assert_eq!(
        tux(path, &["context", "use", "team"], json!([]), 0),
        json!({"context":team})
    );
    let saved = fs::read(path).unwrap();

    let error = tux(path, &["doctor", "--context", "typo"], json!([]), 1);
    assert!(
        error.as_str().unwrap().contains("Unknown context"),
        "{error}"
    );
    let status = tux(
        path,
        &["auth", "status", "--context", "dev"],
        json!([account(DEV), sign_in(DEV)]),
        0,
    );
    assert_eq!(
        status,
        json!({"context":dev, "user":"developer@example.org", "subscriptionName":"Test", "signedIn":true})
    );
    let report = tux(path, &["doctor"], json!([account(TEAM), sign_in(TEAM)]), 0);
    assert_eq!(
        report,
        json!({"context":team, "checks":{"configuration":"ok","azureCli":"ok","signIn":"ok"}})
    );
    assert_eq!(fs::read(path).unwrap(), saved);
    assert_eq!(
        tux(path, &["context", "list"], json!([]), 0),
        json!({"currentContext":"team", "contexts":[dev, team]})
    );
}

#[test]
fn reconfiguring_a_selected_name_cannot_retarget_a_check() {
    let dir = tempfile::tempdir().unwrap();
    let path = &dir.path().join("config.json");
    configure(path, "dev", DEV);
    tux(path, &["context", "use", "dev"], json!([]), 0);
    configure(path, "dev", TEAM);
    let error = tux(path, &["doctor"], json!([]), 1);
    assert!(
        error.as_str().unwrap().contains("No context selected"),
        "{error}"
    );
}

#[test]
fn malformed_or_ambiguous_configuration_is_not_used_or_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = &dir.path().join("config.json");
    let dev = configure(path, "dev", DEV);
    for (contexts, detail) in [
        (
            json!([{"name": "dev", "tenantId": TENANT}]),
            "subscriptionId",
        ),
        (
            json!([dev, {"name":"dev", "tenantId":TENANT, "subscriptionId":TEAM}]),
            "Ambiguous",
        ),
    ] {
        let data = json!({"contexts":contexts,"currentContext":"dev"}).to_string();
        fs::write(path, &data).unwrap();
        let error = tux(path, &["doctor"], json!([]), 1);
        assert!(error.as_str().unwrap().contains(detail), "{error}");
        tux(
            path,
            &[
                "configure",
                "--context",
                "dev",
                "--tenant",
                TENANT,
                "--subscription",
                TEAM,
            ],
            json!([]),
            1,
        );
        assert_eq!(fs::read_to_string(path).unwrap(), data);
    }
}

#[test]
fn missing_azure_cli_reports_installation_help_in_text() {
    let dir = tempfile::tempdir().unwrap();
    let path = &dir.path().join("config.json");
    configure(path, "dev", DEV);
    let output = Command::new(env!("CARGO_BIN_EXE_tux"))
        .env(AZ_PATH_ENV, dir.path().join("missing-az.exe"))
        .args(["doctor", "--context", "dev", "--config"])
        .arg(path)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("Install Azure CLI")
    );
}

#[test]
fn wrong_or_disabled_scope_stops_before_the_sign_in_probe() {
    let dir = tempfile::tempdir().unwrap();
    let path = &dir.path().join("config.json");
    configure(path, "dev", DEV);
    for (field, value, detail) in [
        ("tenantId", TEAM, "different tenant"),
        ("id", TEAM, "different subscription"),
        ("state", "Disabled", "enabled subscription"),
    ] {
        let mut call = account(DEV);
        call["response"][field] = json!(value);
        let error = tux(path, &["doctor", "--context", "dev"], json!([call]), 1);
        assert!(error.as_str().unwrap().contains(detail), "{error}");
    }
}

#[test]
fn missing_and_expired_sign_in_give_guidance_without_echoing_azure_diagnostics() {
    let dir = tempfile::tempdir().unwrap();
    let path = &dir.path().join("config.json");
    configure(path, "dev", DEV);
    let saved = fs::read(path).unwrap();
    for mut calls in [json!([account(DEV)]), json!([account(DEV), sign_in(DEV)])] {
        calls.as_array_mut().unwrap().last_mut().unwrap()["error"] = json!("private diagnostic");
        let error = tux(path, &["auth", "status", "--context", "dev"], calls, 1);
        let message = error.as_str().unwrap();
        assert!(
            message.contains(&format!("az login --tenant {TENANT}")),
            "{message}"
        );
        assert!(!message.contains("private diagnostic"));
        assert_eq!(fs::read(path).unwrap(), saved);
    }
}
